//! The semantic diff on the real corpora, for timing and for reading. Ignored: it needs
//! the clones made by `scripts/fetch-corpora.sh`, and it asserts nothing about time.
//!
//! Run: `cargo test --release -p sorcerer-leyline-history --test diff_corpora -- --ignored --nocapture`

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

use sorcerer_leyline_history::{Options, Repo, SemanticDiff, index_history, semantic_diff};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::SqliteStore;

/// Every address of the diff is in one list only: those at the second commit, and those
/// at the first.
fn each_address_once(d: &SemanticDiff) {
    let mut at_b: BTreeSet<&str> = BTreeSet::new();
    let b_side = d
        .added
        .iter()
        .chain(d.changed.iter().map(|c| &c.address))
        .chain(d.reordered.iter().map(|r| &r.address))
        .chain(d.moved.iter().map(|m| &m.to))
        .chain(d.references_updated.iter().map(|u| &u.address));
    for a in b_side {
        assert!(at_b.insert(a), "{a} is in two lists");
    }
    let mut at_a: BTreeSet<&str> = BTreeSet::new();
    let a_side = d
        .removed
        .iter()
        .chain(d.changed.iter().filter_map(|c| c.from.as_ref()))
        .chain(d.reordered.iter().filter_map(|r| r.from.as_ref()))
        .chain(d.moved.iter().map(|m| &m.from));
    for a in a_side {
        assert!(at_a.insert(a), "{a} is in two lists");
    }
    for a in &d.removed {
        assert!(!d.added.contains(a), "{a} is both added and removed");
    }
}

fn measure(name: &str, from: &str, to: &str) {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let corpus = target.join("corpora").join(name);
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let (a, b) = (repo.resolve(from).unwrap(), repo.resolve(to).unwrap());
    // The store goes under target/, never inside the corpus.
    let dir = tempfile::tempdir_in(&target).unwrap();
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let mut store = SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap();
    let options = Options::default();
    let indexing = Instant::now();
    index_history(
        &repo,
        &mut store,
        grammars(),
        &[a.clone(), b.clone()],
        &options,
    )
    .unwrap();
    println!(
        "{name}: indexing the history of {from} and {to}: {:.2} s",
        indexing.elapsed().as_secs_f64()
    );
    let start = Instant::now();
    let d = semantic_diff(&repo, &mut store, grammars(), &a, &b, &options).unwrap();
    let elapsed = start.elapsed().as_secs_f64();
    let again = semantic_diff(&repo, &mut store, grammars(), &a, &b, &options).unwrap();
    assert_eq!(d, again, "{name}: two runs differ");
    each_address_once(&d);
    let guesses = d.changed.iter().filter(|c| c.guess.is_some()).count()
        + d.reordered.iter().filter(|r| r.guess.is_some()).count()
        + d.moved.iter().filter(|m| m.guess.is_some()).count();
    let flagged = d.moved.iter().filter(|m| m.references_updated).count();
    println!(
        "{name}: diff {from}..{to}: {elapsed:.3} s; added {}, removed {}, changed {}, \
         reordered {}, moved {} (of which references updated {flagged}), \
         references updated {}, formatting only {} files; guesses {guesses}",
        d.added.len(),
        d.removed.len(),
        d.changed.len(),
        d.reordered.len(),
        d.moved.len(),
        d.references_updated.len(),
        d.formatting_only_files,
    );
    for c in &d.changed {
        println!(
            "  changed {} {}{}{}{}",
            c.address,
            c.kind.as_str(),
            c.from
                .as_ref()
                .map_or(String::new(), |f| format!(", was {f}")),
            if c.renaming.is_empty() {
                String::new()
            } else {
                format!(" {:?}", c.renaming)
            },
            c.guess
                .map_or(String::new(), |g| format!(" (guess {g:.2})")),
        );
    }
    let suffix = |g: Option<f64>| g.map_or(String::new(), |g| format!(" (guess {g:.2})"));
    for r in &d.reordered {
        let was = r
            .from
            .as_ref()
            .map_or(String::new(), |f| format!(", was {f}"));
        println!("  reordered {}{was}{}", r.address, suffix(r.guess));
    }
    for m in &d.moved {
        let flag = if m.references_updated {
            " (references updated)"
        } else {
            ""
        };
        println!("  moved {} -> {}{flag}{}", m.from, m.to, suffix(m.guess));
    }
    for u in &d.references_updated {
        println!("  references updated {}{}", u.address, suffix(u.guess));
    }
}

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn httpx_between_releases() {
    measure("httpx", "0.23.0", "0.28.1");
}

/// The tip against its 100th ancestor on the first-parent chain. The chain is 150
/// commits long, and its root holds no language file.
#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn olifant_tip_against_its_100th_first_parent_ancestor() {
    measure("olifant", "HEAD~100", "HEAD");
}
