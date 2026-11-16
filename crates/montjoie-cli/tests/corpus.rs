//! Real corpora: Olifant (Haskell) and httpx (Python), pinned by `scripts/fetch-corpora.sh`.
//! Every test is ignored: they need the clones and, for two of them, `ruff` and `ormolu`.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p montjoie-cli --test corpus -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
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

// ---------------------------------------------------------------------------------------
// The full histories: determinism, the labelled lineage facts, and timings

const CORPORA: [(&str, &str); 2] = [("httpx", HTTPX_COMMIT), ("olifant", OLIFANT_COMMIT)];

/// How many definitions the determinism and timing tests read lineages for.
const SAMPLE: usize = 50;

/// `montjoie -C <repo> --store <store> <args>` with `threads` worker threads: whether it
/// succeeded, stdout, and stderr.
fn mj_status(repo: &Path, store: &Path, threads: u32, args: &[&str]) -> (bool, Vec<u8>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_montjoie"))
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args)
        .env("RAYON_NUM_THREADS", threads.to_string())
        .output()
        .expect("run montjoie");
    (
        out.status.success(),
        out.stdout,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// [`mj_status`], expecting success; stdout.
fn mj(repo: &Path, store: &Path, threads: u32, args: &[&str]) -> Vec<u8> {
    let (ok, stdout, stderr) = mj_status(repo, store, threads, args);
    assert!(ok, "montjoie {args:?} failed: {stderr}");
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
        let diff = json(&run_both(&["diff", "--json", &root, commit], "diff"));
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
}

/// The value of a `key = "value"` line, with `\"` and `\\` unescaped.
fn toml_string(line: &str, value: &str) -> String {
    let inner = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or_else(|| panic!("not a string value: {line}"));
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                other => panic!("unknown escape \\{other:?} in {line}"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The facts of `<corpus>-lineage-facts.toml`, in file order. The files use only
/// `[[fact]]` tables of one-line string values, and anything else is refused.
fn read_facts(corpus: &str) -> Vec<Fact> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus-expected")
        .join(format!("{corpus}-lineage-facts.toml"));
    let text = std::fs::read_to_string(&path)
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
        let (key, value) = line
            .split_once(" = ")
            .unwrap_or_else(|| panic!("unexpected line in {}: {line}", path.display()));
        let value = toml_string(line, value);
        let fact = facts.last_mut().expect("a key before the first [[fact]]");
        match key {
            "set" => fact.set = value,
            "kind" => fact.kind = value,
            "commit" => fact.commit = value,
            "from" => fact.from = value,
            "to" => fact.to = value,
            "note" => {}
            _ => panic!("unknown key {key} in {}", path.display()),
        }
    }
    for f in &facts {
        assert!(
            ["tune", "held-out"].contains(&f.set.as_str()),
            "bad set in {f:?}"
        );
        assert_eq!(f.commit.len(), 40, "bad commit in {f:?}");
        let (needs_from, needs_to) = match f.kind.as_str() {
            "continues" => (true, true),
            "created" => (false, true),
            "deleted" => (true, false),
            _ => panic!("bad kind in {f:?}"),
        };
        assert_eq!(!f.from.is_empty(), needs_from, "from in {f:?}");
        assert_eq!(!f.to.is_empty(), needs_to, "to in {f:?}");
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

/// What the engine answered for one fact.
struct Verdict {
    correct: bool,
    /// The engine made a link, without the guess mark, that the fact says is wrong.
    unmarked_wrong_link: bool,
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
        let languages: Vec<(&str, u32, [u8; 32])> = montjoie_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = montjoie_store::SqliteStore::open(&self.store, &languages).unwrap();
        let repo = montjoie_history::Repo::discover(&self.repo).unwrap();
        let at = repo.resolve(rev).unwrap();
        let bytes = montjoie_store::Oid::from_hex(lineage)
            .expect("a lineage id")
            .0;
        let id = montjoie_store::LineageId(bytes.try_into().expect("16 bytes"));
        montjoie_history::events_at(&repo, &store, id, &at)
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
        let languages: Vec<(&str, u32, [u8; 32])> = montjoie_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = montjoie_store::SqliteStore::open(&self.store, &languages).unwrap();
        let repo = montjoie_history::Repo::discover(&self.repo).unwrap();
        let at = repo.resolve(rev).unwrap();
        let options = montjoie_history::Options::default();
        montjoie_history::lineages_at(&repo, &store, &at, &options)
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
                let from = self.lineage_of(&f.from, &parent);
                let to = self.lineage_of(&f.to, &f.commit);
                match (from, to) {
                    (Some(a), Some(b)) if a == b => Verdict {
                        correct: true,
                        unmarked_wrong_link: false,
                        detail: String::new(),
                    },
                    (from, to) => {
                        let mut detail = format!(
                            "    from lineage {}, to lineage {}",
                            from.as_deref().unwrap_or("(no such definition)"),
                            to.as_deref().unwrap_or("(no such definition)")
                        );
                        // `to` exists and is another lineage than `from`'s. Unless the
                        // commit created it, the engine continued something else into it:
                        // a wrong link, which must carry the guess mark.
                        let mut wrong_link = false;
                        if let Some(events) = self.events_of_address(&f.to, &f.commit) {
                            let created_here = events.first().is_some_and(|e| {
                                e.kind == "created" && brought.contains(&e.commit)
                            });
                            wrong_link = !created_here && unmarked(&events);
                            detail.push_str(&format!("\n    events of to:\n{}", lines(&events)));
                        }
                        if let Some(a) = from {
                            let events = self.events_of_lineage(&a, &f.commit);
                            detail.push_str(&format!(
                                "\n    events of from's lineage seen from the commit:\n{}",
                                lines(&events)
                            ));
                        }
                        incorrect(wrong_link, detail)
                    }
                }
            }
            "created" => {
                let Some(events) = self.events_of_address(&f.to, &f.commit) else {
                    return incorrect(false, "    to: no such definition".to_string());
                };
                let created_here = events
                    .first()
                    .is_some_and(|e| e.kind == "created" && brought.contains(&e.commit));
                if created_here {
                    Verdict {
                        correct: true,
                        unmarked_wrong_link: false,
                        detail: String::new(),
                    }
                } else {
                    incorrect(
                        unmarked(&events),
                        format!("    events of to:\n{}", lines(&events)),
                    )
                }
            }
            "deleted" => {
                let Some(lineage) = self.lineage_of(&f.from, &parent) else {
                    return incorrect(false, "    from: no such definition".to_string());
                };
                let events = self.events_of_lineage(&lineage, &f.commit);
                let holder = self.holder_of(&lineage, &f.commit);
                deleted_verdict(&lineage, &events, &brought, holder.as_deref())
            }
            other => panic!("unknown kind {other}"),
        }
    }
}

