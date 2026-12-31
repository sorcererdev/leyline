//! Real corpora: Olifant (Haskell), httpx (Python) and this repository's own history
//! (Rust), pinned by `scripts/fetch-corpora.sh`. Every test that reads a corpus is
//! ignored: they need the clones and, for some of them, `ruff`, `ormolu` and `rustfmt`.
//! The tests of this file's own helpers, which need none of that, run with the rest of
//! the suite.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use serde_json::Value;
use sorcerer_leyline_lang::{Hash, Ready, analyze};
use sorcerer_leyline_platform::testing;

use common::corpora::{
    HTTPX_COMMIT, MONTJOIE_COMMIT, OLIFANT_COMMIT, blessing, corpus, corpus_home,
    target_dir_from_env, under_target,
};

/// How many Olifant files ormolu may reject before the formatter test fails.
const MAX_ORMOLU_REJECTED: usize = 5;

/// `leyline defs --json --at <commit>` on `repo` with the store at `store`; stdout bytes.
fn defs_json(repo: &Path, store: &Path, commit: &str, threads: u32) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(["defs", "--json", "--at", commit])
        .env("RAYON_NUM_THREADS", threads.to_string())
        .output()
        .expect("run leyline");
    assert!(
        out.status.success(),
        "leyline defs failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn definitions(stdout: &[u8]) -> Vec<Value> {
    let v: Value = serde_json::from_slice(stdout).expect("defs --json is JSON");
    v["definitions"].as_array().expect("definitions").clone()
}

#[test]
#[ignore]
fn both_corpora_index_and_are_deterministic() {
    for (name, commit) in [("httpx", HTTPX_COMMIT), ("olifant", OLIFANT_COMMIT)] {
        let repo = corpus(name);
        let tmp = tempfile::tempdir().unwrap();
        let one = defs_json(&repo, &tmp.path().join("one.db"), commit, 1);
        let eight = defs_json(&repo, &tmp.path().join("eight.db"), commit, 8);
        assert!(
            one == eight,
            "{name}: output differs between 1 and 8 threads"
        );
        let n = definitions(&one).len();
        assert!(n > 0, "{name}: no definitions");
        eprintln!("{name}: {n} definitions, identical with 1 and 8 threads");
    }
}

#[test]
#[ignore]
fn olifant_haskell_partial_rate_is_within_bounds() {
    let repo = corpus("olifant");
    let tmp = tempfile::tempdir().unwrap();
    let out = defs_json(&repo, &tmp.path().join("s.db"), OLIFANT_COMMIT, 8);
    let defs = definitions(&out);
    let hs: Vec<_> = defs.iter().filter(|d| d["language"] == "haskell").collect();
    let partial = hs.iter().filter(|d| d["partial"] == true).count();
    let rate = partial as f64 / hs.len() as f64;
    eprintln!(
        "olifant: {} definitions, {} Haskell, {partial} partial, rate {:.4}",
        defs.len(),
        hs.len(),
        rate
    );
    assert!(!hs.is_empty(), "no Haskell definitions");
    assert!(
        rate <= 0.05,
        "Haskell partial rate {rate:.4} ({partial} of {}) is over 0.05",
        hs.len()
    );
}

// ---------------------------------------------------------------------------------------
// Formatter invariance

fn files_under(dir: &Path, ext: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, ext, out);
            } else if path.extension().is_some_and(|e| e == ext) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, ext, &mut out);
    out.sort();
    out
}

