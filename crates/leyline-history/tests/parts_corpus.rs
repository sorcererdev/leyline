//! Every version of every language file in the full history of a real repository, cut into
//! parts and put together again. Ignored: it needs the clone made by
//! `scripts/fetch-corpora.sh sorcerer-ide`. It asserts nothing about time.
//!
//! Run: `cargo test --release -p sorcerer-leyline-history --test parts_corpus -- --ignored --nocapture`

use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, Instant};

use sorcerer_leyline_history::{BlobId, Repo};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::{Grammars, Ready, TextId, analyze, for_path, parts, whole};

/// What the parts of the whole history come to.
#[derive(Default)]
struct Totals {
    files: usize,
    bytes: usize,
    refused: Vec<String>,
    texts: BTreeSet<TextId>,
    /// The bytes of the distinct parts, each without its members.
    own_bytes: usize,
    analyzing: Duration,
    cutting: Duration,
    /// The largest file: its size, and the times for it alone.
    largest: (usize, Duration, Duration),
}

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn every_file_version_of_the_corpus_is_given_back() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/corpora/sorcerer-ide");
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let mut totals = Totals::default();
    for (path, blob) in &file_versions(&repo) {
        if let Some(lang) = for_path(path) {
            let bytes = repo.read_blob(blob).unwrap();
            cut_and_give_back(&mut totals, grammars().ready(lang).unwrap(), path, &bytes);
        }
    }
    println!(
        "{} file versions of {} bytes: {} distinct texts, {} bytes in their own pieces; \
         analyze {:?}, parts {:?}; the largest file ({} bytes): analyze {:?}, parts {:?}",
        totals.files,
        totals.bytes,
        totals.texts.len(),
        totals.own_bytes,
        totals.analyzing,
        totals.cutting,
        totals.largest.0,
        totals.largest.1,
        totals.largest.2,
    );
    assert_eq!(totals.refused, Vec::<String>::new(), "cuts refused");
    assert!(totals.files > 3_000, "only {} files", totals.files);
}

/// Each file version of the history: a path and the blob it had, each pair once.
fn file_versions(repo: &Repo) -> BTreeSet<(String, BlobId)> {
    let head = repo.resolve("HEAD").unwrap();
    let mut versions = BTreeSet::new();
    for commit in repo.walk(&[head]).unwrap() {
        for change in repo
            .changed_paths(commit.parents.first(), &commit.id)
            .unwrap()
        {
            versions.extend(change.new.map(|blob| (change.path, blob)));
        }
    }
    versions
}

fn cut_and_give_back(totals: &mut Totals, lang: &Ready, path: &str, bytes: &[u8]) {
    let started = Instant::now();
    let defs = analyze(lang, bytes);
    let analyzed = started.elapsed();
    let started = Instant::now();
    let cut = parts(&defs, bytes);
    let cutting = started.elapsed();
    totals.files += 1;
    totals.bytes += bytes.len();
    totals.analyzing += analyzed;
    totals.cutting += cutting;
    totals.largest = totals.largest.max((bytes.len(), analyzed, cutting));
    let Ok(cut) = cut else {
        totals.refused.push(path.to_string());
        return;
    };
    assert!(whole(&cut, 0) == bytes, "{path} is not given back");
    for (part, def) in cut.parts.iter().zip(&defs.defs) {
        let range = &bytes[def.start_byte as usize..def.end_byte as usize];
        assert_eq!(part.text, TextId::of(range), "{path}: {}", def.name);
        if totals.texts.insert(part.text) {
            totals.own_bytes += part.pieces.iter().map(Vec::len).sum::<usize>();
        }
    }
}