fn incorrect(unmarked: bool, detail: String) -> Verdict {
    Verdict {
        correct: false,
        unmarked_wrong_link: unmarked,
        detail,
    }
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
        return incorrect(
            !deleted_here && unmarked(events, brought),
            format!(
                "    from's lineage {lineage} is at {address} in the commit:\n{}",
                lines(events)
            ),
        );
    }
    if deleted_here {
        Verdict {
            correct: true,
            unmarked_wrong_link: false,
            detail: String::new(),
        }
    } else {
        incorrect(
            unmarked(events, brought),
            format!(
                "    events of from's lineage {lineage} seen from the commit:\n{}",
                lines(events)
            ),
        )
    }
}

/// The harness's own judgement of a `deleted` fact, on events written here: no corpus
/// is needed. The commit brings `c1`; `c0` is before it.
#[test]
fn a_deleted_fact_whose_definition_was_linked_on_is_judged() {
    let ev = |commit: &str, kind: &str, from: Option<&str>, guess: Option<f64>| Ev {
        commit: format!("{commit}{}", "0".repeat(38)),
        kind: kind.to_string(),
        address: "a.py:f".to_string(),
        from: from.map(str::to_string),
        guess,
    };
    let brought = BTreeSet::from([ev("c1", "", None, None).commit]);
    let created = || ev("c0", "created", None, None);
    let verdict = |events: &[Ev], holder: Option<&str>| {
        let v = deleted_verdict("abc", events, &brought, holder);
        (v.correct, v.unmarked_wrong_link)
    };
    // Deleted at the commit and on no definition of it: the fact holds.
    let gone = [created(), ev("c1", "deleted", None, None)];
    assert_eq!(verdict(&gone, None), (true, false));
    // Linked on to another definition with no guess mark: wrong, and an unmarked link.
    let renamed = [created(), ev("c1", "renamed", Some("a.py:f"), None)];
    assert_eq!(verdict(&renamed, Some("a.py:g")), (false, true));
    // Still on a definition and no link at all brought by the commit: the same.
    assert_eq!(verdict(&[created()], Some("a.py:f")), (false, true));
    // Linked on as a guess: wrong, but marked.
    let guessed = [created(), ev("c1", "renamed", Some("a.py:f"), Some(0.7))];
    assert_eq!(verdict(&guessed, Some("a.py:g")), (false, false));
    // Deleted on a branch and kept by the merge: wrong, and no link of the engine's.
    assert_eq!(verdict(&gone, Some("a.py:f")), (false, false));
    // On no definition and no `deleted` brought by the commit: wrong, and unexplained.
    assert_eq!(verdict(&[created()], None), (false, true));
}