/// Runs `cmd args` with `source` on stdin; stdout, or the error text when it fails.
fn pipe(cmd: &str, args: &[&str], source: &str) -> Result<String, String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{cmd} does not run: {e}"));
    let mut stdin = child.stdin.take().unwrap();
    let input = source.as_bytes().to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    if out.status.success() {
        Ok(String::from_utf8(out.stdout).unwrap())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

type Row = (String, Hash, Hash); // kind, shape, skeleton

/// name -> (kind, shape, skeleton). Names are unique within a file (repeats carry `#n`
/// ordinals); this asserts it, so that two definitions cannot collapse into one entry
/// and hide a difference.
fn rows(lang: &Ready, source: &str) -> BTreeMap<String, Row> {
    let defs = analyze(lang, source.as_bytes()).defs;
    let count = defs.len();
    let rows: BTreeMap<String, Row> = defs
        .into_iter()
        .map(|d| (d.name, (d.kind, d.shape, d.skeleton)))
        .collect();
    assert_eq!(rows.len(), count, "definition names repeat within a file");
    rows
}

/// The `path:name  <variant>` lines for definitions the formatted text changes, adds or
/// removes, compared with the original.
fn differences(
    lang: &Ready,
    path: &str,
    source: &str,
    formatted: &str,
    variant: &str,
    out: &mut Vec<String>,
) {
    let before = rows(lang, source);
    let after = rows(lang, formatted);
    for (name, row) in &before {
        if after.get(name) != Some(row) {
            out.push(format!("{path}:{name}  {variant}"));
        }
    }
    for name in after.keys().filter(|n| !before.contains_key(*n)) {
        out.push(format!("{path}:{name}  {variant}"));
    }
}

/// Compares `lines` with the checked-in expected file (comment lines starting `#` are
/// ignored); on a mismatch panics with the lines added and removed.
fn check_expected(file: &str, mut lines: Vec<String>) {
    lines.sort();
    lines.dedup();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus-expected")
        .join(file);
    if blessing() {
        let header = std::fs::read_to_string(&path)
            .map(|t| {
                t.lines()
                    .take_while(|l| l.starts_with('#'))
                    .map(|l| format!("{l}\n"))
                    .collect::<String>()
            })
            .unwrap_or_default();
        std::fs::write(&path, format!("{header}{}\n", lines.join("\n"))).unwrap();
        eprintln!("wrote {} ({} lines)", path.display(), lines.len());
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let expected: Vec<String> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_string)
        .collect();
    let added: Vec<_> = lines.iter().filter(|l| !expected.contains(l)).collect();
    let removed: Vec<_> = expected.iter().filter(|l| !lines.contains(l)).collect();
    assert!(
        added.is_empty() && removed.is_empty(),
        "{file}: formatter differences changed.\nadded (new, unexplained until attributed):\n{}\nremoved:\n{}",
        added
            .iter()
            .map(|l| format!("  + {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
        removed
            .iter()
            .map(|l| format!("  - {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    eprintln!("{file}: {} known differences, all as expected", lines.len());
}

/// The `ruff format` configurations of the Python formatter test in sorcerer-leyline-lang.
const RUFF_CONFIGS: &[(&str, &[&str])] = &[
    ("ruff-default", &[]),
    ("ruff-line-length-40", &["--line-length", "40"]),
    ("ruff-line-length-200", &["--line-length", "200"]),
    (
        "ruff-single-quote-skip-magic-comma",
        &[
            "--config",
            "format.quote-style = 'single'",
            "--config",
            "format.skip-magic-trailing-comma = true",
        ],
    ),
];

#[test]
#[ignore]
fn httpx_is_formatter_invariant() {
    let root = corpus("httpx");
    let lang = sorcerer_leyline_lang::adapters::testing::ready("python");
    let files = files_under(&root.join("httpx"), "py");
    assert!(!files.is_empty());
    let mut lines = Vec::new();
    for file in &files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(file).unwrap();
        for (label, args) in RUFF_CONFIGS {
            let mut argv = vec!["format", "--isolated", "--stdin-filename", "x.py"];
            argv.extend_from_slice(args);
            argv.push("-");
            let formatted = pipe("ruff", &argv, &source)
                .unwrap_or_else(|e| panic!("ruff rejected {rel} under {label}: {e}"));
            differences(lang, &rel, &source, &formatted, label, &mut lines);
        }
    }
    eprintln!(
        "httpx: {} files formatted under {} configurations",
        files.len(),
        RUFF_CONFIGS.len()
    );
    check_expected("httpx-formatter-differences.txt", lines);
}

#[test]
#[ignore]
fn olifant_is_formatter_invariant() {
    let root = corpus("olifant");
    let lang = sorcerer_leyline_lang::adapters::testing::ready("haskell");
    let files = files_under(&root.join("src"), "hs");
    assert!(!files.is_empty());
    let (mut rejected, mut lines) = (0, Vec::new());
    for file in &files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(file).unwrap();
        // The language and extensions of Olifant's own olifant.cabal.
        let args = [
            "--no-cabal",
            "--no-dot-ormolu",
            "--color",
            "never",
            "-o",
            "-XGHC2021",
            "-o",
            "-XOverloadedStrings",
            "-o",
            "-XLambdaCase",
            "-o",
            "-XDerivingStrategies",
        ];
        match pipe("ormolu", &args, &source) {
            Ok(formatted) => differences(lang, &rel, &source, &formatted, "ormolu", &mut lines),
            Err(_) => rejected += 1,
        }
    }
    eprintln!(
        "olifant: {} files, ormolu rejected {rejected} (skipped)",
        files.len()
    );
    assert!(
        rejected <= MAX_ORMOLU_REJECTED,
        "ormolu rejected {rejected} of {} Olifant files, more than {MAX_ORMOLU_REJECTED}",
        files.len()
    );
    check_expected("olifant-formatter-differences.txt", lines);
}

/// The `rustfmt` line widths of the Rust formatter test in sorcerer-leyline-lang; the corpus is
/// at the default, 100.
const RUSTFMT_WIDTHS: &[u32] = &[50, 140];

#[test]
#[ignore]
fn montjoie_is_formatter_invariant() {
    let root = corpus("montjoie");
    assert_eq!(
        git_out(&root, &["rev-parse", "HEAD"]),
        MONTJOIE_COMMIT,
        "the montjoie corpus is not at its commit: run scripts/fetch-corpora.sh"
    );
    let lang = sorcerer_leyline_lang::adapters::testing::ready("rust");
    let files = files_under(&root.join("crates"), "rs");
    assert!(!files.is_empty());
    let mut lines = Vec::new();
    for file in &files {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let source = std::fs::read_to_string(file).unwrap();
        for width in RUSTFMT_WIDTHS {
            let config = format!("max_width={width}");
            // The edition of the workspace's Cargo.toml.
            let args = ["--emit", "stdout", "--edition", "2024", "--config", &config];
            let formatted = pipe("rustfmt", &args, &source)
                .unwrap_or_else(|e| panic!("rustfmt rejected {rel} at {width}: {e}"));
            let label = format!("rustfmt-max-width-{width}");
            differences(lang, &rel, &source, &formatted, &label, &mut lines);
        }
    }
    eprintln!(
        "montjoie: {} files formatted at {} widths",
        files.len(),
        RUSTFMT_WIDTHS.len()
    );
    check_expected("montjoie-formatter-differences.txt", lines);
}

#[test]
#[ignore]
fn report_timings() {
    // A measurement harness: it only reports, and never fails on a time.
    for (name, commit) in [("httpx", HTTPX_COMMIT), ("olifant", OLIFANT_COMMIT)] {
        let repo = corpus(name);
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("s.db");
        let t = Instant::now();
        let cold = defs_json(&repo, &store, commit, 8);
        let cold_t = t.elapsed();
        let t = Instant::now();
        let warm = defs_json(&repo, &store, commit, 8);
        let warm_t = t.elapsed();
        eprintln!(
            "{name}: {} definitions; cold {:.2?}, warm {:.2?}; warm output identical: {}",
            definitions(&cold).len(),
            cold_t,
            warm_t,
            cold == warm
        );
    }
}

// ---------------------------------------------------------------------------------------
// The full histories: determinism, the labelled lineage facts, and timings

const CORPORA: [(&str, &str); 2] = [("httpx", HTTPX_COMMIT), ("olifant", OLIFANT_COMMIT)];

/// How many definitions the determinism and timing tests read lineages for.
const SAMPLE: usize = 50;

/// `leyline -C <repo> --store <store> <args>` with `threads` worker threads and no
/// indexer found: whether it succeeded, stdout, and stderr.
fn mj_status(repo: &Path, store: &Path, threads: u32, args: &[&str]) -> (bool, Vec<u8>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args)
        .env("RAYON_NUM_THREADS", threads.to_string())
        .env(
            "LEYLINE_SCIP_PYTHON",
            "/nonexistent/leyline-tests/scip-python",
        )
        .output()
        .expect("run leyline");
    (
        out.status.success(),
        out.stdout,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// [`mj_status`], expecting success; stdout.
fn mj(repo: &Path, store: &Path, threads: u32, args: &[&str]) -> Vec<u8> {
    let (ok, stdout, stderr) = mj_status(repo, store, threads, args);
    assert!(ok, "leyline {args:?} failed: {stderr}");
    stdout
}

fn json(stdout: &[u8]) -> Value {
    serde_json::from_slice(stdout).expect("JSON output")
}

/// `git -C <repo> <args>`, trimmed stdout. Only ever read-only commands.
fn git_out(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A fixed selection of `SAMPLE` addresses at `commit`: the addresses `defs --json`
/// lists, sorted, taken at positions `i * len / SAMPLE` for `i` in `0..SAMPLE`.
fn sample_addresses(repo: &Path, store: &Path, commit: &str) -> Vec<String> {
    let mut all: Vec<String> = definitions(&defs_json(repo, store, commit, 8))
        .iter()
        .map(|d| d["address"].as_str().unwrap().to_string())
        .collect();
    all.sort();
    all.dedup();
    assert!(all.len() >= SAMPLE, "fewer than {SAMPLE} definitions");
    (0..SAMPLE)
        .map(|i| all[i * all.len() / SAMPLE].clone())
        .collect()
}

/// The root commit of `commit`'s history (the last `git rev-list` lists, if several).
fn root_commit(repo: &Path, commit: &str) -> String {
    let roots = git_out(repo, &["rev-list", "--max-parents=0", commit]);
    roots.lines().last().expect("a root commit").to_string()
}

#[test]
#[ignore]
fn full_histories_index_and_are_deterministic() {
    for (name, commit) in CORPORA {
        let repo = corpus(name);
        let tmp = tempfile::tempdir().unwrap();
        let root = root_commit(&repo, commit);
        let one = tmp.path().join("one.db");
        let eight = tmp.path().join("eight.db");
        let run_both = |args: &[&str], what: &str| -> Vec<u8> {
            let a = mj(&repo, &one, 1, args);
            let b = mj(&repo, &eight, 8, args);
            assert!(a == b, "{name}: {what} differs between 1 and 8 threads");
            a
        };
        let index = json(&run_both(&["index", "--json", commit], "index"));
        let diff = json(&run_both(
            &["diff", "--json", "--no-deps", &root, commit],
            "diff",
        ));
        let addresses = sample_addresses(&repo, &one, commit);
        for address in &addresses {
            run_both(
                &["lineage", address, "--at", commit, "--json"],
                &format!("the lineage of {address}"),
            );
        }
        assert!(index["events"].as_u64().unwrap() > 0, "{name}: no events");
        assert!(
            !diff["added"].as_array().unwrap().is_empty(),
            "{name}: the diff from the root adds nothing"
        );
        eprintln!(
            "{name}: {} commits, {} events; index, diff {root}..{commit} and the lineages of \
             {} definitions are identical with 1 and 8 threads",
            index["commits"],
            index["events"],
            addresses.len()
        );
    }
}

/// One labelled fact, as the files in `tests/corpus-expected` hold them.
#[derive(Clone, Debug, Default)]
struct Fact {
    set: String,
    kind: String,
    commit: String,
    from: String,
    to: String,
    /// For a `continues` fact: `"yes"` if the definition's body changed in the commit,
    /// `"no"` if not. Empty for the other kinds and in the older fact files.
    edited: String,
}

/// The value of a `key = "value"` line, with `\"` and `\\` unescaped. A refusal says
/// only which rule broke, never the value: the file may hold facts held out.
fn toml_string(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'))?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                _ => return None,
            }
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// The facts of `<corpus>-lineage-facts.toml`, in file order, followed by those of
/// `<corpus>-lineage-facts-heldout.toml` when that file exists: in `tests/corpus-expected`,
/// or in the directory `LEYLINE_HELDOUT_DIR` names if that is set. The first file is
/// required unless `FACT_COUNTS` gives the corpus 0 tuning facts (montjoie). A corpus
/// that `LEYLINE_FACTS_CORPUS` names must have a fact file.
fn read_facts(corpus: &str) -> Vec<Fact> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-expected");
    let heldout_dir = std::env::var_os("LEYLINE_HELDOUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.clone());
    let (_, in_tune, _) = FACT_COUNTS
        .into_iter()
        .find(|c| c.0 == corpus)
        .unwrap_or_else(|| panic!("{corpus} is not a corpus of FACT_COUNTS"));
    let named = std::env::var("LEYLINE_FACTS_CORPUS").is_ok_and(|n| n == corpus);
    read_facts_in(corpus, in_tune, named, &dir, &heldout_dir)
}

/// [`read_facts`] with its inputs given: the corpus's tuning count, whether
/// `LEYLINE_FACTS_CORPUS` names it, and the two directories.
fn read_facts_in(
    corpus: &str,
    in_tune: usize,
    named: bool,
    dir: &Path,
    heldout_dir: &Path,
) -> Vec<Fact> {
    let first = dir.join(format!("{corpus}-lineage-facts.toml"));
    let heldout = heldout_dir.join(format!("{corpus}-lineage-facts-heldout.toml"));
    // A missing first file fails in `read_fact_file` unless the corpus has no tuning facts.
    let first = (in_tune > 0 || first.exists()).then_some(first.as_path());
    let heldout = heldout.exists().then_some(heldout.as_path());
    assert!(
        !named || first.is_some() || heldout.is_some(),
        "{corpus}: LEYLINE_FACTS_CORPUS names it, but it has no fact file in {} or {}",
        dir.display(),
        heldout_dir.display()
    );
    read_facts_from(first, heldout)
}

/// The facts of `first`, then those of `heldout`, each when given. Every fact of
/// `heldout` has the set `held-out` and none of `first` does: a fact is never in the
/// wrong file.
fn read_facts_from(first: Option<&Path>, heldout: Option<&Path>) -> Vec<Fact> {
    let mut facts = Vec::new();
    if let Some(first) = first {
        facts = read_fact_file(first);
        assert!(
            facts.iter().all(|f| f.set != "held-out"),
            "a held-out fact in the first file {}",
            first.display()
        );
    }
    if let Some(path) = heldout {
        let held = read_fact_file(path);
        assert!(
            held.iter().all(|f| f.set == "held-out"),
            "a fact that is not held-out in the held-out file {}",
            path.display()
        );
        facts.extend(held);
    }
    facts
}

/// The facts of one file, in file order. The files use only `[[fact]]` tables of
/// one-line string values, and anything else is refused.
fn read_fact_file(path: &Path) -> Vec<Fact> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut facts: Vec<Fact> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[fact]]" {
            facts.push(Fact::default());
            continue;
        }
        // Refusals name the fact's number in its file and the rule, never a value: the
        // file may be the held-out one.
        let number = facts.len();
        let (key, value) = line.split_once(" = ").unwrap_or_else(|| {
            panic!(
                "fact {number} in {}: a line that is not `key = value`",
                path.display()
            )
        });
        let value = toml_string(value).unwrap_or_else(|| {
            panic!(
                "fact {number} in {}: a value that is not a string",
                path.display()
            )
        });
        let fact = facts.last_mut().expect("a key before the first [[fact]]");
        match key {
            "set" => fact.set = value,
            "kind" => fact.kind = value,
            "commit" => fact.commit = value,
            "from" => fact.from = value,
            "to" => fact.to = value,
            "edited" => fact.edited = value,
            "note" => {}
            _ => panic!("fact {number} in {}: an unknown key", path.display()),
        }
    }
    let file = path.display();
    for (i, f) in facts.iter().enumerate() {
        let n = i + 1;
        assert!(
            ["tune", "held-out"].contains(&f.set.as_str()),
            "fact {n} in {file}: bad set"
        );
        assert_eq!(f.commit.len(), 40, "fact {n} in {file}: bad commit");
        let (needs_from, needs_to) = match f.kind.as_str() {
            "continues" => (true, true),
            "created" => (false, true),
            "deleted" => (true, false),
            _ => panic!("fact {n} in {file}: bad kind"),
        };
        assert_eq!(!f.from.is_empty(), needs_from, "fact {n} in {file}: from");
        assert_eq!(!f.to.is_empty(), needs_to, "fact {n} in {file}: to");
        assert!(
            ["", "yes", "no"].contains(&f.edited.as_str()),
            "fact {n} in {file}: bad edited"
        );
    }
    facts
}

/// An event as the engine reports it, from `lineage --json` or from the store.
#[derive(Debug)]
struct Ev {
    commit: String,
    kind: String,
    address: String,
    from: Option<String>,
    guess: Option<f64>,
}

impl std::fmt::Display for Ev {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {}", &self.commit[..7], self.kind, self.address)?;
        if let Some(from) = &self.from {
            write!(f, " from {from}")?;
        }
        match self.guess {
            Some(g) => write!(f, " guess {g:.3}"),
            None => write!(f, " (certain)"),
        }
    }
}

fn address_of(path: &str, name: &str) -> String {
    if name.is_empty() {
        path.to_string()
    } else {
        format!("{path}:{name}")
    }
}

/// How the engine's answer compares with a fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Correct,
    /// A `continues` fact the engine did not link: it made `to` new and left `from`'s
    /// lineage on no definition.
    Missed,
    /// Wrong, by a link that carries the guess mark (or by no link of the engine's).
    WrongGuess,
    /// Wrong, by a link without the guess mark, which the design forbids.
    WrongUnmarked,
}

