//! What the lineage tests share: stores indexed in a given order, and the invariants
//! every commit of an indexed history satisfies. Used by the scripted histories of
//! `lineage.rs` and the generated ones of `generated_histories.rs`.

// Each test binary uses its own part of this module.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

use montjoie_history::{CommitId, Options, Repo, events_at, index_history, lineages_at};
use montjoie_store::{EventKind, LineageId, LineageStore, SqliteStore};

pub fn open_store(dir: &tempfile::TempDir, name: &str) -> SqliteStore {
    let langs: Vec<(&str, u32)> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version))
        .collect();
    SqliteStore::open(&dir.path().join(name), &langs).unwrap()
}

/// A fresh store for `repo`, indexed by one `index_history` call per entry of `runs`,
/// in order; and how many events those calls wrote.
pub fn indexed(
    repo: &Repo,
    dir: &tempfile::TempDir,
    name: &str,
    runs: &[Vec<CommitId>],
) -> (SqliteStore, u32) {
    let mut store = open_store(dir, name);
    let mut events = 0;
    for tips in runs {
        events += index_history(repo, &mut store, tips, &Options::default())
            .unwrap()
            .events;
    }
    (store, events)
}

/// A definition at a commit: its path, its name and its lineage.
pub type Holder = (String, String, LineageId);

/// A commit as the store answers for it: its definitions in (path, index) order.
pub struct Seen {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub held: Vec<Holder>,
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
) -> Vec<Seen> {
    repo.walk(tips)
        .unwrap()
        .into_iter()
        .map(|c| Seen {
            held: lineages_at(repo, store, &c.id, options)
                .unwrap()
                .into_iter()
                .map(|t| (t.def.path, t.def.def.name, t.lineage))
                .collect(),
            id: c.id,
            parents: c.parents,
        })
        .collect()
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
                let events = events_at(repo, store, *lineage, &c.id).unwrap();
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
    let by_oid: BTreeMap<_, &Seen> = commits.iter().map(|c| (&c.id.0, c)).collect();
    let all: BTreeSet<LineageId> = commits
        .iter()
        .flat_map(|c| c.held.iter().map(|(_, _, l)| *l))
        .collect();
    for lineage in all {
        for e in store.events(lineage).unwrap() {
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

/// Panics unless every commit reachable from `tips` satisfies the three invariants.
pub fn assert_invariants(repo: &Repo, store: &SqliteStore, tips: &[CommitId], options: &Options) {
    let commits = observe(repo, store, tips, options);
    for result in [
        one_address(&commits),
        no_loss(repo, store, &commits),
        no_false_death(store, &commits),
    ] {
        if let Err(e) = result {
            panic!("{e}");
        }
    }
}