fn fact_line(f: &Fact) -> String {
    match f.kind.as_str() {
        "continues" => format!("{} continues {} -> {}", &f.commit[..7], f.from, f.to),
        "created" => format!("{} created {}", &f.commit[..7], f.to),
        _ => format!("{} deleted {}", &f.commit[..7], f.from),
    }
}

/// The facts per corpus and set: (corpus, facts in the file, of them in each set).
const FACT_COUNTS: [(&str, usize, usize); 2] = [("httpx", 30, 15), ("olifant", 32, 16)];

/// The design's bar (section 11, criterion 1): the fraction of the held-out facts the
/// engine must answer correctly. Printed against, not asserted: see `labelled_facts_hold`.
const BAR: f64 = 0.90;

/// The facts the engine answers wrongly today, per corpus and set, as `fact_line` names
/// them. Pinned so that a fact that starts passing, or one that starts failing, fails
/// the test and is named: the list changes only on purpose.
const PINNED_FAILURES: &[(&str, &str, &str)] = &[
    (
        "httpx",
        "held-out",
        "a7092af continues httpx/_urlparse.py:percent_encode -> httpx/_urlparse.py:PERCENT",
    ),
    (
        "httpx",
        "held-out",
        "910aa90 continues httpx/exceptions.py:RedirectBodyUnavailable -> \
         httpx/exceptions.py:RequestBodyUnavailable",
    ),
    (
        "httpx",
        "tune",
        "36af9d9 continues httpx/concurrency/auto.py:AutoBackend.get_semaphore -> \
         httpx/concurrency/auto.py:AutoBackend.create_semaphore",
    ),
    (
        "olifant",
        "held-out",
        "64ddfb2 continues src/Olifant/Language/Captures.hs:nameIs -> \
         src/Olifant/Language/Captures.hs:nameMatcher",
    ),
    (
        "olifant",
        "held-out",
        "4d4869f continues src/Olifant/Server/Unit.hs:unitHeader -> \
         src/Olifant/Server/Unit.hs:ownerHeader",
    ),
];