/// What the engine answered for one fact.
struct Verdict {
    outcome: Outcome,
    detail: String,
}

/// An indexed corpus: the clone and a fresh store holding the history of the commits
/// asked for.
struct Indexed {
    repo: PathBuf,
    store: PathBuf,
    _tmp: tempfile::TempDir,
}

impl Indexed {
    fn new(name: &str, revs: &[&str]) -> Indexed {
        let repo = corpus(name);
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("s.db");
        let mut args = vec!["index"];
        args.extend_from_slice(revs);
        mj(&repo, &store, 8, &args);
        Indexed {
            repo,
            store,
            _tmp: tmp,
        }
    }

    /// The lineage id of `address` at `rev` from `show --json`; `None` when no
    /// definition there has that address.
    fn lineage_of(&self, address: &str, rev: &str) -> Option<String> {
        let (ok, stdout, stderr) = mj_status(
            &self.repo,
            &self.store,
            8,
            &["show", address, "--at", rev, "--json"],
        );
        if !ok {
            assert!(
                stderr.contains("no definition matches"),
                "show {address} --at {rev} failed: {stderr}"
            );
            return None;
        }
        let v = json(&stdout);
        assert_eq!(v["address"], address, "show resolved another definition");
        let lineage = v["lineage"]
            .as_str()
            .unwrap_or_else(|| panic!("no lineage for {address} at {rev}: not indexed?"));
        Some(lineage.to_string())
    }

    /// The events of the lineage of `address` at `rev`, from `lineage --all --json`;
    /// `None` when no definition there has that address.
    fn events_of_address(&self, address: &str, rev: &str) -> Option<Vec<Ev>> {
        let args = ["lineage", address, "--at", rev, "--all", "--json"];
        let (ok, stdout, stderr) = mj_status(&self.repo, &self.store, 8, &args);
        if !ok {
            assert!(
                stderr.contains("no definition matches"),
                "lineage {address} --at {rev} failed: {stderr}"
            );
            return None;
        }
        let v = json(&stdout);
        assert_eq!(v["address"], address, "lineage resolved another definition");
        Some(
            v["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| Ev {
                    commit: e["commit"].as_str().unwrap().to_string(),
                    kind: e["kind"].as_str().unwrap().to_string(),
                    address: e["address"].as_str().unwrap().to_string(),
                    from: e["from"].as_str().map(str::to_string),
                    guess: e["guess"].as_f64(),
                })
                .collect(),
        )
    }

    /// The events of `lineage` as seen from `rev`, read through the library: `lineage`
    /// shows only a definition that exists at the revision asked, so this is the way to
    /// see a lineage that ended there.
    fn events_of_lineage(&self, lineage: &str, rev: &str) -> Vec<Ev> {
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = sorcerer_leyline_store::SqliteStore::open(&self.store, &languages).unwrap();
        let repo = sorcerer_leyline_history::Repo::discover(&self.repo).unwrap();
        let at = repo.resolve(rev).unwrap();
        let bytes = sorcerer_leyline_store::Oid::from_hex(lineage)
            .expect("a lineage id")
            .0;
        let id = sorcerer_leyline_store::LineageId(bytes.try_into().expect("16 bytes"));
        sorcerer_leyline_history::events_at(&repo, &store, id, &at)
            .unwrap()
            .into_iter()
            .map(|e| Ev {
                commit: e.commit.to_hex(),
                kind: e.kind.as_str().to_string(),
                address: address_of(&e.path, &e.name),
                from: e.from.as_ref().map(|(p, n)| address_of(p, n)),
                guess: e.guess,
            })
            .collect()
    }

    /// The address of the definition that holds `lineage` at `rev`, if one does, read
    /// through the library as [`Indexed::events_of_lineage`] is.
    fn holder_of(&self, lineage: &str, rev: &str) -> Option<String> {
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = sorcerer_leyline_store::SqliteStore::open(&self.store, &languages).unwrap();
        let repo = sorcerer_leyline_history::Repo::discover(&self.repo).unwrap();
        let at = repo.resolve(rev).unwrap();
        let options = sorcerer_leyline_history::Options::default();
        sorcerer_leyline_history::lineages_at(&repo, &store, &at, &options)
            .unwrap_or_else(|e| panic!("lineages at {rev}: {e}"))
            .into_iter()
            .find(|t| t.lineage.to_hex() == lineage)
            .map(|t| address_of(&t.def.path, &t.def.def.name))
    }

    /// The commits a fact at `commit` covers: those `commit` brings over its first
    /// parent (`git rev-list commit ^commit^1`). For an ordinary commit that is the
    /// commit alone. At a merge an event says only what no parent already says, so a
    /// definition the merged branch created or deleted has its event on the branch:
    /// "deleted at a merge" (and "created at a merge") is decided here to mean an event
    /// at any commit in the merge's history and not in its first parent's.
    fn brought_by(&self, commit: &str) -> BTreeSet<String> {
        git_out(&self.repo, &["rev-list", commit, &format!("^{commit}^1")])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn judge(&self, f: &Fact) -> Verdict {
        let parent = format!("{}^1", f.commit);
        let brought = self.brought_by(&f.commit);
        let unmarked = |events: &[Ev]| unmarked(events, &brought);
        match f.kind.as_str() {
            "continues" => {
                let from = self
                    .lineage_of(&f.from, &parent)
                    .unwrap_or_else(|| panic!("no such definition: {}", fact_line(f)));
                let to = self
                    .lineage_of(&f.to, &f.commit)
                    .unwrap_or_else(|| panic!("no such definition: {}", fact_line(f)));
                if from == to {
                    return continues_verdict(true, None, &[], None, &f.to, &brought);
                }
                let to_events = self
                    .events_of_address(&f.to, &f.commit)
                    .unwrap_or_else(|| panic!("no such definition: {}", fact_line(f)));
                let from_events = self.events_of_lineage(&from, &f.commit);
                let holder = self.holder_of(&from, &f.commit);
                continues_verdict(
                    false,
                    Some(&to_events),
                    &from_events,
                    holder.as_deref(),
                    &f.to,
                    &brought,
                )
            }
            "created" => {
                let events = self
                    .events_of_address(&f.to, &f.commit)
                    .unwrap_or_else(|| panic!("no such definition: {}", fact_line(f)));
                if created_here(&events, &brought) {
                    Verdict {
                        outcome: Outcome::Correct,
                        detail: String::new(),
                    }
                } else {
                    wrong(
                        unmarked(&events),
                        format!("    events of to:\n{}", lines(&events)),
                    )
                }
            }
            "deleted" => {
                let lineage = self
                    .lineage_of(&f.from, &parent)
                    .unwrap_or_else(|| panic!("no such definition: {}", fact_line(f)));
                let events = self.events_of_lineage(&lineage, &f.commit);
                let holder = self.holder_of(&lineage, &f.commit);
                deleted_verdict(&lineage, &events, &brought, holder.as_deref())
            }
            other => panic!("unknown kind {other}"),
        }
    }
}

/// A wrong answer: `WrongUnmarked` if the engine linked without the guess mark.
fn wrong(unmarked: bool, detail: String) -> Verdict {
    Verdict {
        outcome: if unmarked {
            Outcome::WrongUnmarked
        } else {
            Outcome::WrongGuess
        },
        detail,
    }
}

/// Whether the first of a definition's `events` is its creation by a commit the fact
/// covers.
fn created_here(events: &[Ev], brought: &BTreeSet<String>) -> bool {
    events
        .first()
        .is_some_and(|e| e.kind == "created" && brought.contains(&e.commit))
}

/// The verdict on a `continues` fact. `same`: `from`'s lineage in the commit's first
/// parent is `to`'s in the commit. If not, `to_events` are the events of `to`'s
/// lineage, `from_events` those of `from`'s lineage seen from the commit, `from_holder`
/// the address that lineage is at in the commit if it is on a definition there, and
/// `brought` the commits the fact covers. The engine missed the fact if it made `to`
/// new and left `from`'s lineage on no definition; any other answer is wrong.
fn continues_verdict(
    same: bool,
    to_events: Option<&[Ev]>,
    from_events: &[Ev],
    from_holder: Option<&str>,
    to: &str,
    brought: &BTreeSet<String>,
) -> Verdict {
    if same {
        return Verdict {
            outcome: Outcome::Correct,
            detail: String::new(),
        };
    }
    let to_events = to_events.unwrap_or_else(|| panic!("no events for {to}"));
    let to_created = created_here(to_events, brought);
    let mut detail = format!("    events of to:\n{}", lines(to_events));
    detail.push_str(&format!(
        "\n    events of from's lineage seen from the commit:\n{}",
        lines(from_events)
    ));
    if let Some(address) = from_holder {
        detail.push_str(&format!(
            "\n    from's lineage is at {address} in the commit"
        ));
    }
    if to_created && from_holder.is_none() {
        return Verdict {
            outcome: Outcome::Missed,
            detail,
        };
    }
    // Unless the commit created `to`, the engine continued something else into it: a
    // wrong link, which must carry the guess mark. So must the link that carried
    // `from`'s lineage on to another definition.
    let unmarked_wrong_link = (!to_created && unmarked(to_events, brought))
        || (from_holder.is_some() && unmarked(from_events, brought));
    wrong(unmarked_wrong_link, detail)
}

