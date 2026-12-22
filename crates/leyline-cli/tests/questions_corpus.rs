//! The question commands on a real project, httpx, with the real indexer (design 9): the
//! answers of the exam's twelve `users` and `uses` questions, pinned.
//!
//! The test that needs the indexer is ignored: it needs `target/corpora/httpx`
//! (`scripts/fetch-corpora.sh`) and the program `LEYLINE_SCIP_PYTHON` names, with `node`
//! on `PATH`. Without the indexer it says why and returns; with `LEYLINE_REQUIRE_TOOLS`
//! set it fails instead. Its store is under `target/questions-corpus/`, emptied by each
//! run; the corpus clone is only read. With `LEYLINE_BLESS=1` it writes the expected
//! files instead of comparing.
//!
//! Run: `LEYLINE_SCIP_PYTHON=$PWD/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python
//! cargo test --release -p sorcerer-leyline --test questions_corpus -- --ignored --nocapture`

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

use sorcerer_leyline_platform::paths;

use common::corpora::{HTTPX_COMMIT, blessing, corpus, corpus_home, target_dir};

static HEAVY: Mutex<()> = Mutex::new(());

/// The lock every test that runs the indexer or the binary holds.
fn heavy() -> MutexGuard<'static, ()> {
    HEAVY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the indexer is found as the command line finds it; else says why the test
/// skips, or fails when `LEYLINE_REQUIRE_TOOLS` is set.
fn indexer(test: &str) -> bool {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = sorcerer_leyline_deps::config_of(python).expect("python has deps.toml");
    let why = match std::env::var_os("LEYLINE_SCIP_PYTHON") {
        None => "LEYLINE_SCIP_PYTHON is not set".to_string(),
        Some(_) => match sorcerer_leyline_deps::find(config) {
            Ok(_) => return true,
            Err(e) => e.reason(),
        },
    };
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} needs the indexer and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: skipped: {why}");
    false
}

/// `target/questions-corpus/<name>`, empty.
fn work(name: &str) -> PathBuf {
    let dir = target_dir().join("questions-corpus").join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    paths::canonical(&dir).unwrap()
}

fn expected_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-expected")
}

/// The command lines of the questions, one a row, from `httpx-questions.txt`.
fn rows() -> Vec<String> {
    let path = expected_dir().join("httpx-questions.txt");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
        .lines()
        .map(str::to_string)
        .collect()
}

/// Where the answer of row `n` (from 1) is expected.
fn expected_path(n: usize) -> PathBuf {
    expected_dir().join("questions").join(format!("{n}.json"))
}

/// `leyline -C <repo> --store <store> <args>` with this process's environment (the
/// indexer included), expecting success: stdout.
fn mj(repo: &Path, store: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args)
        .output()
        .expect("run leyline");
    assert!(
        out.status.success(),
        "leyline {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

#[test]
fn the_list_holds_twelve_questions() {
    let rows = rows();
    assert_eq!(rows.len(), 12);
    for row in &rows {
        let words: Vec<&str> = row.split(' ').collect();
        assert!(
            matches!(words.as_slice(), ["users" | "uses", target] if target.contains(':')),
            "{row}"
        );
    }
}

#[test]
#[ignore]
fn the_answers_on_httpx_are_pinned() {
    let test = "the_answers_on_httpx_are_pinned";
    if !indexer(test) {
        return;
    }
    let _lock = heavy();
    let repo = corpus("httpx");
    let store = work("pinned").join("store.db");
    let mut differ = Vec::new();
    for (i, row) in rows().iter().enumerate() {
        let n = i + 1;
        let mut args: Vec<&str> = row.split(' ').collect();
        args.extend(["--json", "--at", HTTPX_COMMIT]);
        let answer = mj(&repo, &store, &args);
        let path = expected_path(n);
        if blessing() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &answer).unwrap();
            eprintln!("wrote {}", path.display());
            continue;
        }
        let expected = std::fs::read(&path).unwrap_or_else(|e| {
            panic!(
                "cannot read {} ({e}), the answer expected of `{row}`: run with \
                 LEYLINE_BLESS=1 to write it",
                path.display()
            )
        });
        if answer != expected {
            differ.push(format!("{n}: {row}"));
        }
    }
    assert!(
        differ.is_empty(),
        "the answers differ from those in {}:\n{}",
        expected_dir().join("questions").display(),
        differ.join("\n")
    );
}
