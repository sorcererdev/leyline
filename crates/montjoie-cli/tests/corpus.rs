//! Real corpora: Olifant (Haskell) and httpx (Python), pinned by `scripts/fetch-corpora.sh`.
//! Every test is ignored: they need the clones and, for two of them, `ruff` and `ormolu`.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p montjoie-cli --test corpus -- --ignored --nocapture`

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use montjoie_lang::{Hash, Language, analyze};
use serde_json::Value;

const OLIFANT_COMMIT: &str = "ea15e113f825e8219918bd155ea30e1372ee0e2f";
const HTTPX_COMMIT: &str = "26d48e0634e6ee9cdc0533996db289ce4b430177";

/// Regenerate an expected file instead of comparing: `MONTJOIE_BLESS=1` (exactly `1`).
const BLESS: &str = "MONTJOIE_BLESS";

/// Whether expected files are to be regenerated.
fn blessing() -> bool {
    std::env::var_os(BLESS).is_some_and(|v| v == "1")
}

/// How many Olifant files ormolu may reject before the formatter test fails.
const MAX_ORMOLU_REJECTED: usize = 5;

fn corpus(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/corpora");
    let dir = dir.join(name);
    assert!(
        dir.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        dir.display()
    );
    dir
}

/// `montjoie defs --json --at <commit>` on `repo` with the store at `store`; stdout bytes.
fn defs_json(repo: &Path, store: &Path, commit: &str, threads: u32) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_montjoie"))
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(["defs", "--json", "--at", commit])
        .env("RAYON_NUM_THREADS", threads.to_string())
        .output()
        .expect("run montjoie");
    assert!(
        out.status.success(),
        "montjoie defs failed: {}",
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
fn rows(lang: &Language, source: &str) -> BTreeMap<String, Row> {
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
    lang: &Language,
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

/// The `ruff format` configurations of the Python formatter test in montjoie-lang.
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
    let lang = montjoie_lang::by_name("python").unwrap();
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
    let lang = montjoie_lang::by_name("haskell").unwrap();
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