fn lines(events: &[Ev]) -> String {
    events
        .iter()
        .map(|e| format!("      {e}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether the links among `events` that the fact's commit brings (`brought`) carry no
/// guess, or no link explains why the lineage goes on: either way the engine linked
/// without marking it.
fn unmarked(events: &[Ev], brought: &BTreeSet<String>) -> bool {
    let links: Vec<&Ev> = events
        .iter()
        .filter(|e| brought.contains(&e.commit) && e.from.is_some())
        .collect();
    links.is_empty() || links.iter().any(|e| e.guess.is_none())
}

/// The verdict on a `deleted` fact: `events` are those of the lineage the definition
/// had in the commit's first parent, seen from the commit; `brought` the commits the
/// fact covers; `holder` the address the lineage is at in the commit, if it is on a
/// definition there.
fn deleted_verdict(
    lineage: &str,
    events: &[Ev],
    brought: &BTreeSet<String>,
    holder: Option<&str>,
) -> Verdict {
    let deleted_here = events
        .iter()
        .any(|e| e.kind == "deleted" && brought.contains(&e.commit));
    // And it is really gone. A lineage still on a definition of the commit was linked
    // on, which must carry the guess mark; unless a commit the fact covers deleted it,
    // for then a merge kept what a branch deleted, and no link of the engine's did it.
    if let Some(address) = holder {
        return wrong(
            !deleted_here && unmarked(events, brought),
            format!(
                "    from's lineage {lineage} is at {address} in the commit:\n{}",
                lines(events)
            ),
        );
    }
    if deleted_here {
        Verdict {
            outcome: Outcome::Correct,
            detail: String::new(),
        }
    } else {
        wrong(
            unmarked(events, brought),
            format!(
                "    events of from's lineage {lineage} seen from the commit:\n{}",
                lines(events)
            ),
        )
    }
}

/// An event on a commit named by its first letters, padded to a full hash.
fn ev(commit: &str, kind: &str, address: &str, from: Option<&str>, guess: Option<f64>) -> Ev {
    Ev {
        commit: format!("{commit}{}", "0".repeat(40 - commit.len())),
        kind: kind.to_string(),
        address: address.to_string(),
        from: from.map(str::to_string),
        guess,
    }
}

/// The commits a fact covers, named as `ev` names them.
fn brought(commits: &[&str]) -> BTreeSet<String> {
    commits
        .iter()
        .map(|c| ev(c, "", "", None, None).commit)
        .collect()
}

/// The harness's own judgement of a `deleted` fact, on events written here: no corpus
/// is needed. The commit brings `c1`; `c0` is before it.
#[test]
fn a_deleted_fact_whose_definition_was_linked_on_is_judged() {
    let brought = brought(&["c1"]);
    let at = |commit: &str, kind: &str, from: Option<&str>, guess: Option<f64>| {
        ev(commit, kind, "a.py:f", from, guess)
    };
    let created = || at("c0", "created", None, None);
    let verdict = |events: &[Ev], holder: Option<&str>| {
        deleted_verdict("abc", events, &brought, holder).outcome
    };
    // Deleted at the commit and on no definition of it: the fact holds.
    let gone = [created(), at("c1", "deleted", None, None)];
    assert_eq!(verdict(&gone, None), Outcome::Correct);
    // Linked on to another definition with no guess mark: wrong, and an unmarked link.
    let renamed = [created(), at("c1", "renamed", Some("a.py:f"), None)];
    assert_eq!(verdict(&renamed, Some("a.py:g")), Outcome::WrongUnmarked);
    // Still on a definition and no link at all brought by the commit: the same.
    assert_eq!(
        verdict(&[created()], Some("a.py:f")),
        Outcome::WrongUnmarked
    );
    // Linked on as a guess: wrong, but marked.
    let guessed = [created(), at("c1", "renamed", Some("a.py:f"), Some(0.7))];
    assert_eq!(verdict(&guessed, Some("a.py:g")), Outcome::WrongGuess);
    // Deleted on a branch and kept by the merge: wrong, and no link of the engine's.
    assert_eq!(verdict(&gone, Some("a.py:f")), Outcome::WrongGuess);
    // On no definition and no `deleted` brought by the commit: wrong, and unexplained.
    assert_eq!(verdict(&[created()], None), Outcome::WrongUnmarked);
}

#[test]
fn a_continues_fact_the_engine_split_is_missed() {
    // `to` created by c1, `from`'s lineage deleted by c1 and on no definition.
    let v = continues_verdict(
        false,
        Some(&[ev("c1", "created", "a.py:new", None, None)]),
        &[ev("c1", "deleted", "a.py:old", None, None)],
        None,
        "a.py:new",
        &brought(&["c1"]),
    );
    assert_eq!(v.outcome, Outcome::Missed);
}

#[test]
fn a_continues_fact_linked_elsewhere_by_a_guess_is_a_wrong_guess() {
    let to = [ev(
        "c1",
        "renamed",
        "a.py:new",
        Some("a.py:other"),
        Some(0.6),
    )];
    let v = continues_verdict(
        false,
        Some(&to),
        &[ev("c1", "deleted", "a.py:old", None, None)],
        None,
        "a.py:new",
        &brought(&["c1"]),
    );
    assert_eq!(v.outcome, Outcome::WrongGuess);
}

#[test]
fn the_same_with_no_guess_mark_is_wrong_unmarked() {
    let to = [ev("c1", "renamed", "a.py:new", Some("a.py:other"), None)];
    let v = continues_verdict(
        false,
        Some(&to),
        &[ev("c1", "deleted", "a.py:old", None, None)],
        None,
        "a.py:new",
        &brought(&["c1"]),
    );
    assert_eq!(v.outcome, Outcome::WrongUnmarked);
}

#[test]
fn from_carried_to_another_definition_is_wrong_not_missed() {
    // `to` is created, but `from`'s lineage lives on at a third address, by a guess.
    let from = [ev(
        "c1",
        "renamed",
        "a.py:third",
        Some("a.py:old"),
        Some(0.7),
    )];
    let v = continues_verdict(
        false,
        Some(&[ev("c1", "created", "a.py:new", None, None)]),
        &from,
        Some("a.py:third"),
        "a.py:new",
        &brought(&["c1"]),
    );
    assert_eq!(v.outcome, Outcome::WrongGuess);
}

#[test]
fn from_carried_to_another_definition_with_no_guess_mark_is_wrong_unmarked() {
    let from = [ev("c1", "renamed", "a.py:third", Some("a.py:old"), None)];
    let v = continues_verdict(
        false,
        Some(&[ev("c1", "created", "a.py:new", None, None)]),
        &from,
        Some("a.py:third"),
        "a.py:new",
        &brought(&["c1"]),
    );
    assert_eq!(v.outcome, Outcome::WrongUnmarked);
}

/// One fact as a file holds it.
fn fact_text(set: &str, kind: &str) -> String {
    format!(
        "[[fact]]\nset = \"{set}\"\nkind = \"{kind}\"\ncommit = \"{}\"\nto = \"a.py:f\"\n",
        "a".repeat(40)
    )
}

#[test]
#[should_panic(expected = "held-out file")]
fn a_tune_fact_in_the_held_out_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.toml");
    let heldout = dir.path().join("heldout.toml");
    std::fs::write(&first, fact_text("tune", "created")).unwrap();
    std::fs::write(&heldout, fact_text("tune", "created")).unwrap();
    read_facts_from(Some(&first), Some(&heldout));
}

#[test]
#[should_panic(expected = "first file")]
fn a_held_out_fact_in_the_first_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.toml");
    std::fs::write(&first, fact_text("held-out", "created")).unwrap();
    read_facts_from(Some(&first), None);
}

/// A malformed fact in the held-out file is refused with its number and the rule,
/// and with nothing the file says about the fact.
#[test]
fn a_refusal_names_the_fact_number_and_the_rule_only() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.toml");
    let heldout = dir.path().join("heldout.toml");
    std::fs::write(&first, fact_text("tune", "created")).unwrap();
    let commit = "b".repeat(40);
    let broken = [
        // No `to`; a bad commit; a bad kind; a bad set; a bad `edited`; a bad line.
        format!("[[fact]]\nset = \"held-out\"\nkind = \"created\"\ncommit = \"{commit}\"\nfrom = \"secret.py:g\"\n"),
        "[[fact]]\nset = \"held-out\"\nkind = \"created\"\ncommit = \"secret\"\nto = \"secret.py:g\"\n".to_string(),
        format!("[[fact]]\nset = \"held-out\"\nkind = \"secret\"\ncommit = \"{commit}\"\nto = \"secret.py:g\"\n"),
        format!("[[fact]]\nset = \"secret\"\nkind = \"created\"\ncommit = \"{commit}\"\nto = \"secret.py:g\"\n"),
        format!("[[fact]]\nset = \"held-out\"\nkind = \"created\"\ncommit = \"{commit}\"\nto = \"secret.py:g\"\nedited = \"secret\"\n"),
        "[[fact]]\nset = \"held-out\"\nsecret.py:g\n".to_string(),
        "[[fact]]\nset = \"held-out\"\nto = secret.py:g\n".to_string(),
    ];
    for text in broken {
        std::fs::write(&heldout, &text).unwrap();
        let caught = std::panic::catch_unwind(|| read_facts_from(Some(&first), Some(&heldout)));
        let payload = caught.expect_err("a malformed fact is refused");
        let message = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap();
        assert!(message.contains("fact 1"), "no number: {message}");
        assert!(!message.contains("secret"), "a value leaked: {message}");
        assert!(!message.contains(&commit), "the commit leaked: {message}");
    }
}

#[test]
fn facts_are_read_from_both_files_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.toml");
    let heldout = dir.path().join("heldout.toml");
    std::fs::write(&first, fact_text("tune", "created")).unwrap();
    std::fs::write(&heldout, fact_text("held-out", "created")).unwrap();
    let facts = read_facts_from(Some(&first), Some(&heldout));
    let sets: Vec<&str> = facts.iter().map(|f| f.set.as_str()).collect();
    assert_eq!(sets, ["tune", "held-out"]);
}

#[test]
fn a_corpus_with_a_held_out_file_only_has_its_facts() {
    let dir = tempfile::tempdir().unwrap();
    let heldout = dir.path().join("heldout.toml");
    let two = format!(
        "{}{}",
        fact_text("held-out", "created"),
        fact_text("held-out", "created")
    );
    std::fs::write(&heldout, two).unwrap();
    let facts = read_facts_from(None, Some(&heldout));
    let sets: Vec<&str> = facts.iter().map(|f| f.set.as_str()).collect();
    assert_eq!(sets, ["held-out", "held-out"]);
    assert!(read_facts_from(None, None).is_empty());
}

/// montjoie's committed facts: a held-out file only, read whole, as `FACT_COUNTS`
/// counts them.
#[test]
fn the_montjoie_facts_are_a_held_out_file_only() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-expected");
    assert!(!dir.join("montjoie-lineage-facts.toml").exists());
    let facts = read_facts_from(None, Some(&dir.join("montjoie-lineage-facts-heldout.toml")));
    let (_, in_tune, in_heldout) = FACT_COUNTS.into_iter().find(|c| c.0 == "montjoie").unwrap();
    assert_eq!((in_tune, in_heldout), (0, facts.len()));
}

/// A corpus with tuning facts needs its first file, as before montjoie had none.
#[test]
#[should_panic(expected = "cannot read")]
fn a_missing_first_file_fails_for_a_corpus_with_tuning_facts() {
    let dir = tempfile::tempdir().unwrap();
    let heldout = dir.path().join("x-lineage-facts-heldout.toml");
    std::fs::write(&heldout, fact_text("held-out", "created")).unwrap();
    read_facts_in("x", 30, false, dir.path(), dir.path());
}

