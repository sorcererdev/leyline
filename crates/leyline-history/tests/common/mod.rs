//! What the lineage tests share: stores indexed in a given order, and the invariants
//! every commit of an indexed history satisfies. Used by the scripted histories of
//! `lineage.rs` and the generated ones of `generated_histories.rs`.

// Each test binary uses its own part of this module.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::{
    CommitId, Options, Repo, SemanticDiff, events_at, index_history, lineages_at, semantic_diff,
};
use sorcerer_leyline_lang::{Definition, address, container, own_name, parse_address};
use sorcerer_leyline_store::{EventKind, LineageId, LineageStore, Oid, SqliteStore};

pub fn open_store(dir: &tempfile::TempDir, name: &str) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join(name), &langs).unwrap()
}

/// A fresh store for `repo`, indexed by one `index_history` call per entry of `runs`,
/// in order; and how many events those calls wrote. An error of the engine is returned
/// as text, so that a generated history that causes one is reported with its seed.
pub fn indexed(
    repo: &Repo,
    dir: &tempfile::TempDir,
    name: &str,
    runs: &[Vec<CommitId>],
) -> Result<(SqliteStore, u32), String> {
    let mut store = open_store(dir, name);
    let mut events = 0;
    for tips in runs {
        events += index_history(repo, &mut store, tips, &Options::default())
            .map_err(|e| format!("index_history: {e}"))?
            .events;
    }
    Ok((store, events))
}

/// A definition at a commit: its path, its name and its lineage.
pub type Holder = (String, String, LineageId);

/// A commit as the store answers for it: its definitions in (path, index) order, and
/// for each container (by its lineage) the lineages directly inside it, in source
/// order.
pub struct Seen {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub held: Vec<Holder>,
    pub members: BTreeMap<LineageId, Vec<LineageId>>,
}

impl Seen {
    fn holds(&self, lineage: LineageId) -> bool {
        self.held.iter().any(|(_, _, l)| *l == lineage)
    }
}

/// Every commit reachable from `tips`, parents first, with `lineages_at` for each.
pub fn observe(
    repo: &Repo,
    store: &SqliteStore,
    tips: &[CommitId],
    options: &Options,
) -> Result<Vec<Seen>, String> {
    let walk = repo.walk(tips).map_err(|e| format!("walk: {e}"))?;
    let mut seen = Vec::with_capacity(walk.len());
    for c in walk {
        let tracked = lineages_at(repo, store, &c.id, options)
            .map_err(|e| format!("lineages_at({}): {e}", c.id.0.to_hex()))?;
        // The definitions come file by file, in index order: a container comes before
        // what is inside it.
        let mut members: BTreeMap<LineageId, Vec<LineageId>> = BTreeMap::new();
        let mut file: Vec<LineageId> = Vec::new();
        for t in &tracked {
            if t.def.index == 0 {
                file.clear();
            }
            assert_eq!(
                t.def.index as usize,
                file.len(),
                "definitions in index order"
            );
            if let Some(of) = t.def.def.parent.filter(|p| *p < t.def.index) {
                members
                    .entry(file[of as usize])
                    .or_default()
                    .push(t.lineage);
            }
            file.push(t.lineage);
        }
        let held = tracked
            .into_iter()
            .map(|t| (t.def.path, t.def.def.name, t.lineage))
            .collect();
        seen.push(Seen {
            held,
            members,
            id: c.id,
            parents: c.parents,
        });
    }
    Ok(seen)
}

/// Invariant 1, one address: at no commit is a lineage on two definitions.
pub fn one_address(commits: &[Seen]) -> Result<(), String> {
    for c in commits {
        let mut at: BTreeMap<LineageId, String> = BTreeMap::new();
        for (path, name, lineage) in &c.held {
            let here = format!("{path}:{name}");
            if let Some(there) = at.insert(*lineage, here.clone()) {
                return Err(format!(
                    "lineage {} at both {there} and {here} in commit {}",
                    lineage.short(),
                    c.id.0.to_hex()
                ));
            }
        }
    }
    Ok(())
}