/// The labelled lineage facts, against the engine.
///
/// The design's bar for the held-out half is 0.90 of the facts correct on each corpus,
/// and no incorrect link without the guess mark. The first half is NOT met: httpx 13/15
/// and Olifant 14/16. The second is met, and asserted here on both halves of both
/// corpora: for a `continues` fact answered wrongly, `to` continuing something other
/// than `from` with no guess among the events the commit brings is such a link, and so
/// is a `created` or `deleted` fact's definition linked on without one. For a `deleted`
/// fact that is its lineage still on a definition of the commit, or on none with no
/// `deleted` among the events the commit brings (`deleted_verdict`, which has a test of
/// its own); a lineage that a commit the fact covers deleted and the merge kept is a
/// wrong answer and no link. A `deleted` fact holds only when the lineage is on no
/// definition of the commit.
///
/// This test pins the measured state rather than the bar: it asserts that the facts
/// answered wrongly are exactly `PINNED_FAILURES`, and prints each ratio with
/// `bar 0.90: MET` or `NOT MET` without asserting it. Changing the bar, or accepting
/// this result, is the owner's decision. The held-out facts have now been seen, so a
/// fair re-measurement after more matcher work needs fresh held-out facts.
///
/// Both halves by default; `MONTJOIE_FACTS=tune` (or `held-out`) checks one half only.
#[test]
#[ignore]
fn labelled_facts_hold() {
    let sets: &[&str] = match std::env::var("MONTJOIE_FACTS").as_deref() {
        Ok("tune") => &["tune"],
        Ok("held-out") => &["held-out"],
        Err(_) => &["held-out", "tune"],
        Ok(other) => panic!("MONTJOIE_FACTS is `tune` or `held-out`, not `{other}`"),
    };
    let mut failures = Vec::new();
    let mut summary = Vec::new();
    for (name, in_file, in_set) in FACT_COUNTS {
        let all = read_facts(name);
        assert_eq!(all.len(), in_file, "{name}: facts in the file");
        let chosen: Vec<&Fact> = all
            .iter()
            .filter(|f| sets.contains(&f.set.as_str()))
            .collect();
        let commits: BTreeSet<&str> = chosen.iter().map(|f| f.commit.as_str()).collect();
        let revs: Vec<&str> = commits.into_iter().collect();
        let indexed = Indexed::new(name, &revs);
        for &set in sets {
            let facts: Vec<&Fact> = chosen.iter().copied().filter(|f| f.set == set).collect();
            assert_eq!(facts.len(), in_set, "{name}: facts in the {set} set");
            let (mut correct, mut unmarked) = (0usize, 0usize);
            let mut wrong: BTreeSet<String> = BTreeSet::new();
            for f in &facts {
                let v = indexed.judge(f);
                let mark = match (v.correct, v.unmarked_wrong_link) {
                    (true, _) => "ok",
                    (false, false) => "WRONG",
                    (false, true) => "WRONG, UNMARKED LINK",
                };
                eprintln!("{name} {set}: [{mark}] {}", fact_line(f));
                if !v.correct {
                    eprintln!("{}", v.detail);
                    wrong.insert(fact_line(f));
                }
                correct += usize::from(v.correct);
                unmarked += usize::from(v.unmarked_wrong_link);
            }
            let rate = correct as f64 / facts.len() as f64;
            let met = if rate >= BAR { "MET" } else { "NOT MET" };
            let line = format!(
                "{name} {set}: {correct}/{} correct ({rate:.3}), bar {BAR:.2}: {met}; \
                 {unmarked} unmarked wrong links",
                facts.len()
            );
            eprintln!("{line}");
            summary.push(line);
            if unmarked > 0 {
                failures.push(format!(
                    "{name} {set}: {unmarked} links the facts say are wrong, made without \
                     the guess mark"
                ));
            }
            let pinned: BTreeSet<String> = PINNED_FAILURES
                .iter()
                .filter(|(c, s, _)| *c == name && *s == set)
                .map(|(_, _, f)| f.to_string())
                .collect();
            for f in wrong.difference(&pinned) {
                failures.push(format!("{name} {set}: newly wrong, not pinned: {f}"));
            }
            for f in pinned.difference(&wrong) {
                failures.push(format!("{name} {set}: pinned as wrong, now correct: {f}"));
            }
        }
    }
    eprintln!("{}", summary.join("\n"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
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
            if v.correct { "ok" } else { "WRONG" },
            fact_line(f)
        );
        if !v.correct {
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
