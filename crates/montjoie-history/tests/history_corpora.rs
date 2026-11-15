//! Indexing the full history of the real corpora, for timing. Ignored: it needs the
//! clones made by `scripts/fetch-corpora.sh`, and it asserts nothing about time.
//!
//! Run: `cargo test --release -p montjoie-history --test history_corpora -- --ignored --nocapture`

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

use montjoie_history::{Options, Repo, events_at, index_history, lineages_at};
use montjoie_store::{LineageStore, SqliteStore};

fn measure(name: &str) {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let corpus = target.join("corpora").join(name);
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    // The store goes under target/, never inside the corpus.
    let dir = tempfile::tempdir_in(&target).unwrap();
    let langs: Vec<(&str, u32)> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version))
        .collect();
    let mut store = SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap();
    let start = Instant::now();
    let summary = index_history(
        &repo,
        &mut store,
        std::slice::from_ref(&head),
        &Options::default(),
    )
    .unwrap();
    let elapsed = start.elapsed();
    // Guesses: over every lineage present at some commit.
    let walk = repo.walk(std::slice::from_ref(&head)).unwrap();
    let mut lineages = BTreeSet::new();
    for c in &walk {
        for t in lineages_at(&repo, &store, &c.id, &Options::default()).unwrap() {
            lineages.insert(t.lineage);
        }
    }
    let (mut events, mut guesses) = (0usize, 0usize);
    for l in &lineages {
        let list = store.events(*l).unwrap();
        events += list.len();
        guesses += list.iter().filter(|e| e.guess.is_some()).count();
    }
    // One `events_at` call per lineage present at HEAD, each timed on its own.
    let at_head = lineages_at(&repo, &store, &head, &Options::default()).unwrap();
    let mut slowest = 0.0f64;
    let calls = Instant::now();
    for t in &at_head {
        let one = Instant::now();
        events_at(&repo, &store, t.lineage, &head).unwrap();
        slowest = slowest.max(one.elapsed().as_secs_f64());
    }
    let mean = calls.elapsed().as_secs_f64() / at_head.len().max(1) as f64;
    println!(
        "{name}: events_at over {} lineages at HEAD: mean {:.1} ms, slowest {:.1} ms",
        at_head.len(),
        mean * 1000.0,
        slowest * 1000.0
    );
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