/// A corpus with no tuning facts reads without a first file, and with no file at all
/// has no facts, unless `LEYLINE_FACTS_CORPUS` names it.
#[test]
fn a_corpus_with_no_tuning_facts_needs_no_first_file() {
    let dir = tempfile::tempdir().unwrap();
    assert!(read_facts_in("x", 0, false, dir.path(), dir.path()).is_empty());
    let heldout = dir.path().join("x-lineage-facts-heldout.toml");
    std::fs::write(&heldout, fact_text("held-out", "created")).unwrap();
    assert_eq!(read_facts_in("x", 0, true, dir.path(), dir.path()).len(), 1);
}

#[test]
#[should_panic(expected = "x: LEYLINE_FACTS_CORPUS names it, but it has no fact file")]
fn a_named_corpus_with_no_fact_file_fails() {
    let dir = tempfile::tempdir().unwrap();
    read_facts_in("x", 0, true, dir.path(), dir.path());
}

#[test]
#[should_panic(expected = "held-out file")]
fn a_tune_fact_in_a_held_out_file_with_no_first_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let heldout = dir.path().join("heldout.toml");
    std::fs::write(&heldout, fact_text("tune", "created")).unwrap();
    read_facts_from(None, Some(&heldout));
}

fn fact_line(f: &Fact) -> String {
    match f.kind.as_str() {
        "continues" => format!("{} continues {} -> {}", &f.commit[..7], f.from, f.to),
        "created" => format!("{} created {}", &f.commit[..7], f.to),
        _ => format!("{} deleted {}", &f.commit[..7], f.from),
    }
}

/// The facts per corpus: (corpus, tune facts, held-out facts). A count of 0 means no
/// file of that set is expected: montjoie has no tuning file. Per corpus the acceptance
/// bar is at least 90 percent of the held-out facts correct: httpx 36 of 40, Olifant 36
/// of 39, so it is met; montjoie 29 of 33, one short of its 30 (the four are pinned below
/// and the outcome of Rust, step one, gives the cause of each).
const FACT_COUNTS: [(&str, usize, usize); 3] =
    [("httpx", 30, 40), ("olifant", 32, 39), ("montjoie", 0, 33)];

/// The entries of `FACT_COUNTS` the facts tests run on: all, or with
/// `LEYLINE_FACTS_CORPUS=<name>` that corpus's only.
fn fact_corpora() -> Vec<(&'static str, usize, usize)> {
    match std::env::var("LEYLINE_FACTS_CORPUS") {
        Err(_) => FACT_COUNTS.to_vec(),
        Ok(name) => {
            let chosen: Vec<_> = FACT_COUNTS.into_iter().filter(|c| c.0 == name).collect();
            assert!(
                !chosen.is_empty(),
                "LEYLINE_FACTS_CORPUS is the name of a corpus of FACT_COUNTS, not `{name}`"
            );
            chosen
        }
    }
}

/// The facts the engine does not answer correctly today, per corpus and set, as
/// `fact_line` names them. Pinned so that a fact that starts passing, or one that
/// starts failing, fails the test and is named: the list changes only on purpose.
const PINNED_FAILURES: &[(&str, &str, &str)] = &[
    (
        "httpx",
        "tune",
        "910aa90 continues httpx/exceptions.py:RedirectBodyUnavailable -> \
         httpx/exceptions.py:RequestBodyUnavailable",
    ),
    (
        "olifant",
        "tune",
        "64ddfb2 continues src/Olifant/Language/Captures.hs:nameIs -> \
         src/Olifant/Language/Captures.hs:nameMatcher",
    ),
    (
        "httpx",
        "held-out",
        "83a8518 continues httpx/_utils.py:normalize_header_key -> \
         httpx/_models.py:_normalize_header_key",
    ),
    (
        "httpx",
        "held-out",
        "92fbe5f continues httpx/exceptions.py:StreamException -> \
         httpx/exceptions.py:StreamError",
    ),
    (
        "httpx",
        "held-out",
        "966550b continues tests/models/test_requests.py:test_cannot_access_content_without_read -> \
         tests/models/test_requests.py:test_cannot_access_streaming_content_without_read",
    ),
    (
        "httpx",
        "held-out",
        "9ab607d continues tests/test_http2.py:test_http2 -> \
         tests/test_http2.py:test_http2_get_request",
    ),
    (
        "olifant",
        "held-out",
        "87d03e6 continues src/Olifant/Language/Check.hs:checkLocks -> \
         src/Olifant/Language/Check.hs:checkSlots",
    ),
    (
        "olifant",
        "held-out",
        "b7a69dc continues src/Olifant/Server/Tests.hs:testAtIn -> \
         src/Olifant/Language/TestUnits.hs:testAtIn",
    ),
    (
        "olifant",
        "held-out",
        "b7a69dc continues src/Olifant/Server/Tests.hs:testLineIn -> \
         src/Olifant/Language/TestUnits.hs:testLineIn",
    ),
    (
        "montjoie",
        "held-out",
        "c92cd4a continues crates/montjoie-lang/src/extract.rs:NodeInfo -> \
         crates/montjoie-lang/src/extract.rs:Record",
    ),
    (
        "montjoie",
        "held-out",
        "d0747c1 continues crates/montjoie-store/src/lib.rs:Store.defs_with_tree -> \
         crates/montjoie-store/src/lib.rs:Store.defs_like",
    ),
    (
        "montjoie",
        "held-out",
        "d0747c1 continues \
         crates/montjoie-store/src/sqlite.rs:impl Store for SqliteStore.defs_with_tree -> \
         crates/montjoie-store/src/sqlite.rs:impl Store for SqliteStore.defs_like",
    ),
    (
        "montjoie",
        "held-out",
        "2680a97 continues crates/montjoie-history/tests/lineage.rs:one_address_per_lineage -> \
         crates/montjoie-history/tests/common/mod.rs:one_address",
    ),
];

/// `correct C, missed M, wrong guess G, wrong unmarked U of N` for some outcomes.
fn tally(outcomes: &[Outcome]) -> String {
    let count = |o: Outcome| outcomes.iter().filter(|&&x| x == o).count();
    format!(
        "correct {}, missed {}, wrong guess {}, wrong unmarked {} of {}",
        count(Outcome::Correct),
        count(Outcome::Missed),
        count(Outcome::WrongGuess),
        count(Outcome::WrongUnmarked),
        outcomes.len()
    )
}

