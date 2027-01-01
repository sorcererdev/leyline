//! Indexing the full history of the real corpora, for timing. Ignored: it needs the
//! clones made by `scripts/fetch-corpora.sh`, and it asserts nothing about time.
//!
//! Run: `cargo test --release -p sorcerer-leyline-history --test history_corpora -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use sorcerer_leyline_history::{
    CommitId, CommitInfo, HistorySummary, Options, Repo, events_at, index_history, lineages_at,
    tree_listings_on_this_thread,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::{EventKind, LineageId, LineageStore, SqliteStore};

fn measure(name: &str) {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let (repo, head) = open_corpus(&target, name);
    // The store goes under target/, never inside the corpus.
    let dir = tempfile::tempdir_in(&target).unwrap();
    let mut store = open_timing_store(dir.path());
    let (summary, elapsed, listings) = index_timed(&repo, &mut store, &head);
    // Guesses: over every lineage present at some commit.
    let walk = repo.walk(std::slice::from_ref(&head)).unwrap();
    let (lineages, held) = check_one_definition_per_lineage(name, &repo, &store, &walk);
    check_no_lineage_ends_without_deleted(name, &repo, &store, &walk, &held);
    let (events, guesses) = count_events(name, &store, &lineages);
    print_copies(name, &store, &lineages, listings);
    time_events_at_head(name, &repo, &store, &head);
    println!(
        "{name}: {:.2} s; commits {}, processed {}, events {} (seen over {} lineages: {}, \
         of which guesses {}), shallow {}",
        elapsed.as_secs_f64(),
        summary.commits,
        summary.processed,
        summary.events,
        lineages.len(),
        events,
        guesses,
        summary.shallow
    );
}

/// The corpus `name` under `target`, opened, and its HEAD.
fn open_corpus(target: &Path, name: &str) -> (Repo, CommitId) {
    let corpus = target.join("corpora").join(name);
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    (repo, head)
}

/// A store in `dir` for every language there is.
fn open_timing_store(dir: &Path) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.join("store.db"), &langs).unwrap()
}

/// Indexes the history of `head`; the summary, the time it took and how many commits
/// listed a tree.
fn index_timed(
    repo: &Repo,
    store: &mut SqliteStore,
    head: &CommitId,
) -> (HistorySummary, Duration, u64) {
    let listings = tree_listings_on_this_thread();
    let start = Instant::now();
    let summary = index_history(
        repo,
        store,
        grammars(),
        std::slice::from_ref(head),
        &Options::default(),
    )
    .unwrap();
    let elapsed = start.elapsed();
    let listings = tree_listings_on_this_thread() - listings;
    (summary, elapsed, listings)
}

/// Asks `lineages_at` at every commit of `walk`, prints how long it took and checks no
/// lineage is on two definitions at one commit; every lineage seen, and those each
/// commit holds. Duplicates: definitions that share a lineage with another at the same
/// commit, over every commit.
fn check_one_definition_per_lineage(
    name: &str,
    repo: &Repo,
    store: &SqliteStore,
    walk: &[CommitInfo],
) -> (BTreeSet<LineageId>, BTreeMap<CommitId, BTreeSet<LineageId>>) {
    let mut lineages = BTreeSet::new();
    let mut duplicates = 0usize;
    let checking = Instant::now();
    let mut held: BTreeMap<CommitId, BTreeSet<LineageId>> = BTreeMap::new();
    for c in walk {
        let mut here = BTreeSet::new();
        for t in lineages_at(repo, store, &c.id, &Options::default()).unwrap() {
            if !here.insert(t.lineage) {
                duplicates += 1;
            }
            lineages.insert(t.lineage);
        }
        held.insert(c.id.clone(), here);
    }
    println!(
        "{name}: lineages_at over all {} commits: {:.2} s; definitions sharing a lineage: {duplicates}",
        walk.len(),
        checking.elapsed().as_secs_f64()
    );
    assert_eq!(
        duplicates, 0,
        "{name}: a lineage on two definitions at one commit"
    );
    (lineages, held)
}

/// Lost: a lineage a parent holds that the commit neither holds nor has a `deleted`
/// for, seen from the commit.
fn check_no_lineage_ends_without_deleted(
    name: &str,
    repo: &Repo,
    store: &SqliteStore,
    walk: &[CommitInfo],
    held: &BTreeMap<CommitId, BTreeSet<LineageId>>,
) {
    let losing = Instant::now();
    let mut lost = 0usize;
    for c in walk {
        let here = &held[&c.id];
        let mut gone: BTreeSet<LineageId> = BTreeSet::new();
        for p in &c.parents {
            gone.extend(held[p].difference(here).copied());
        }
        for l in gone {
            let events = events_at(repo, store, l, &c.id).unwrap();
            if !events.iter().any(|e| e.kind == EventKind::Deleted) {
                lost += 1;
            }
        }
    }
    println!(
        "{name}: lineages lost over all commits: {lost} (checked in {:.2} s)",
        losing.elapsed().as_secs_f64()
    );
    assert_eq!(lost, 0, "{name}: a lineage ends without a `deleted`");
}

/// The events stored for `lineages` and how many are guesses; prints them by kind.
fn count_events(name: &str, store: &SqliteStore, lineages: &BTreeSet<LineageId>) -> (usize, usize) {
    let (mut events, mut guesses) = (0usize, 0usize);
    let mut by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    for l in lineages {
        let list = store.events(*l).unwrap();
        events += list.len();
        guesses += list.iter().filter(|e| e.guess.is_some()).count();
        for e in &list {
            *by_kind.entry(e.kind.as_str()).or_default() += 1;
        }
    }
    println!("{name}: events by kind: {by_kind:?}");
    (events, guesses)
}

/// Prints how many of the events of `lineages` are creations as a copy, and how many
/// commits listed a tree.
fn print_copies(name: &str, store: &SqliteStore, lineages: &BTreeSet<LineageId>, listings: u64) {
    let copies: usize = lineages
        .iter()
        .flat_map(|l| store.events(*l).unwrap())
        .filter(|e| e.kind == EventKind::Created && e.copied_from.is_some())
        .count();
    println!("{name}: created with copied_from: {copies}; commits that listed a tree: {listings}");
}

/// One `events_at` call per lineage present at HEAD, each timed on its own.
fn time_events_at_head(name: &str, repo: &Repo, store: &SqliteStore, head: &CommitId) {
    let at_head = lineages_at(repo, store, head, &Options::default()).unwrap();
    let mut slowest = 0.0f64;
    let calls = Instant::now();
    for t in &at_head {
        let one = Instant::now();
        events_at(repo, store, t.lineage, head).unwrap();
        slowest = slowest.max(one.elapsed().as_secs_f64());
    }
    let mean = calls.elapsed().as_secs_f64() / at_head.len().max(1) as f64;
    println!(
        "{name}: events_at over {} lineages at HEAD: mean {:.1} ms, slowest {:.1} ms",
        at_head.len(),
        mean * 1000.0,
        slowest * 1000.0
    );
}

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn httpx_full_history() {
    measure("httpx");
}

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn olifant_full_history() {
    measure("olifant");
}