/// Invariant 2, no loss: each lineage a parent holds is held at the commit, or has a
/// `deleted` among its events seen from the commit.
pub fn no_loss(repo: &Repo, store: &SqliteStore, commits: &[Seen]) -> Result<(), String> {
    let by_id: BTreeMap<&CommitId, &Seen> = commits.iter().map(|c| (&c.id, c)).collect();
    for c in commits {
        for p in &c.parents {
            for (path, name, lineage) in &by_id[p].held {
                if c.holds(*lineage) {
                    continue;
                }
                let events = events_at(repo, store, *lineage, &c.id)
                    .map_err(|e| format!("events_at({}): {e}", c.id.0.to_hex()))?;
                if !events.iter().any(|e| e.kind == EventKind::Deleted) {
                    return Err(format!(
                        "lineage {} ({path}:{name} at parent {}) is lost at {}: {:?}",
                        lineage.short(),
                        p.0.to_hex(),
                        c.id.0.to_hex(),
                        events.iter().map(|e| e.kind).collect::<Vec<_>>()
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Invariant 3, no false death: a lineage with a `deleted` at a commit is not held at
/// that commit. Covers every lineage some commit holds.
pub fn no_false_death(store: &SqliteStore, commits: &[Seen]) -> Result<(), String> {
    let stored = |lineage: LineageId| {
        store
            .events(lineage)
            .map_err(|e| format!("events({}): {e}", lineage.short()))
    };
    let by_oid: BTreeMap<_, &Seen> = commits.iter().map(|c| (&c.id.0, c)).collect();
    let all: BTreeSet<LineageId> = commits
        .iter()
        .flat_map(|c| c.held.iter().map(|(_, _, l)| *l))
        .collect();
    for lineage in all {
        for e in stored(lineage)? {
            if e.kind != EventKind::Deleted {
                continue;
            }
            let Some(c) = by_oid.get(&e.commit) else {
                continue;
            };
            if let Some((path, name, _)) = c.held.iter().find(|(_, _, l)| *l == lineage) {
                return Err(format!(
                    "lineage {} is deleted ({}:{}) at {} and held there at {path}:{name}",
                    lineage.short(),
                    e.path,
                    e.name,
                    c.id.0.to_hex()
                ));
            }
        }
    }
    Ok(())
}

/// A merge's own order is recorded: at a merge, a container whose members' order
/// differs from some parent's order of the members the two share has a `reordered`
/// there, unless one parent holds every member the merge did not create, directly
/// inside the same container, in the merge's order. And the other way round, as far as
/// the answers show it: a merge records no `reordered` for an order that a parent
/// other than the first has whole.
///
/// This is the rule of `lineage/merge.rs`, judged from what each commit holds and
/// nothing else: every parent is looked at wherever it holds the container, and no
/// link of the matcher is asked.
pub fn merge_orders_are_recorded(store: &SqliteStore, commits: &[Seen]) -> Result<(), String> {
    let by_id: BTreeMap<&CommitId, &Seen> = commits.iter().map(|c| (&c.id, c)).collect();
    for c in commits {
        if c.parents.len() < 2 {
            continue;
        }
        let parents: Vec<&Seen> = c.parents.iter().map(|p| by_id[p]).collect();
        // A lineage no parent holds was created at the merge.
        let before: BTreeSet<LineageId> = parents
            .iter()
            .flat_map(|p| p.held.iter().map(|(_, _, l)| *l))
            .collect();
        for (container, inside) in &c.members {
            if !before.contains(container) {
                continue;
            }
            let place: BTreeMap<LineageId, usize> = inside
                .iter()
                .filter(|l| before.contains(l))
                .enumerate()
                .map(|(i, l)| (*l, i))
                .collect();
            // Where the merge has each member a parent shares with it, in the parent's
            // order; for the parents that hold the container.
            let shared: Vec<Option<Vec<usize>>> = parents
                .iter()
                .map(|p| {
                    let theirs = p.members.get(container)?;
                    Some(
                        theirs
                            .iter()
                            .filter_map(|l| place.get(l).copied())
                            .collect(),
                    )
                })
                .collect();
            let differs = shared.iter().flatten().any(|s| !s.is_sorted());
            let whole = |s: &Option<Vec<usize>>| {
                place.len() >= 2
                    && s.as_ref()
                        .is_some_and(|s| s.iter().copied().eq(0..place.len()))
            };
            let recorded = store
                .events(*container)
                .map_err(|e| format!("events({}): {e}", container.short()))?
                .iter()
                .any(|e| e.commit == c.id.0 && e.kind == EventKind::Reordered);
            let (path, name, _) = c
                .held
                .iter()
                .find(|(_, _, l)| l == container)
                .expect("the commit holds the container");
            let orders = || {
                let short = |ls: &[LineageId]| ls.iter().map(LineageId::short).collect::<Vec<_>>();
                let theirs: Vec<Option<Vec<String>>> = parents
                    .iter()
                    .map(|p| p.members.get(container).map(|ls| short(ls)))
                    .collect();
                format!(
                    "the merge has {:?} (of which no parent holds {:?}), its parents {theirs:?}",
                    short(inside),
                    short(
                        &inside
                            .iter()
                            .copied()
                            .filter(|l| !before.contains(l))
                            .collect::<Vec<_>>()
                    ),
                )
            };
            if differs && !shared.iter().any(whole) && !recorded {
                return Err(format!(
                    "{path}:{name} (lineage {}) has an order of its own at the merge {} and \
                     no `reordered` there: {}",
                    container.short(),
                    c.id.0.to_hex(),
                    orders()
                ));
            }
            if recorded && shared[1..].iter().any(whole) {
                return Err(format!(
                    "{path}:{name} (lineage {}) is `reordered` at the merge {} in an order \
                     another parent has whole: {}",
                    container.short(),
                    c.id.0.to_hex(),
                    orders()
                ));
            }
        }
    }
    Ok(())
}

/// Panics unless every commit reachable from `tips` satisfies the three invariants,
/// and every merge among them records its own order.
pub fn assert_invariants(repo: &Repo, store: &SqliteStore, tips: &[CommitId], options: &Options) {
    let commits = observe(repo, store, tips, options).unwrap();
    for result in [
        one_address(&commits),
        no_loss(repo, store, &commits),
        no_false_death(store, &commits),
        merge_orders_are_recorded(store, &commits),
    ] {
        if let Err(e) = result {
            panic!("{e}");
        }
    }
}

/// A definition at one end of a diff, as the property below sees it.
struct Place {
    address: String,
    /// Its own name, as the engine has it.
    own: String,
    /// The address of its container, when it has one.
    container: Option<String>,
}

/// Each lineage held at `commit`, with where it is.
fn places(
    repo: &Repo,
    store: &SqliteStore,
    commit: &CommitId,
    options: &Options,
) -> Result<BTreeMap<LineageId, Place>, String> {
    let tracked = lineages_at(repo, store, commit, options)
        .map_err(|e| format!("lineages_at({}): {e}", commit.0.to_hex()))?;
    // The definitions of each file, index for index.
    let mut files: BTreeMap<&str, Vec<Definition>> = BTreeMap::new();
    for t in &tracked {
        files
            .entry(t.def.path.as_str())
            .or_default()
            .push(t.def.def.clone());
    }
    let mut out = BTreeMap::new();
    for t in &tracked {
        let defs = &files[t.def.path.as_str()];
        let i = t.def.index as usize;
        out.insert(
            t.lineage,
            Place {
                address: address(&t.def.path, &defs[i].name),
                own: own_name(defs, i).to_string(),
                container: container(defs, i).map(|p| address(&t.def.path, &defs[p].name)),
            },
        );
    }
    Ok(out)
}

/// Whether the diff lists the pair `from -> to` itself: under `moved`, or under
/// `changed` or `reordered` with where it was.
fn lists_pair(d: &SemanticDiff, from: &str, to: &str) -> bool {
    d.moved.iter().any(|m| m.from == from && m.to == to)
        || d.changed
            .iter()
            .any(|c| c.address == to && c.from.as_deref() == Some(from))
        || d.reordered
            .iter()
            .any(|r| r.address == to && r.from.as_deref() == Some(from))
}

/// The two properties of the semantic diff from `a` to `b`, judged by the lineages the
/// two commits share (the store must hold both histories):
///
/// - **complete**: a definition whose address or own name differs between the two ends
///   is listed as that pair (moved, or changed or reordered with where it was); or it
///   kept its own name and its container is such a pair, listed or carried in turn; or
///   the file it was in, or the file it is in, is the same at both ends (only the files
///   that differ take part in a diff, so it never saw one end of the pair).
/// - **guesses are marked**: when a guess carried the lineage from one end to the other
///   (an event with a score at a commit in the history of exactly one end), the entry
///   that lists the definition, in whatever list, carries a score. This too is asked
///   only where the diff saw both ends: when one of the two files is the same at both
///   ends, the entry at the definition's address pairs it with another definition (the
///   one that was at that address), and that pairing rests on no guess.
pub fn diff_is_complete(
    repo: &Repo,
    store: &mut SqliteStore,
    a: &CommitId,
    b: &CommitId,
    options: &Options,
) -> Result<(), String> {
    let d = semantic_diff(repo, store, a, b, options).map_err(|e| format!("semantic_diff: {e}"))?;
    let store = &*store;
    let (old, new) = (
        places(repo, store, a, options)?,
        places(repo, store, b, options)?,
    );
    let history = |c: &CommitId| -> Result<BTreeSet<Oid>, String> {
        Ok(repo
            .walk(std::slice::from_ref(c))
            .map_err(|e| format!("walk: {e}"))?
            .into_iter()
            .map(|i| i.id.0)
            .collect())
    };
    let (in_a, in_b) = (history(a)?, history(b)?);
    // Whether the file at `path` is the same at both ends.
    let untouched = |path: &str| -> Result<bool, String> {
        let at = |c: &CommitId| repo.blob_at(c, path).map_err(|e| format!("blob_at: {e}"));
        let (x, y) = (at(a)?, at(b)?);
        Ok(x.is_some() && x == y)
    };
    for (lineage, from) in &old {
        let Some(to) = new.get(lineage) else {
            continue;
        };
        if from.address != to.address || from.own != to.own {
            // Up through the containers while each is carried under its own name.
            let (mut x, mut y) = (from, to);
            let mut found = lists_pair(&d, &x.address, &y.address)
                || untouched(parse_address(&x.address).0)?
                || untouched(parse_address(&y.address).0)?;
            while !found && x.own == y.own {
                let (Some(cx), Some(cy)) = (&x.container, &y.container) else {
                    break;
                };
                if cx == cy {
                    break;
                }
                if lists_pair(&d, cx, cy) {
                    found = true;
                    break;
                }
                // The containers need not share a lineage: the diff may have matched
                // them itself. Go on up only through a pair it could have carried.
                let up = old
                    .values()
                    .find(|p| p.address == *cx)
                    .zip(new.values().find(|p| p.address == *cy));
                let Some((px, py)) = up else {
                    break;
                };
                (x, y) = (px, py);
            }
            if !found {
                return Err(format!(
                    "{} -> {} (lineage {}) is in no list of the diff: {d:?}",
                    from.address,
                    to.address,
                    lineage.short()
                ));
            }
        }
        let guessed = store
            .events(*lineage)
            .map_err(|e| format!("events({}): {e}", lineage.short()))?
            .iter()
            .any(|e| e.guess.is_some() && in_a.contains(&e.commit) != in_b.contains(&e.commit));
        if !guessed
            || untouched(parse_address(&from.address).0)?
            || untouched(parse_address(&to.address).0)?
        {
            continue;
        }
        let at = &to.address;
        let scores: Vec<Option<f64>> = (d.changed.iter())
            .filter(|c| c.address == *at)
            .map(|c| c.guess)
            .chain(
                (d.reordered.iter())
                    .filter(|r| r.address == *at)
                    .map(|r| r.guess),
            )
            .chain(d.moved.iter().filter(|m| m.to == *at).map(|m| m.guess))
            .chain(
                (d.references_updated.iter())
                    .filter(|u| u.address == *at)
                    .map(|u| u.guess),
            )
            .collect();
        if scores.iter().any(Option::is_none) {
            return Err(format!(
                "{at} (lineage {}) was carried across by a guess and is listed without a \
                 score: {d:?}",
                lineage.short()
            ));
        }
    }
    Ok(())
}