/// The labelled lineage facts, against the engine.
///
/// A fact is answered correctly, missed (a `continues` fact the engine made new), or
/// wrong, by a link that carries the guess mark or by one that does not. The design
/// forbids the last: this test asserts there are none, in every set of every corpus.
/// For a `continues` fact answered wrongly, `to` continuing something other than
/// `from` with no guess among the events the commit brings is such a link, and so is
/// `from`'s lineage carried on to another definition by a link without one; a
/// `created` or `deleted` fact's definition linked on without a guess is one too. For
/// a `deleted` fact that is its lineage still on a definition of the commit, or on
/// none with no `deleted` among the events the commit brings (`deleted_verdict`, which
/// has a test of its own); a lineage that a commit the fact covers deleted and the
/// merge kept is a wrong answer and no link. A `deleted` fact holds only when the
/// lineage is on no definition of the commit.
///
/// It also asserts that the facts not answered correctly are exactly
/// `PINNED_FAILURES`, and that each file holds the facts `FACT_COUNTS` says. It prints
/// one line per corpus and set, and for the held-out set one per kind of fact. Changing
/// what is pinned is the owner's decision.
///
/// All sets by default; `LEYLINE_FACTS=tune` (or `held-out`) checks one only. All
/// corpora by default; `LEYLINE_FACTS_CORPUS=montjoie` (or another) checks one only.
/// `LEYLINE_FACTS_REPORT=1` prints every line and asserts nothing about pins or
/// counts: it is for judging another engine against the same facts.
#[test]
#[ignore]
fn labelled_facts_hold() {
    let sets: &[&str] = match std::env::var("LEYLINE_FACTS").as_deref() {
        Ok("tune") => &["tune"],
        Ok("held-out") => &["held-out"],
        Err(_) => &["held-out", "tune"],
        Ok(other) => panic!("LEYLINE_FACTS is `tune` or `held-out`, not `{other}`"),
    };
    let report = std::env::var_os("LEYLINE_FACTS_REPORT").is_some_and(|v| v == "1");
    let mut failures = Vec::new();
    let mut summary = Vec::new();
    for (name, in_tune, in_heldout) in fact_corpora() {
        judge_the_facts_of_a_corpus(
            (name, in_tune, in_heldout),
            sets,
            report,
            &mut failures,
            &mut summary,
        );
    }
    eprintln!("{}", summary.join("\n"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// The chosen sets of one corpus: the facts of each set counted, judged and compared with the
// pins. `counts` is its name and the number of facts of its tune and held-out sets.
fn judge_the_facts_of_a_corpus(
    counts: (&str, usize, usize),
    sets: &[&str],
    report: bool,
    failures: &mut Vec<String>,
    summary: &mut Vec<String>,
) {
    let (name, in_tune, in_heldout) = counts;
    let all = read_facts(name);
    let chosen: Vec<&Fact> = all
        .iter()
        .filter(|f| sets.contains(&f.set.as_str()))
        .collect();
    if chosen.is_empty() {
        return;
    }
    let commits: BTreeSet<&str> = chosen.iter().map(|f| f.commit.as_str()).collect();
    let revs: Vec<&str> = commits.into_iter().collect();
    let indexed = Indexed::new(name, &revs);
    for &set in sets {
        let facts: Vec<&Fact> = chosen.iter().copied().filter(|f| f.set == set).collect();
        if facts.is_empty() && !report {
            assert_eq!(
                if set == "tune" { in_tune } else { in_heldout },
                0,
                "{name}: facts in the {set} set"
            );
        }
        if facts.is_empty() {
            continue;
        }
        if !report {
            assert_eq!(
                facts.len(),
                if set == "tune" { in_tune } else { in_heldout },
                "{name}: facts in the {set} set"
            );
        }
        judge_one_set_of_facts(&indexed, (name, set), &facts, report, failures, summary);
    }
}

// One set of facts of one corpus, judged against the engine; the lines it prints, the
// failures it finds and the summary lines it adds.
fn judge_one_set_of_facts(
    indexed: &Indexed,
    (name, set): (&str, &str),
    facts: &[&Fact],
    report: bool,
    failures: &mut Vec<String>,
    summary: &mut Vec<String>,
) {
    let mut judged: Vec<(&Fact, Outcome)> = Vec::new();
    let mut not_correct: BTreeSet<String> = BTreeSet::new();
    for f in facts {
        let v = indexed.judge(f);
        let mark = match v.outcome {
            Outcome::Correct => "ok",
            Outcome::Missed => "MISSED",
            Outcome::WrongGuess => "WRONG",
            Outcome::WrongUnmarked => "WRONG, UNMARKED LINK",
        };
        eprintln!("{name} {set}: [{mark}] {}", fact_line(f));
        if v.outcome != Outcome::Correct {
            eprintln!("{}", v.detail);
            not_correct.insert(fact_line(f));
        }
        judged.push((f, v.outcome));
    }
    let all_outcomes: Vec<Outcome> = judged.iter().map(|(_, o)| *o).collect();
    let line = format!("{name} {set}: {}", tally(&all_outcomes));
    eprintln!("{line}");
    summary.push(line);
    if set == "held-out" {
        tally_held_out_by_kind(name, set, &judged, summary);
    }
    let unmarked = all_outcomes
        .iter()
        .filter(|&&o| o == Outcome::WrongUnmarked)
        .count();
    if unmarked > 0 {
        failures.push(format!(
            "{name} {set}: {unmarked} links the facts say are wrong, made without \
             the guess mark"
        ));
    }
    if report {
        return;
    }
    compare_with_the_pins(name, set, &not_correct, failures);
}

// The held-out outcomes by kind of fact, one printed line each.
fn tally_held_out_by_kind(
    name: &str,
    set: &str,
    judged: &[(&Fact, Outcome)],
    summary: &mut Vec<String>,
) {
    for (label, kind, edited) in [
        ("continues edited", "continues", "yes"),
        ("continues not edited", "continues", "no"),
        ("created", "created", ""),
        ("deleted", "deleted", ""),
    ] {
        let outcomes: Vec<Outcome> = judged
            .iter()
            .filter(|(f, _)| f.kind == kind && f.edited == edited)
            .map(|(_, o)| *o)
            .collect();
        let line = format!("{name} {set} {label}: {}", tally(&outcomes));
        eprintln!("{line}");
        summary.push(line);
    }
}

// The facts not answered correctly are exactly the ones `PINNED_FAILURES` lists.
fn compare_with_the_pins(
    name: &str,
    set: &str,
    not_correct: &BTreeSet<String>,
    failures: &mut Vec<String>,
) {
    let pinned: BTreeSet<String> = PINNED_FAILURES
        .iter()
        .filter(|(c, s, _)| *c == name && *s == set)
        .map(|(_, _, f)| f.to_string())
        .collect();
    for f in not_correct.difference(&pinned) {
        failures.push(format!("{name} {set}: newly not correct, not pinned: {f}"));
    }
    for f in pinned.difference(not_correct) {
        failures.push(format!(
            "{name} {set}: pinned as not correct, now correct: {f}"
        ));
    }
}

/// The held-out facts of each corpus, checked for form without looking at any answer:
/// each commit has one parent and a hash that starts with `8` to `f`, `to` is a
/// definition at the commit and `from` one at its parent, no tuning fact is about the
/// same commit and the same `from` or `to`, only `continues` facts say whether the body
/// was `edited`, and no commit carries more than two facts. It prints counts, and each
/// broken rule as `fact N: <rule>` with no address; it fails if any rule is broken, and
/// only prints a shortfall against the quota.
///
/// The hash half and the two facts a commit may carry are rules of a corpus whose
/// history is split into a tuning half and a held-out half. A corpus with no tuning
/// facts (montjoie: design 2026-12-08, "After the builder check", call 3) has no halves
/// to keep apart: for it a fact outside them is printed as a note, not a broken rule.
#[test]
#[ignore]
fn fresh_facts_are_well_formed() {
    assert_the_committed_copies_are_the_frozen_ones();
    // Every corpus with facts (or the one `LEYLINE_FACTS_CORPUS` names), montjoie's
    // included; not `CORPORA`, which the tests of the other two corpora loop over.
    for (name, in_tune, _) in fact_corpora() {
        check_the_form_of_the_fresh_facts(name, in_tune);
    }
}

// The committed copies must be the frozen ones (skipped when another directory is used).
fn assert_the_committed_copies_are_the_frozen_ones() {
    if std::env::var_os("LEYLINE_HELDOUT_DIR").is_none() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-expected");
        let sums = std::fs::read_to_string(dir.join("heldout.sha256"))
            .unwrap_or_else(|e| panic!("heldout.sha256 cannot be read: {e}"));
        let failures = files_not_as_summed(&dir, &sums);
        assert!(
            failures.is_empty(),
            "held-out fact files differ from heldout.sha256: {}",
            failures.join("\n")
        );
    }
}

/// What a check of `sums` (lines of a SHA-256, two blanks and the bare name of a file in
/// `dir`) refuses, one line each: `<name>: FAILED` for a file whose hash differs,
/// `<name>: FAILED open or read` for one that is missing or cannot be hashed. A line in
/// no such form, and sums with no line at all, are refused too: they must not pass as
/// nothing to check.
fn files_not_as_summed(dir: &Path, sums: &str) -> Vec<String> {
    let mut failures = Vec::new();
    let mut listed = 0;
    for (n, line) in sums.lines().enumerate() {
        let Some((hash, name)) = line.split_once("  ").filter(|(hash, name)| {
            hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) && !name.is_empty()
        }) else {
            failures.push(format!(
                "line {}: not a line of a hash and a file name",
                n + 1
            ));
            continue;
        };
        listed += 1;
        match testing::sha256_of(&dir.join(name)) {
            Ok(actual) if actual == hash.to_ascii_lowercase() => {}
            Ok(_) => failures.push(format!("{name}: FAILED")),
            Err(_) => failures.push(format!("{name}: FAILED open or read")),
        }
    }
    if listed == 0 {
        failures.push("no hash is listed".to_string());
    }
    failures
}

#[test]
fn a_file_not_as_summed_is_named() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.toml"), b"hello\n").unwrap();
    std::fs::write(dir.path().join("b.toml"), b"").unwrap();
    let hello = "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03";
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let good = format!("{hello}  a.toml\n{empty}  b.toml\n");
    assert_eq!(files_not_as_summed(dir.path(), &good), Vec::<String>::new());
    // A file that differs, and one that is missing.
    let bad = format!("{empty}  a.toml\n{empty}  b.toml\n{empty}  c.toml\n");
    assert_eq!(
        files_not_as_summed(dir.path(), &bad),
        ["a.toml: FAILED", "c.toml: FAILED open or read"]
    );
    // Nothing to check, or a line in no known form, is refused.
    assert_eq!(files_not_as_summed(dir.path(), ""), ["no hash is listed"]);
    assert_eq!(
        files_not_as_summed(dir.path(), &format!("{hello}  a.toml\nnot a sum\n")),
        ["line 2: not a line of a hash and a file name"]
    );
}

// The definitions at a revision, or `None`.
// Neither this nor `parent_count` may panic or print: a failure carries the commit.
fn addresses_at(repo: &Path, store: &Path, rev: &str) -> Option<BTreeSet<String>> {
    let args = ["defs", "--json", "--at", rev];
    let (ok, stdout, _) = mj_status(repo, store, 8, &args);
    let v: Value = ok.then(|| serde_json::from_slice(&stdout).ok()).flatten()?;
    v["definitions"]
        .as_array()?
        .iter()
        .map(|d| d["address"].as_str().map(str::to_string))
        .collect()
}

// How many parents a commit has, or `None` if the clone cannot say.
fn parent_count(repo: &Path, commit: &str) -> Option<usize> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-list", "--parents", "-n", "1", commit])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status
        .success()
        .then(|| text.split_whitespace().count() - 1)
}

// The held-out facts of one corpus checked for form: each rule broken is printed, and the
// run fails if any is.
fn check_the_form_of_the_fresh_facts(name: &str, in_tune: usize) {
    let all = read_facts(name);
    let tune: Vec<&Fact> = all.iter().filter(|f| f.set == "tune").collect();
    let fresh: Vec<&Fact> = all.iter().filter(|f| f.set == "held-out").collect();
    let repo = corpus(name);
    let mut broken: Vec<String> = Vec::new();
    let mut noted: Vec<String> = Vec::new();
    let halved = in_tune > 0;
    let mut per_commit: BTreeMap<&str, usize> = BTreeMap::new();
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join("s.db");
    for (i, f) in fresh.iter().enumerate() {
        let mut fail = |rule: &str| broken.push(format!("fact {}: {rule}", i + 1));
        *per_commit.entry(f.commit.as_str()).or_default() += 1;
        match parent_count(&repo, &f.commit) {
            None => fail("the commit cannot be read from the clone"),
            Some(1) => {}
            Some(_) => fail("the commit does not have exactly one parent"),
        }
        if !f
            .commit
            .starts_with(['8', '9', 'a', 'b', 'c', 'd', 'e', 'f'])
        {
            let rule = "the commit hash does not start with 8 to f";
            if halved {
                fail(rule);
            } else {
                noted.push(format!("fact {}: {rule}", i + 1));
            }
        }
        if !f.to.is_empty()
            && !addresses_at(&repo, &store, &f.commit).is_some_and(|a| a.contains(&f.to))
        {
            fail("`to` is not a definition at the commit");
        }
        let parent = format!("{}^1", f.commit);
        if !f.from.is_empty()
            && !addresses_at(&repo, &store, &parent).is_some_and(|a| a.contains(&f.from))
        {
            fail("`from` is not a definition at the commit's parent");
        }
        if tune.iter().any(|t| {
            t.commit == f.commit
                && ((!f.from.is_empty() && t.from == f.from) || (!f.to.is_empty() && t.to == f.to))
        }) {
            fail("a tuning fact has the same commit and the same `from` or `to`");
        }
        let edited_ok = if f.kind == "continues" {
            ["yes", "no"].contains(&f.edited.as_str())
        } else {
            f.edited.is_empty()
        };
        if !edited_ok {
            fail("`edited` is wrong for the kind of fact");
        }
    }
    for (i, f) in fresh.iter().enumerate() {
        if per_commit[f.commit.as_str()] > 2 {
            let line = format!("fact {}: the commit carries more than two facts", i + 1);
            if halved {
                broken.push(line);
            } else {
                noted.push(line);
            }
        }
    }
    print_the_fresh_fact_counts(name, &fresh, &noted, &broken);
    assert!(broken.is_empty(), "{name}: {} rules broken", broken.len());
}

