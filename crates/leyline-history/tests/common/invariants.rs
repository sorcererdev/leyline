//! What a commit of an indexed history holds, and the invariants every commit satisfies.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::{CommitId, Options, Repo, events_at, lineages_at};
use sorcerer_leyline_store::{EventKind, LineageId, LineageStore, SqliteStore};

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