// The counts of the held-out facts by kind, a note on a shortfall against the quota, then
// the notes and the broken rules.
fn print_the_fresh_fact_counts(name: &str, fresh: &[&Fact], noted: &[String], broken: &[String]) {
    const QUOTA: &str = "24 continues (12 edited, 12 not), 8 created, 8 deleted";
    let count = |kind: &str, edited: Option<&str>| {
        fresh
            .iter()
            .filter(|f| f.kind == kind && edited.is_none_or(|e| f.edited == e))
            .count()
    };
    let (edited, plain) = (
        count("continues", Some("yes")),
        count("continues", Some("no")),
    );
    let (created, deleted) = (count("created", None), count("deleted", None));
    eprintln!(
        "{name}: {} held-out facts: {} continues ({edited} edited, {plain} not), \
         {created} created, {deleted} deleted",
        fresh.len(),
        count("continues", None)
    );
    if (count("continues", None), edited, plain, created, deleted) != (24, 12, 12, 8, 8) {
        eprintln!("{name}: short of the quota of {QUOTA}");
    }
    for line in noted {
        eprintln!("{name}: note, no tuning half: {line}");
    }
    for line in broken {
        eprintln!("{name}: {line}");
    }
}

#[test]
#[ignore]
fn the_named_olifant_facts_hold() {
    const DRAFT_TO_CONJURE: &str = "9d5aa54438f44903016862e76b8820adf1b87448";
    const JEV_TO_DECIDE: &str = "c14e1822c1c94cbd6afe422b0ddf4105a0b1afa2";
    const DECIDE_TO_ORDER: &str = "57d583a04151d65285d09109d0e0e9f715448c03";
    const MAGIC_CIRCLE: &str = "7f845c3676aa97e148541eb9985c886c62b59c95";
    let continues = |commit: &str, from: &str, to: &str| Fact {
        set: "named".to_string(),
        kind: "continues".to_string(),
        commit: commit.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        edited: String::new(),
    };
    let mut named = vec![
        continues(
            DRAFT_TO_CONJURE,
            "src/Olifant/Server/Draft.hs",
            "src/Olifant/Server/Conjure.hs",
        ),
        continues(
            JEV_TO_DECIDE,
            "src/Olifant/Server/BlockJev.hs",
            "src/Olifant/Server/BlockDecide.hs",
        ),
        continues(
            DECIDE_TO_ORDER,
            "src/Olifant/Server/BlockDecide.hs",
            "src/Olifant/Server/Order.hs",
        ),
    ];
    // The magic circle's definitions: every labelled deletion in its commit.
    let deletions: Vec<Fact> = read_facts("olifant")
        .into_iter()
        .filter(|f| f.commit == MAGIC_CIRCLE && f.kind == "deleted")
        .collect();
    assert_eq!(deletions.len(), 3, "labelled deletions at {MAGIC_CIRCLE}");
    named.extend(deletions);
    let indexed = Indexed::new(
        "olifant",
        &[
            DRAFT_TO_CONJURE,
            JEV_TO_DECIDE,
            DECIDE_TO_ORDER,
            MAGIC_CIRCLE,
        ],
    );
    let mut wrong = Vec::new();
    for f in &named {
        let v = indexed.judge(f);
        eprintln!(
            "olifant named: [{}] {}",
            if v.outcome == Outcome::Correct {
                "ok"
            } else {
                "WRONG"
            },
            fact_line(f)
        );
        if v.outcome != Outcome::Correct {
            eprintln!("{}", v.detail);
            wrong.push(fact_line(f));
        }
    }
    // BlockJev -> BlockDecide -> Order is one lineage end to end.
    let first = indexed.lineage_of(
        "src/Olifant/Server/BlockJev.hs",
        &format!("{JEV_TO_DECIDE}^1"),
    );
    let last = indexed.lineage_of("src/Olifant/Server/Order.hs", DECIDE_TO_ORDER);
    if first.is_none() || first != last {
        wrong.push(format!(
            "Server/BlockJev.hs before {} and Server/Order.hs at {} are lineages {first:?} and {last:?}",
            &JEV_TO_DECIDE[..7],
            &DECIDE_TO_ORDER[..7]
        ));
    }
    assert!(wrong.is_empty(), "named facts wrong:\n{}", wrong.join("\n"));
}

/// The median of some durations.
fn median(mut d: Vec<std::time::Duration>) -> std::time::Duration {
    d.sort();
    d[d.len() / 2]
}

#[test]
#[ignore]
fn report_history_timings() {
    // A measurement harness: it only reports, and never fails on a time. Run it alone
    // (`--exact report_history_timings`) for figures not shared with other tests.
    for (name, commit) in CORPORA {
        let repo = corpus(name);
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("s.db");
        let index = ["index", "--json", commit];
        let t = Instant::now();
        let cold = json(&mj(&repo, &store, 8, &index));
        let cold_t = t.elapsed();
        let t = Instant::now();
        let warm = json(&mj(&repo, &store, 8, &index));
        let warm_t = t.elapsed();
        assert_eq!(
            warm["processed"], 0,
            "{name}: the warm index processed commits"
        );
        let addresses = sample_addresses(&repo, &store, commit);
        let times: Vec<_> = addresses
            .iter()
            .map(|a| {
                let t = Instant::now();
                mj(&repo, &store, 8, &["lineage", a, "--at", commit, "--json"]);
                t.elapsed()
            })
            .collect();
        let max = *times.iter().max().unwrap();
        eprintln!(
            "{name}: {} commits, {} events; cold index {cold_t:.2?}, warm index {warm_t:.2?}; \
             lineage over {} definitions: median {:.2?}, max {max:.2?}",
            cold["commits"],
            cold["events"],
            times.len(),
            median(times)
        );
    }
}

// ---- Listing the links one engine makes and another does not ----

/// A link: an event that continues a definition from another address.
#[derive(Clone, Debug, PartialEq)]
struct LinkRow {
    commit: String,
    from: String,
    to: String,
    /// The score of the guess that made the link (pass 3's score for the pair, whichever
    /// pass linked it); `None` when it was certain.
    guess: Option<f64>,
}

/// The address of the definition that holds `address`, when it is a member (the part
/// before the last `.` of the name).
fn container_of(address: &str) -> Option<&str> {
    let colon = address.find(':')?;
    let dot = address[colon..].rfind('.')? + colon;
    Some(&address[..dot])
}

/// The rows with those carried by a container's link left out: a member keeps its own
/// name when its container is linked, and one line says it. A member that was itself
/// renamed inside a linked container (`Old.fetch -> New.load`) is a separate decision
/// of the matcher with its own score, so it stays listed.
fn without_carried(rows: Vec<LinkRow>) -> Vec<LinkRow> {
    let keys: BTreeSet<(String, String, String)> = rows
        .iter()
        .map(|r| (r.commit.clone(), r.from.clone(), r.to.clone()))
        .collect();
    let carried = |r: &LinkRow| {
        let (mut from, mut to) = (r.from.as_str(), r.to.as_str());
        while let (Some(f), Some(t)) = (container_of(from), container_of(to)) {
            if from[f.len()..] != to[t.len()..] {
                return false;
            }
            if keys.contains(&(r.commit.clone(), f.to_string(), t.to_string())) {
                return true;
            }
            (from, to) = (f, t);
        }
        false
    };
    rows.iter().filter(|r| !carried(r)).cloned().collect()
}

/// The links in `current` that `base` lacks, the links in `base` that `current` lacks,
/// by commit, from and to, and the links both have whose guess differs (a different
/// score, or a guess where the other had none): each as the base row and the current
/// row. A link's guess is the lowest score among its rows, `None` when none has one.
/// Each list is sorted by commit, then `to`, then `from`.
fn new_and_lost(base: &[LinkRow], current: &[LinkRow]) -> LinkDifferences {
    type Key = (String, String, String);
    let key = |r: &LinkRow| (r.commit.clone(), r.from.clone(), r.to.clone());
    let by_key = |rows: &[LinkRow]| {
        let mut map: BTreeMap<Key, LinkRow> = BTreeMap::new();
        for r in rows {
            match map.get_mut(&key(r)) {
                None => {
                    map.insert(key(r), r.clone());
                }
                Some(have) => {
                    have.guess = match (have.guess, r.guess) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                }
            }
        }
        map
    };
    let (base, current) = (by_key(base), by_key(current));
    let sorted = |mut rows: Vec<LinkRow>| {
        rows.sort_by(|x, y| (&x.commit, &x.to, &x.from).cmp(&(&y.commit, &y.to, &y.from)));
        rows
    };
    let only = |a: &BTreeMap<Key, LinkRow>, b: &BTreeMap<Key, LinkRow>| {
        sorted(
            a.iter()
                .filter(|(k, _)| !b.contains_key(*k))
                .map(|(_, r)| r.clone())
                .collect(),
        )
    };
    let mut rescored: Vec<(LinkRow, LinkRow)> = base
        .iter()
        .filter_map(|(k, b)| {
            let c = current.get(k)?;
            (b.guess != c.guess).then(|| (b.clone(), c.clone()))
        })
        .collect();
    rescored
        .sort_by(|x, y| (&x.0.commit, &x.0.to, &x.0.from).cmp(&(&y.0.commit, &y.0.to, &y.0.from)));
    LinkDifferences {
        new: only(&current, &base),
        lost: only(&base, &current),
        rescored,
    }
}

/// What differs between two engines' links (see `new_and_lost`).
struct LinkDifferences {
    new: Vec<LinkRow>,
    lost: Vec<LinkRow>,
    /// The base row and the current row of a link both have with a different guess.
    rescored: Vec<(LinkRow, LinkRow)>,
}

/// How many distinct links (commit, from, to) carry a guess.
fn guessed_links(rows: &[LinkRow]) -> usize {
    rows.iter()
        .filter(|r| r.guess.is_some())
        .map(|r| (&r.commit, &r.from, &r.to))
        .collect::<BTreeSet<_>>()
        .len()
}

/// One line per rescored link: commit, from, to, the base guess and the current guess
/// (`-` when absent).
fn rescored_lines(rows: &[(LinkRow, LinkRow)]) -> String {
    let guess = |g: Option<f64>| g.map_or("-".to_string(), |g| format!("{g:.4}"));
    let mut text = String::new();
    for (b, c) in rows {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            b.commit,
            b.from,
            b.to,
            guess(b.guess),
            guess(c.guess)
        ));
    }
    text
}

/// Whether a commit is in the tuning half: its hash starts with `0` to `7`.
fn in_tuning_half(commit: &str) -> bool {
    matches!(commit.as_bytes().first(), Some(b'0'..=b'7'))
}

/// Indexes the history of `commit` into `store` with `bin`, which keeps the whole
/// environment of this process.
fn index_with(bin: &Path, repo: &Path, store: &Path, commit: &str) {
    let out = Command::new(bin)
        .env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(["index", commit])
        .env("RAYON_NUM_THREADS", "8")
        .output()
        .expect("run leyline");
    assert!(
        out.status.success(),
        "{} index failed: {}",
        bin.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The links and the guessed events in a store, over the whole history, read with the
/// `sqlite3` tool (the test crate has no SQLite library of its own). Only a `SELECT`
/// runs; opening a store that uses a write-ahead log needs it opened for writing.
fn links_in_store(store: &Path) -> (Vec<LinkRow>, usize) {
    let out = Command::new("sqlite3")
        .arg("-json")
        .arg(store)
        .arg(
            "SELECT lower(hex(commit_id)) AS commit_id, path, name, from_path, from_name, guess \
             FROM events WHERE from_path IS NOT NULL",
        )
        .output()
        .expect("run sqlite3 (needed to read the stores)");
    assert!(
        out.status.success(),
        "sqlite3 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let events: Vec<Value> = if out.stdout.iter().all(u8::is_ascii_whitespace) {
        Vec::new()
    } else {
        serde_json::from_slice(&out.stdout).expect("sqlite3 JSON")
    };
    let text = |e: &Value, k: &str| e[k].as_str().unwrap().to_string();
    let mut rows = Vec::new();
    for e in &events {
        let to = address_of(&text(e, "path"), &text(e, "name"));
        let from = address_of(&text(e, "from_path"), &text(e, "from_name"));
        if from == to {
            continue;
        }
        rows.push(LinkRow {
            commit: text(e, "commit_id"),
            from,
            to,
            guess: e["guess"].as_i64().map(|b| f64::from_bits(b as u64)),
        });
    }
    let guessed = rows.iter().filter(|r| r.guess.is_some()).count();
    (rows, guessed)
}

fn link_lines(rows: &[LinkRow], with_guess: bool) -> String {
    let mut text = String::new();
    for r in rows {
        text.push_str(&format!("{}\t{}\t{}", r.commit, r.from, r.to));
        if with_guess {
            match r.guess {
                Some(g) => text.push_str(&format!("\t{g:.4}")),
                None => text.push_str("\tcertain"),
            }
        }
        text.push('\n');
    }
    text
}

fn remove_store(store: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut name = store.as_os_str().to_owned();
        name.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(name));
    }
}

fn row(commit: &str, from: &str, to: &str, guess: Option<f64>) -> LinkRow {
    LinkRow {
        commit: commit.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        guess,
    }
}

#[test]
fn a_member_carried_by_its_container_is_not_listed() {
    let rows = vec![
        row("c1", "a.py:Old", "a.py:New", Some(0.3)),
        row("c1", "a.py:Old.run", "a.py:New.run", Some(0.3)),
        row("c2", "a.py:Old.run", "a.py:New.run", Some(0.3)),
    ];
    assert_eq!(
        without_carried(rows),
        vec![
            row("c1", "a.py:Old", "a.py:New", Some(0.3)),
            row("c2", "a.py:Old.run", "a.py:New.run", Some(0.3)),
        ]
    );
}

#[test]
fn a_member_renamed_inside_a_linked_container_is_listed() {
    let rows = vec![
        row("c1", "a.py:Old", "a.py:New", Some(0.3)),
        row("c1", "a.py:Old.run", "a.py:New.run", Some(0.3)),
        row("c1", "a.py:Old.fetch", "a.py:New.load", Some(0.4)),
    ];
    assert_eq!(
        without_carried(rows),
        vec![
            row("c1", "a.py:Old", "a.py:New", Some(0.3)),
            row("c1", "a.py:Old.fetch", "a.py:New.load", Some(0.4)),
        ]
    );
}

#[test]
fn a_member_of_a_member_is_carried_by_any_container_listed() {
    let rows = vec![
        row("c1", "a.py:A", "b.py:A", None),
        row("c1", "a.py:A.B.f", "b.py:A.B.f", None),
    ];
    assert_eq!(
        without_carried(rows),
        vec![row("c1", "a.py:A", "b.py:A", None)]
    );
}

#[test]
fn new_and_lost_are_the_two_differences() {
    let base = vec![
        row("c1", "a.py:x", "a.py:y", Some(0.5)),
        row("c2", "a.py:p", "a.py:q", Some(0.4)),
        row("c3", "a.py:m", "a.py:n", None),
    ];
    let current = vec![
        row("c1", "a.py:x", "a.py:y", Some(0.5)),
        row("c3", "a.py:m", "a.py:n", None),
        row("c4", "a.py:s", "a.py:z", Some(0.2)),
        row("c4", "a.py:r", "a.py:a", Some(0.2)),
    ];
    let d = new_and_lost(&base, &current);
    assert_eq!(
        d.new,
        vec![
            row("c4", "a.py:r", "a.py:a", Some(0.2)),
            row("c4", "a.py:s", "a.py:z", Some(0.2)),
        ]
    );
    assert_eq!(d.lost, vec![row("c2", "a.py:p", "a.py:q", Some(0.4))]);
    assert!(d.rescored.is_empty());
}

#[test]
fn a_changed_score_is_rescored_not_hidden() {
    let base = vec![row("c1", "a.py:x", "a.py:y", Some(0.5))];
    let current = vec![row("c1", "a.py:x", "a.py:y", Some(0.9))];
    let d = new_and_lost(&base, &current);
    assert!(d.new.is_empty() && d.lost.is_empty());
    assert_eq!(d.rescored, vec![(base[0].clone(), current[0].clone())]);
    assert_eq!(
        rescored_lines(&d.rescored),
        "c1\ta.py:x\ta.py:y\t0.5000\t0.9000\n"
    );
}

#[test]
fn a_guess_gained_is_rescored() {
    let base = vec![row("c1", "a.py:x", "a.py:y", None)];
    let current = vec![row("c1", "a.py:x", "a.py:y", Some(0.3))];
    let d = new_and_lost(&base, &current);
    assert!(d.new.is_empty() && d.lost.is_empty());
    assert_eq!(d.rescored, vec![(base[0].clone(), current[0].clone())]);
    assert_eq!(
        rescored_lines(&d.rescored),
        "c1\ta.py:x\ta.py:y\t-\t0.3000\n"
    );
}

#[test]
fn a_guess_lost_is_rescored() {
    let base = vec![row("c1", "a.py:x", "a.py:y", Some(0.3))];
    let current = vec![row("c1", "a.py:x", "a.py:y", None)];
    let d = new_and_lost(&base, &current);
    assert!(d.new.is_empty() && d.lost.is_empty());
    assert_eq!(d.rescored, vec![(base[0].clone(), current[0].clone())]);
    assert_eq!(
        rescored_lines(&d.rescored),
        "c1\ta.py:x\ta.py:y\t0.3000\t-\n"
    );
}

#[test]
fn guessed_links_count_a_link_once_however_many_events() {
    let rows = vec![
        row("c1", "a.py:x", "a.py:y", Some(0.3)),
        row("c1", "a.py:x", "a.py:y", Some(0.3)),
        row("c1", "a.py:p", "a.py:q", None),
        row("c2", "a.py:x", "a.py:y", Some(0.3)),
    ];
    assert_eq!(guessed_links(&rows), 2);
}

#[test]
fn the_halves_split_on_the_first_hex_digit() {
    assert!(in_tuning_half("0abc") && in_tuning_half("7fff"));
    assert!(!in_tuning_half("8000") && !in_tuning_half("fabc"));
}

#[test]
fn an_output_directory_under_target_is_accepted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tuning/new-dir");
    assert!(under_target("x", &dir).ends_with("target/tuning/new-dir"));
}

#[test]
#[should_panic(expected = "must be under")]
fn an_output_directory_outside_target_is_refused() {
    under_target("x", Path::new("/tmp/elsewhere"));
}

#[test]
#[ignore]
fn list_new_links() {
    // A tool run by hand: it does nothing, and says so, when LEYLINE_BASE_BIN is not set.
    if std::env::var_os("LEYLINE_BASE_BIN").is_none() {
        eprintln!("list_new_links: nothing done; it runs when LEYLINE_BASE_BIN is set");
        return;
    }
    let base_bin = PathBuf::from(
        std::env::var_os("LEYLINE_BASE_BIN").expect("LEYLINE_BASE_BIN: the base leyline binary"),
    );
    assert!(base_bin.is_file(), "{} is not a file", base_bin.display());
    let half = match std::env::var("LEYLINE_HALF").as_deref() {
        Ok("tune") => "tune",
        Ok("held-out") => "held-out",
        _ => panic!("LEYLINE_HALF is `tune` or `held-out`"),
    };
    let out_dir = target_dir_from_env("LEYLINE_LINKS_OUT")
        .expect("LEYLINE_LINKS_OUT: a directory under target/");
    let base_dir = target_dir_from_env("LEYLINE_BASE_STORE_DIR").unwrap_or_else(|| out_dir.clone());
    let current_bin = Path::new(env!("CARGO_BIN_EXE_leyline"));
    for (name, commit) in CORPORA {
        let repo = corpus(name);
        // The base engine's store is reused when present: `index` is incremental.
        let base_store = base_dir.join(format!("{name}-base.db"));
        index_with(&base_bin, &repo, &base_store, commit);
        // The current engine's constants may differ from run to run: always start afresh.
        let current_store = out_dir.join(format!("{name}-current.db"));
        remove_store(&current_store);
        index_with(current_bin, &repo, &current_store, commit);

        let (base, base_guessed) = links_in_store(&base_store);
        let (current, current_guessed) = links_in_store(&current_store);
        let LinkDifferences {
            new,
            lost,
            rescored,
        } = new_and_lost(&base, &current);

        let one_parent: BTreeSet<String> = git_out(&repo, &["rev-list", "--parents", commit])
            .lines()
            .filter_map(|l| {
                let mut ids = l.split(' ');
                let id = ids.next()?;
                (ids.count() == 1).then(|| id.to_string())
            })
            .collect();
        let in_half = |c: &str| one_parent.contains(c) && (in_tuning_half(c) == (half == "tune"));
        let new: Vec<LinkRow> = new.into_iter().filter(|r| in_half(&r.commit)).collect();
        let new = without_carried(new);

        let write = |file: String, text: String| {
            std::fs::write(out_dir.join(file), text).unwrap();
        };
        write(format!("{name}-{half}-pairs.tsv"), link_lines(&new, false));
        write(format!("{name}-{half}-scores.tsv"), link_lines(&new, true));
        write(format!("{name}-lost.tsv"), link_lines(&lost, false));
        write(format!("{name}-rescored.tsv"), rescored_lines(&rescored));
        let certain = new.iter().filter(|r| r.guess.is_none()).count();
        let (base_links, current_links) = (guessed_links(&base), guessed_links(&current));
        println!(
            "{name}: pairs {n}, scores {n}, certain {certain}, lost {l}, rescored {r}; guess \
             events: base {base_guessed}, current {current_guessed}; guessed links: base \
             {base_links}, current {current_links}",
            n = new.len(),
            l = lost.len(),
            r = rescored.len()
        );
    }
}
