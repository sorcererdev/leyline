//! The dependency half on a real project, httpx, with the real indexer (design sections
//! 9 and 10): its properties, the demonstration, the timings, and the harness of the one
//! measurement (the facts and the edge sample).
//!
//! Every test that needs the indexer is ignored: they need `target/corpora/httpx`
//! (`scripts/fetch-corpora.sh`) and the program `LEYLINE_SCIP_PYTHON` names, with `node`
//! on `PATH`. Without the indexer a test says why and returns; with
//! `LEYLINE_REQUIRE_TOOLS` set it fails instead. Stores, clones and outputs are under
//! `target/deps-corpus/`, emptied by each test for its own part; the corpus clone is only
//! read. The tests take one lock, so that no two indexer runs overlap and the timings are
//! of one thing at a time.
//!
//! Run: `LEYLINE_SCIP_PYTHON=$PWD/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python
//! cargo test --release -p sorcerer-leyline --test deps_corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;
use sorcerer_leyline_deps::testing::stored_positions;
use sorcerer_leyline_deps::{
    Ask, DefId, DepsConfig, Found, Graph, ModuleRef, POSITIONS_VERSION, Positions, TreeDeps,
    TreeFile, Use, What, config_of, deps_at, graph, key_config, meanings, module_references,
    through_dependency,
};
use sorcerer_leyline_history::{
    CommitId, ExportLimits, IgnoreSet, Options, Repo, language_files, semantic_diff,
};
use sorcerer_leyline_lang::{
    Budget, Grammars, Language, ParsedFile, Ready, Renames, own_name, parse_file,
};
use sorcerer_leyline_platform::{paths, testing};
use sorcerer_leyline_store::{DepsKey, DepsStore, SqliteDepsStore, SqliteStore};
use sorcerer_leyline_testkit::TestRepo;

use common::corpora::{HTTPX_COMMIT, blessing, corpus, target_dir, target_dir_from_env};
use common::empty_git_config;

/// The two releases of the demonstration (design section 10).
const RELEASE_FROM: &str = "0.27.0";
const RELEASE_TO: &str = "0.28.1";

/// How many definitions the export-path and property tests take.
const SHOWN: usize = 20;
const PROPERTY_CASES: usize = 5;

/// The facts of the httpx fact file the engine is known to miss, as (from, to): pinned
/// when the file is read from `corpus-expected/`. The engine frozen for the measurement
/// of 17 November missed six; five of them were names the project re-exports through a
/// star import, which the indexer points at a definition of another name (design section
/// 8.3), and are found since the engine looks such names up in the module itself (star
/// re-export design, section 6). The one left is a method named like a builtin, which
/// the indexer gives the builtin's symbol.
const PINNED_MISSING: &[(&str, &str)] = &[(
    "tests/models/test_cookies.py:test_cookies_update",
    "httpx/_models.py:Cookies.set",
)];

/// The facts of the httpx re-export fact file the engine is known to miss, as (from,
/// to): pinned when the file is read from `corpus-expected/`. Both are
/// `httpx.__version__`, a name that is both a sub-module of the package and a constant
/// imported from that sub-module by name; the index says the name is the module, the
/// engine trusts a module, and the edge goes to the module `httpx/__version__.py`
/// instead of the constant. Measured once at the tag `frozen-star`: 57 of 59 found.
const PINNED_REEXPORT_MISSING: &[(&str, &str)] = &[
    (
        "tests/client/test_client.py:test_raw_client_header",
        "httpx/__version__.py:__version__",
    ),
    (
        "tests/test_asgi.py:test_asgi_headers",
        "httpx/__version__.py:__version__",
    ),
];

/// The seed of the edge sample (design section 9).
// The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
const SAMPLE_SEED: &[u8] = b"montjoie-edge-sample-1\0";
/// The seed of the sample of edges that exist only because of the lookup (star re-export
/// design, section 8).
// The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
const LOOKUP_SAMPLE_SEED: &[u8] = b"montjoie-edge-sample-2\0";
const SAMPLE_SIZE: usize = 100;

/// A fixed identity and date for the commits the tests make in their clones.
const GIT_DATE: &str = "@1767225600 +0000";

static HEAVY: Mutex<()> = Mutex::new(());

/// The lock every test that runs the indexer or the binary holds.
fn heavy() -> MutexGuard<'static, ()> {
    HEAVY.lock().unwrap_or_else(|e| e.into_inner())
}

/// [`python`], ready to parse.
fn python_ready() -> &'static Ready {
    sorcerer_leyline_lang::adapters::testing::grammars()
        .ready(python())
        .unwrap()
}

fn python() -> &'static Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

fn config() -> &'static DepsConfig {
    config_of(python()).expect("python has deps.toml")
}

/// Whether a test that needs `what` goes on without it: no when
/// `LEYLINE_REQUIRE_TOOLS` is set (it fails), else it prints why it skips.
fn skip(test: &str, what: &str, why: &str) {
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} needs {what} and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: skipped: {why}");
}

/// The indexer, found as the command line finds it, or `None` after [`skip`].
fn indexer(test: &str) -> Option<Found> {
    let why = match std::env::var_os("LEYLINE_SCIP_PYTHON") {
        None => "LEYLINE_SCIP_PYTHON is not set".to_string(),
        Some(_) => match sorcerer_leyline_deps::find(config()) {
            Ok(found) => return Some(found),
            Err(e) => e.reason(),
        },
    };
    skip(test, "the indexer", &why);
    None
}

/// Whether `ruff` runs, else [`skip`].
fn ruff(test: &str) -> bool {
    let ok = Command::new("ruff")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        skip(test, "ruff", "ruff is not on the PATH");
    }
    ok
}

/// `target/deps-corpus/<name>`, empty.
fn work(name: &str) -> PathBuf {
    let dir = target_dir().join("deps-corpus").join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    paths::canonical(&dir).unwrap()
}

/// `target/deps-corpus/<name>`, made if missing and not emptied: for outputs that
/// several tests write side by side, each its own files.
fn kept(name: &str) -> PathBuf {
    let dir = target_dir().join("deps-corpus").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    paths::canonical(&dir).unwrap()
}

/// The directory of the store shared by the tests that only read httpx at the pinned
/// commit: emptied once per run, so the indexer runs on that tree once per run.
fn pinned_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| work("pinned")).clone()
}

/// `git <args>` in `dir`, with no configuration of the machine and a fixed identity and
/// date: trimmed stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Leyline Tests")
        .env("GIT_AUTHOR_EMAIL", "tests@example.invalid")
        .env("GIT_COMMITTER_NAME", "Leyline Tests")
        .env("GIT_COMMITTER_EMAIL", "tests@example.invalid")
        .env("GIT_AUTHOR_DATE", GIT_DATE)
        .env("GIT_COMMITTER_DATE", GIT_DATE)
        .args(["-c", "commit.gpgsign=false"])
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

/// A clone of httpx in `dir`: bare, or with the pinned commit checked out.
fn clone_httpx(dir: &Path, bare: bool) -> PathBuf {
    let source = corpus("httpx");
    let source = source.to_str().unwrap();
    let dest = dir.join(if bare { "httpx.git" } else { "httpx" });
    let dest_s = dest.to_str().unwrap();
    let mut args = vec!["clone", "--quiet", "--local", "--no-hardlinks"];
    if bare {
        args.push("--bare");
    }
    args.extend([source, dest_s]);
    git(dir, &args);
    if !bare {
        git(&dest, &["checkout", "--quiet", "--detach", HTTPX_COMMIT]);
    }
    dest
}

/// Commits everything in `repo`'s working tree: the new commit's id.
fn commit_all(repo: &Path, message: &str) -> String {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "--quiet", "-m", message]);
    git(repo, &["rev-parse", "HEAD"])
}

/// `leyline -C <repo> --store <store> <args>` with this process's environment (the
/// indexer included), expecting success: stdout.
fn mj(repo: &Path, store: &Path, args: &[&str]) -> Vec<u8> {
    mj_at(repo, Some(store), args)
}

/// [`mj`] without `--store`: the store is in its default place, inside the repository's
/// git directory.
fn mj_default(repo: &Path, args: &[&str]) -> Vec<u8> {
    mj_at(repo, None, args)
}

fn mj_at(repo: &Path, store: Option<&Path>, args: &[&str]) -> Vec<u8> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_leyline"));
    command
        .env("LEYLINE_HOME", common::corpora::corpus_home())
        .arg("-C")
        .arg(repo);
    if let Some(store) = store {
        command.arg("--store").arg(store);
    }
    let out = command.args(args).output().expect("run leyline");
    assert!(
        out.status.success(),
        "leyline {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// [`mj`], parsed as JSON.
fn mj_json(repo: &Path, store: &Path, args: &[&str]) -> Value {
    serde_json::from_slice(&mj(repo, store, args)).expect("JSON output")
}

/// Checks that the Python entry of a `dependency_half.languages` list is `ok`.
fn assert_ok(languages: &Value) {
    let entry = languages
        .as_array()
        .expect("a list of languages")
        .iter()
        .find(|l| l["language"] == "python")
        .expect("a python entry");
    assert_eq!(
        entry["status"], "ok",
        "the dependency half is not ok: {entry}"
    );
}

/// The dependency half of `commit`, with the dependency file in `dir` (beside the store
/// `dir/s.db`, as the command line has it), running the indexer when nothing is stored.
fn half(repo: &Repo, dir: &Path, commit: &CommitId, renames: Option<&Renames>) -> TreeDeps {
    try_half(repo, dir, commit, renames)
        .unwrap()
        .unwrap_or_else(|why| panic!("the dependency half is not ok: {}", why.reason()))
}

/// [`half`], or why not.
fn try_half(
    repo: &Repo,
    dir: &Path,
    commit: &CommitId,
    renames: Option<&Renames>,
) -> Result<Result<TreeDeps, sorcerer_leyline_deps::Unavailable>, sorcerer_leyline_history::Error> {
    let mut deps = SqliteDepsStore::open(&deps_path(dir)).unwrap();
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(600),
        renames,
        find: &sorcerer_leyline_deps::find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    deps_at(
        repo,
        &mut deps,
        dir,
        sorcerer_leyline_lang::adapters::testing::grammars(),
        commit,
        python(),
        &Options::default(),
        &ask,
    )
}

fn deps_path(dir: &Path) -> PathBuf {
    SqliteDepsStore::path_beside(&dir.join("s.db"))
}

/// The key the commit's index is stored under.
fn key(repo: &Repo, commit: &CommitId, found: &Found) -> DepsKey {
    key_of_tree(repo.tree_id(commit).unwrap(), found)
}

/// The key a tree's index is stored under.
fn key_of_tree(tree: sorcerer_leyline_store::Oid, found: &Found) -> DepsKey {
    DepsKey {
        tree,
        language: python().name.to_string(),
        indexer: config().indexer.clone(),
        version: found.version.clone(),
        mode: "isolated".to_string(),
        config: key_config(python().deps_toml().unwrap(), POSITIONS_VERSION),
    }
}

/// The entry stored for the commit in the dependency file of `dir`: read its positions
/// with `stored_positions`.
fn stored(repo: &Repo, dir: &Path, commit: &CommitId, found: &Found) -> Vec<u8> {
    SqliteDepsStore::open(&deps_path(dir))
        .unwrap()
        .positions(&key(repo, commit, found))
        .unwrap()
        .expect("the commit's index is stored")
}

/// httpx at the pinned commit, read with the shared store.
struct Pinned {
    half: TreeDeps,
    positions: Positions,
    /// Every `.py` file of the tree, by path.
    py: BTreeMap<String, Vec<u8>>,
}

impl Pinned {
    fn new(found: &Found) -> Pinned {
        let repo = Repo::discover(&corpus("httpx")).unwrap();
        let commit = repo.resolve(HTTPX_COMMIT).unwrap();
        let half = half(&repo, &pinned_dir(), &commit, None);
        let positions = stored_positions(&stored(&repo, &pinned_dir(), &commit, found)).unwrap();
        let mut py = BTreeMap::new();
        for f in repo.files_at(&commit, &IgnoreSet::empty()).unwrap().files {
            if f.path.ends_with(".py") {
                py.insert(f.path.clone(), repo.read_blob(&f.blob).unwrap());
            }
        }
        Pinned {
            half,
            positions,
            py,
        }
    }

    /// The files of the half, parsed, index for index with `half.files`.
    fn parsed(&self) -> Vec<ParsedFile<'_>> {
        parsed_of(&self.half, &self.py)
    }

    /// The definitions in address order.
    fn by_address(&self) -> Vec<DefId> {
        let mut ids: Vec<DefId> = (0..self.half.graph.defs.len() as DefId).collect();
        ids.sort_by(|a, b| self.address(*a).cmp(self.address(*b)));
        ids
    }

    fn address(&self, d: DefId) -> &str {
        &self.half.graph.defs[d as usize].address
    }

    fn path(&self, d: DefId) -> &str {
        &self.half.files[self.half.graph.defs[d as usize].file as usize].0
    }
}

/// The files of `half`, parsed from `sources` (by path), index for index with
/// `half.files`.
fn parsed_of<'s>(half: &TreeDeps, sources: &'s BTreeMap<String, Vec<u8>>) -> Vec<ParsedFile<'s>> {
    half.files
        .iter()
        .map(|(path, _)| {
            let source = sources
                .get(path)
                .expect("a file of the half has its source");
            parse_file(python_ready(), source, Budget::unlimited()).expect("unlimited")
        })
        .collect()
}

/// The counts the measurement reports.
struct Counts {
    definitions: usize,
    edges: usize,
    names: u64,
    unresolved: u64,
    off_leaf: u32,
    /// Of `unresolved`, the names the index said were definitions of another name.
    distrusted: u32,
    /// Names the engine resolved itself, and of those the bare names.
    recovered: u32,
    recovered_bare: u32,
    /// Edges that exist only through names the engine resolved itself.
    lookup_edges: usize,
}

impl Counts {
    fn of(g: &Graph) -> Counts {
        let (names, unresolved) = g.totals();
        Counts {
            definitions: g.defs.len(),
            edges: g.uses.iter().map(Vec::len).sum(),
            names,
            unresolved,
            off_leaf: g.off_leaf,
            distrusted: g.distrusted,
            recovered: g.recovered,
            recovered_bare: g.recovered_bare,
            lookup_edges: g.recovered_uses.iter().map(Vec::len).sum(),
        }
    }

    fn line(&self) -> String {
        let share = |n: u64| 100.0 * n as f64 / self.names.max(1) as f64;
        format!(
            "{} definitions, {} edges, {} names, {} unresolved ({:.2}%), off_leaf {} ({:.2}% of names), \
             distrusted {} ({:.2}% of names), recovered {} (bare {}), {} lookup-only edges",
            self.definitions,
            self.edges,
            self.names,
            self.unresolved,
            share(self.unresolved),
            self.off_leaf,
            share(u64::from(self.off_leaf)),
            self.distrusted,
            share(u64::from(self.distrusted)),
            self.recovered,
            self.recovered_bare,
            self.lookup_edges
        )
    }
}

/// Every edge of the graph, `(from, to)` by address, sorted.
fn edges(g: &Graph) -> Vec<(String, String)> {
    pairs(g, &g.uses)
}

/// The edges that exist only through names the engine resolved itself
/// (`recovered_uses`), `(from, to)` by address, sorted.
fn lookup_edges(g: &Graph) -> Vec<(String, String)> {
    pairs(g, &g.recovered_uses)
}

/// The pairs of `targets` (for each definition, the definitions it uses), by address,
/// sorted.
fn pairs(g: &Graph, targets: &[Vec<DefId>]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = targets
        .iter()
        .enumerate()
        .flat_map(|(from, targets)| {
            targets.iter().map(move |&to| {
                (
                    g.defs[from].address.clone(),
                    g.defs[to as usize].address.clone(),
                )
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The [`SAMPLE_SIZE`] edges with the smallest BLAKE3 hash of `seed`, `from`, a zero
/// byte and `to`, in that order.
fn edge_sample<'a>(edges: &'a [(String, String)], seed: &[u8]) -> Vec<&'a (String, String)> {
    let mut hashed: Vec<([u8; 32], &(String, String))> = edges
        .iter()
        .map(|e| {
            let mut h = blake3::Hasher::new();
            h.update(seed);
            h.update(e.0.as_bytes());
            h.update(b"\0");
            h.update(e.1.as_bytes());
            (*h.finalize().as_bytes(), e)
        })
        .collect();
    hashed.sort();
    hashed
        .into_iter()
        .take(SAMPLE_SIZE)
        .map(|(_, e)| e)
        .collect()
}

fn tsv<'a>(edges: impl IntoIterator<Item = &'a (String, String)>) -> String {
    edges
        .into_iter()
        .map(|(from, to)| format!("{from}\t{to}\n"))
        .collect()
}

/// Writes `all` as `<prefix>-edges.tsv` and its sample by `seed` as
/// `<prefix>-edge-sample.tsv` into `dir`, removing those two files first and touching no
/// other: how many edges.
fn write_edges(dir: &Path, prefix: &str, all: &[(String, String)], seed: &[u8]) -> usize {
    for file in [
        format!("{prefix}-edges.tsv"),
        format!("{prefix}-edge-sample.tsv"),
    ] {
        let path = dir.join(file);
        if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }
    }
    std::fs::write(dir.join(format!("{prefix}-edges.tsv")), tsv(all)).unwrap();
    std::fs::write(
        dir.join(format!("{prefix}-edge-sample.tsv")),
        tsv(edge_sample(all, seed)),
    )
    .unwrap();
    all.len()
}

// ---------------------------------------------------------------------------------------
// Facts

/// A fact of a dependency fact file (design section 9).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    from: String,
    to: String,
    #[allow(dead_code)]
    cite: String,
    kind: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FactFile {
    fact: Vec<Fact>,
}

fn parse_facts(text: &str) -> Vec<Fact> {
    toml::from_str::<FactFile>(text)
        .unwrap_or_else(|e| panic!("not a fact file: {e}"))
        .fact
}

/// Checks that the file at `path` has the SHA-256 that `sums` (lines of a hash, two
/// blanks and a bare file name) lists for `name`.
fn check_hash(path: &Path, name: &str, sums: &str) {
    let listed = sums
        .lines()
        .find_map(|l| {
            let (hash, file) = l.split_once("  ")?;
            (file.trim() == name).then(|| hash.trim().to_string())
        })
        .unwrap_or_else(|| panic!("no hash is listed for {name}"));
    let actual =
        testing::sha256_of(path).unwrap_or_else(|e| panic!("cannot hash {}: {e}", path.display()));
    assert_eq!(
        actual,
        listed,
        "{} does not have the hash listed for {name}",
        path.display()
    );
}

/// The committed hashes of fact files: the file `sums` of `corpus-expected/`.
fn committed_sums(sums: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus-expected")
        .join(sums);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Whether the graph has the edge of each fact.
fn facts_found(g: &Graph, facts: &[Fact]) -> Vec<bool> {
    facts
        .iter()
        .map(|f| match (g.id(&f.from), g.id(&f.to)) {
            (Some(from), Some(to)) => g.uses[from as usize].contains(&to),
            _ => false,
        })
        .collect()
}

/// One line per fact, then the share found and whether the bar is met.
fn fact_report(facts: &[Fact], found: &[bool]) -> Vec<String> {
    let mut lines: Vec<String> = facts
        .iter()
        .zip(found)
        .map(|(f, &ok)| {
            format!(
                "{} {} -> {} ({})",
                if ok { "found  " } else { "MISSING" },
                f.from,
                f.to,
                f.kind
            )
        })
        .collect();
    lines.push(share_line(found));
    lines
}

/// Whether the edge of each fact is among those the graph has only through names the
/// engine resolved itself (`recovered_uses`).
fn facts_by_the_engine(g: &Graph, facts: &[Fact]) -> Vec<bool> {
    facts
        .iter()
        .map(|f| match (g.id(&f.from), g.id(&f.to)) {
            (Some(from), Some(to)) => g.recovered_uses[from as usize].contains(&to),
            _ => false,
        })
        .collect()
}

/// [`fact_report`] with each fact found by the engine (`by_engine`, a subset of `found`)
/// marked, then how many of the found are by the engine and how many would be found
/// without the lookup.
fn reexport_report(facts: &[Fact], found: &[bool], by_engine: &[bool]) -> Vec<String> {
    let mut lines = fact_report(facts, found);
    for (line, &engine) in lines.iter_mut().zip(by_engine) {
        if engine {
            line.push_str(", by the engine");
        }
    }
    let n = found.iter().filter(|&&f| f).count();
    let engine = by_engine.iter().filter(|&&e| e).count();
    lines.push(format!(
        "of the {n} found, {engine} by the engine; {} would be found without the lookup",
        n - engine
    ));
    lines
}

fn share_line(found: &[bool]) -> String {
    let n = found.iter().filter(|&&f| f).count();
    let share = n as f64 / found.len().max(1) as f64;
    format!(
        "found {n} of {} ({:.1}%); bar 0.90: {}",
        found.len(),
        100.0 * share,
        if share >= 0.90 { "MET" } else { "NOT MET" }
    )
}

/// The fact file `name`: from the directory `LEYLINE_DEPS_FACTS_DIR` names when set,
/// where it must be ([`fact_file_in`]), else from `corpus-expected/`.
fn fact_file(name: &str) -> Option<(PathBuf, bool)> {
    let dir = std::env::var_os("LEYLINE_DEPS_FACTS_DIR").map(PathBuf::from);
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-expected");
    fact_file_in(dir.as_deref(), &committed, name)
}

/// The fact file `name`: in `dir` when given, and then it must be there (a missing one
/// fails, saying which file is missing where); else the copy in `committed`, if there
/// is one. With whether it is the committed one.
fn fact_file_in(dir: Option<&Path>, committed: &Path, name: &str) -> Option<(PathBuf, bool)> {
    if let Some(dir) = dir {
        let path = dir.join(name);
        assert!(
            path.exists(),
            "the fact file {name} is not in {} (LEYLINE_DEPS_FACTS_DIR)",
            dir.display()
        );
        return Some((path, false));
    }
    let path = committed.join(name);
    path.exists().then_some((path, true))
}

#[test]
fn a_fact_file_is_taken_from_the_directory_given_else_the_committed_one() {
    let given = tempfile::tempdir().unwrap();
    let committed = tempfile::tempdir().unwrap();
    let name = "x-facts.toml";
    std::fs::write(given.path().join(name), "").unwrap();
    assert_eq!(
        fact_file_in(Some(given.path()), committed.path(), name),
        Some((given.path().join(name), false))
    );
    assert_eq!(fact_file_in(None, committed.path(), name), None);
    std::fs::write(committed.path().join(name), "").unwrap();
    assert_eq!(
        fact_file_in(None, committed.path(), name),
        Some((committed.path().join(name), true))
    );
}

#[test]
#[should_panic(expected = "the fact file y-facts.toml is not in")]
fn a_fact_file_missing_from_the_directory_given_fails() {
    let given = tempfile::tempdir().unwrap();
    let committed = tempfile::tempdir().unwrap();
    std::fs::write(committed.path().join("y-facts.toml"), "").unwrap();
    fact_file_in(Some(given.path()), committed.path(), "y-facts.toml");
}

const MADE_UP_FACTS: &str = r#"
[[fact]]
from = "httpx/_api.py:get"
to = "httpx/_api.py:request"
cite = "httpx/_api.py:195"
kind = "function called"

[[fact]]
from = "httpx/_client.py:Client.get"
to = "httpx/_client.py:Client.request"
cite = "httpx/_client.py:1053"
kind = "method through self"

[[fact]]
from = "httpx/_api.py:get"
to = "httpx/_api.py:stream"
cite = "httpx/_api.py:195"
kind = "wrong on purpose"
"#;

#[test]
fn a_fact_file_is_read_in_order() {
    let facts = parse_facts(MADE_UP_FACTS);
    let pairs: Vec<(&str, &str, &str)> = facts
        .iter()
        .map(|f| (f.from.as_str(), f.to.as_str(), f.kind.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            (
                "httpx/_api.py:get",
                "httpx/_api.py:request",
                "function called"
            ),
            (
                "httpx/_client.py:Client.get",
                "httpx/_client.py:Client.request",
                "method through self"
            ),
            (
                "httpx/_api.py:get",
                "httpx/_api.py:stream",
                "wrong on purpose"
            ),
        ]
    );
}

#[test]
#[should_panic(expected = "not a fact file")]
fn a_fact_with_an_unknown_field_is_refused() {
    parse_facts("[[fact]]\nfrom = \"a\"\nto = \"b\"\ncite = \"c\"\nkind = \"d\"\nnote = \"e\"\n");
}

#[test]
#[should_panic(expected = "not a fact file")]
fn a_fact_without_a_field_is_refused() {
    parse_facts("[[fact]]\nfrom = \"a\"\nto = \"b\"\nkind = \"d\"\n");
}

#[test]
fn a_file_with_the_listed_hash_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x-dependency-facts.toml");
    std::fs::write(&path, "hello\n").unwrap();
    // SHA-256 of "hello\n".
    let sums = "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03  x-dependency-facts.toml\n\
                0000000000000000000000000000000000000000000000000000000000000000  y-dependency-facts.toml\n";
    check_hash(&path, "x-dependency-facts.toml", sums);
}

#[test]
#[should_panic(expected = "does not have the hash listed")]
fn a_file_with_another_hash_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x-dependency-facts.toml");
    std::fs::write(&path, "hello, again\n").unwrap();
    let sums = "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03  x-dependency-facts.toml\n";
    check_hash(&path, "x-dependency-facts.toml", sums);
}

#[test]
fn the_share_line_says_whether_the_bar_is_met() {
    assert_eq!(
        share_line(&[true; 9].into_iter().chain([false]).collect::<Vec<_>>()),
        "found 9 of 10 (90.0%); bar 0.90: MET"
    );
    assert_eq!(
        share_line(&[true, false]),
        "found 1 of 2 (50.0%); bar 0.90: NOT MET"
    );
}

#[test]
fn the_sample_is_the_smallest_hashes_in_order() {
    let edges: Vec<(String, String)> = (0..300)
        .map(|i| (format!("a.py:f{i}"), format!("b.py:g{}", i % 7)))
        .collect();
    let sample = edge_sample(&edges, SAMPLE_SEED);
    assert_eq!(sample.len(), SAMPLE_SIZE);
    let hash = |e: &(String, String)| {
        let mut text = SAMPLE_SEED.to_vec();
        text.extend(e.0.as_bytes());
        text.push(0);
        text.extend(e.1.as_bytes());
        *blake3::hash(&text).as_bytes()
    };
    let mut all: Vec<[u8; 32]> = edges.iter().map(hash).collect();
    all.sort();
    let taken: Vec<[u8; 32]> = sample.iter().map(|e| hash(e)).collect();
    assert_eq!(taken, all[..SAMPLE_SIZE]);
    // Another seed takes another sample.
    assert_ne!(edge_sample(&edges, LOOKUP_SAMPLE_SEED), sample);
}

#[test]
fn the_reexport_report_tells_the_engines_own_finds() {
    let facts = parse_facts(MADE_UP_FACTS);
    let lines = reexport_report(&facts, &[true, true, false], &[true, false, false]);
    assert_eq!(
        lines,
        [
            "found   httpx/_api.py:get -> httpx/_api.py:request (function called), by the engine",
            "found   httpx/_client.py:Client.get -> httpx/_client.py:Client.request (method through self)",
            "MISSING httpx/_api.py:get -> httpx/_api.py:stream (wrong on purpose)",
            "found 2 of 3 (66.7%); bar 0.90: NOT MET",
            "of the 2 found, 1 by the engine; 1 would be found without the lookup",
        ]
    );
}

#[test]
#[should_panic(expected = "the facts missed differ from PINNED_X")]
fn a_miss_not_pinned_fails() {
    let facts = parse_facts(MADE_UP_FACTS);
    assert_missed(&facts, &[true, false, false], &[], "PINNED_X");
}

#[test]
fn the_misses_pinned_pass() {
    let facts = parse_facts(MADE_UP_FACTS);
    assert_missed(
        &facts,
        &[true, true, false],
        &[("httpx/_api.py:get", "httpx/_api.py:stream")],
        "PINNED_X",
    );
}

/// The fact check on three facts made up for it, two true and one not: `get` calls
/// `request` at `httpx/_api.py:195`, `Client.get` calls `self.request` at
/// `httpx/_client.py:1053`, and `get` does not call `stream`.
#[test]
#[ignore]
fn the_fact_check_finds_true_facts_and_misses_a_wrong_one() {
    let _lock = heavy();
    let Some(found) = indexer("the_fact_check_finds_true_facts_and_misses_a_wrong_one") else {
        return;
    };
    let p = Pinned::new(&found);
    let facts = parse_facts(MADE_UP_FACTS);
    let ok = facts_found(&p.half.graph, &facts);
    let lines = fact_report(&facts, &ok);
    for l in &lines {
        eprintln!("{l}");
    }
    assert_eq!(ok, [true, true, false]);
    assert!(lines[2].starts_with("MISSING httpx/_api.py:get -> httpx/_api.py:stream"));
    assert_eq!(lines[3], "found 2 of 3 (66.7%); bar 0.90: NOT MET");
}

#[test]
#[ignore]
fn dependency_facts_hold() {
    const NAME: &str = "httpx-dependency-facts.toml";
    let Some((path, committed)) = fact_file(NAME) else {
        eprintln!(
            "dependency_facts_hold: no facts (LEYLINE_DEPS_FACTS_DIR is not set and {NAME} is not in corpus-expected/)"
        );
        return;
    };
    check_hash(&path, NAME, &committed_sums("dependency-facts.sha256"));
    let _lock = heavy();
    let Some(found) = indexer("dependency_facts_hold") else {
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap();
    let facts = parse_facts(&text);
    let p = Pinned::new(&found);
    let ok = facts_found(&p.half.graph, &facts);
    for l in fact_report(&facts, &ok) {
        eprintln!("{l}");
    }
    if committed {
        assert_missed(&facts, &ok, PINNED_MISSING, "PINNED_MISSING");
    }
}

/// Checks that the facts not found are those of `pinned` (the constant `name`).
fn assert_missed(facts: &[Fact], found: &[bool], pinned: &[(&str, &str)], name: &str) {
    let missing: BTreeSet<(&str, &str)> = facts
        .iter()
        .zip(found)
        .filter(|(_, ok)| !**ok)
        .map(|(f, _)| (f.from.as_str(), f.to.as_str()))
        .collect();
    let pinned: BTreeSet<(&str, &str)> = pinned.iter().copied().collect();
    assert_eq!(missing, pinned, "the facts missed differ from {name}");
}

#[test]
#[ignore]
fn reexport_facts_hold() {
    const NAME: &str = "httpx-reexport-facts.toml";
    let Some((path, committed)) = fact_file(NAME) else {
        eprintln!(
            "reexport_facts_hold: no facts (LEYLINE_DEPS_FACTS_DIR is not set and {NAME} is not in corpus-expected/)"
        );
        return;
    };
    check_hash(&path, NAME, &committed_sums("reexport-facts.sha256"));
    let _lock = heavy();
    let Some(found) = indexer("reexport_facts_hold") else {
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap();
    let facts = parse_facts(&text);
    let p = Pinned::new(&found);
    let ok = facts_found(&p.half.graph, &facts);
    let by_engine = facts_by_the_engine(&p.half.graph, &facts);
    for l in reexport_report(&facts, &ok, &by_engine) {
        eprintln!("{l}");
    }
    if committed {
        assert_missed(
            &facts,
            &ok,
            PINNED_REEXPORT_MISSING,
            "PINNED_REEXPORT_MISSING",
        );
    }
}

// ---------------------------------------------------------------------------------------
// The probe package (star re-export design, section 2)

/// The probe package of the star re-export design, read from the repository.
fn probe_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/2026-11-star-reexports")
}

/// Every file under `dir`, by path relative to `root`, in path order.
fn files_under(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(root, &path, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_string();
            out.insert(rel, std::fs::read(&path).unwrap());
        }
    }
}

/// A probe repository: the dependency half of its one commit, the index's positions
/// and every file, by path.
struct Probe {
    half: TreeDeps,
    positions: Positions,
    files: BTreeMap<String, Vec<u8>>,
    /// The repository's working tree.
    tree: PathBuf,
}

/// A repository made of the files under `root` except those of `leave_out` (paths
/// relative to `root`), and `extra` (path and text), in one commit, with the repository
/// and the store in `target/deps-corpus/<name>`, indexed with `found`.
fn probe_repo(
    root: &Path,
    leave_out: &[&str],
    name: &str,
    extra: &[(&str, &str)],
    found: &Found,
) -> Probe {
    let dir = work(name);
    let mut files = BTreeMap::new();
    files_under(root, root, &mut files);
    for path in leave_out {
        assert!(
            files.remove(*path).is_some(),
            "{path} is not in {}",
            root.display()
        );
    }
    assert!(!files.is_empty(), "no probe in {}", root.display());
    for &(path, text) in extra {
        files.insert(path.to_string(), text.as_bytes().to_vec());
    }
    let clone = dir.join("repo");
    for (path, bytes) in &files {
        let at = clone.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    git(&clone, &["init", "--quiet"]);
    let head = commit_all(&clone, "the probe");
    let repo = Repo::discover(&clone).unwrap();
    let commit = repo.resolve(&head).unwrap();
    let store = dir.join("store");
    std::fs::create_dir_all(&store).unwrap();
    let half = half(&repo, &store, &commit, None);
    let positions = stored_positions(&stored(&repo, &store, &commit, found)).unwrap();
    Probe {
        half,
        positions,
        files,
        tree: clone,
    }
}

/// The dependency half of a repository made of the probe package's files and `extra`
/// (path and text), as [`probe_repo`] makes it.
fn probe_half(name: &str, extra: &[(&str, &str)], found: &Found) -> TreeDeps {
    let p = probe_repo(&probe_dir(), &[], name, extra, found);
    assert!(p.files.contains_key("pkg/__init__.py"), "no probe package");
    p.half
}

#[test]
#[ignore]
fn the_probe_package_resolves_every_row() {
    let _lock = heavy();
    let Some(found) = indexer("the_probe_package_resolves_every_row") else {
        return;
    };
    let h = probe_half("probe", &[], &found);
    assert_probe_rows(&h.graph);
}

/// A file that sorts before the package and reaches names through its star imports:
/// the indexer, visiting it first, writes at the module name of a star import the
/// symbol of a name reached through it, not the module (star re-export design, section
/// 13 item 1). The rows of the probe package hold all the same.
#[test]
#[ignore]
fn the_probe_package_resolves_when_a_user_sorts_first() {
    let _lock = heavy();
    let Some(found) = indexer("the_probe_package_resolves_when_a_user_sorts_first") else {
        return;
    };
    let user = "import pkg\n\n\ndef t():\n    pkg.eta()\n    pkg.epsilon()\n    pkg.alpha()\n    return pkg.beta()\n";
    let h = probe_half("probe-sorted-first", &[("aa/t.py", user)], &found);
    let g = &h.graph;
    let t = g.id("aa/t.py:t").expect("aa/t.py:t");
    let has: BTreeSet<&str> = g.uses[t as usize]
        .iter()
        .map(|&d| g.defs[d as usize].address.as_str())
        .collect();
    eprintln!("aa/t.py:t: uses {has:?}; names {:?}", g.names[t as usize]);
    for to in [
        "pkg/sub/deep.py:eta",
        "pkg/_b.py:epsilon",
        "pkg/_a.py:alpha",
        "pkg/_a.py:beta",
    ] {
        assert!(
            has.contains(to),
            "aa/t.py:t does not use {to}: uses {has:?}"
        );
    }
    assert_probe_rows(g);
}

/// The rows of the star re-export design's section 2 hold in `g`, a graph of a tree
/// holding the probe package.
fn assert_probe_rows(g: &Graph) {
    let id = |address: &str| g.id(address).unwrap_or_else(|| panic!("no {address}"));
    let uses = |address: &str| -> BTreeSet<&str> {
        g.uses[id(address) as usize]
            .iter()
            .map(|&d| g.defs[d as usize].address.as_str())
            .collect()
    };
    let rows: [(&str, &[&str]); 5] = [
        (
            "tests/test_attr.py:t",
            &[
                "pkg/_a.py:alpha",
                "pkg/_a.py:beta",
                "pkg/_a.py:Gamma",
                "pkg/_a.py:Gamma.run",
                "pkg/_b.py:delta",
                "pkg/_b.py:epsilon",
                "pkg/sub/deep.py:zeta",
                "pkg/sub/deep.py:eta",
                "pkg/_c.py:explicit",
            ],
        ),
        (
            "tests/test_star.py:t",
            &["pkg/_a.py:beta", "pkg/_b.py:epsilon", "pkg/sub/deep.py:eta"],
        ),
        (
            "tests/test_two_stars.py:t",
            &[
                "pkg/_a.py:alpha",
                "pkg/_a.py:beta",
                "pkg/_b.py:delta",
                "pkg/_b.py:epsilon",
            ],
        ),
        (
            "tests/test_from.py:t",
            &[
                "pkg/_a.py:beta",
                "pkg/_a.py:Gamma",
                "pkg/_b.py:epsilon",
                "pkg/sub/deep.py:eta",
                "pkg/_c.py:explicit",
            ],
        ),
        ("pkg/_d.py:own", &["pkg/_a.py:beta", "pkg/_c.py:explicit"]),
    ];
    for (from, expected) in rows {
        let has = uses(from);
        let names = &g.names[id(from) as usize];
        eprintln!(
            "{from}: uses {has:?}; recovered {} (bare {})",
            names.recovered, names.recovered_bare
        );
        for to in expected {
            assert!(
                has.contains(to),
                "{from} does not use {to}: uses {has:?}; names {names:?}"
            );
        }
    }
    let star = uses("tests/test_star.py:t");
    assert!(
        !star.contains("pkg/__init__.py"),
        "tests/test_star.py:t uses the module pkg/__init__.py: {star:?}"
    );
    let from = &g.names[id("tests/test_from.py:t") as usize];
    assert_eq!(
        from.recovered, 0,
        "tests/test_from.py:t has names the engine resolved itself: {from:?}"
    );
    eprintln!(
        "the probe package: recovered {} (bare {}), {} lookup-only edges",
        g.recovered,
        g.recovered_bare,
        lookup_edges(g).len()
    );
}

/// The re-export check on three facts of the probe package made up for it: `beta` used
/// after `from pkg import *` (the engine resolves it itself), `beta` imported by name
/// (the index resolves it), and `alpha`, which the star test does not use.
#[test]
#[ignore]
fn the_reexport_check_tells_what_the_engine_resolved() {
    let _lock = heavy();
    let Some(found) = indexer("the_reexport_check_tells_what_the_engine_resolved") else {
        return;
    };
    let h = probe_half("probe-facts", &[], &found);
    let facts = parse_facts(
        r#"
[[fact]]
from = "tests/test_star.py:t"
to = "pkg/_a.py:beta"
cite = "tests/test_star.py:5"
kind = "through a re-export or alias"

[[fact]]
from = "tests/test_from.py:t"
to = "pkg/_a.py:beta"
cite = "tests/test_from.py:5"
kind = "through a re-export or alias"

[[fact]]
from = "tests/test_star.py:t"
to = "pkg/_a.py:alpha"
cite = "tests/test_star.py:5"
kind = "wrong on purpose"
"#,
    );
    let ok = facts_found(&h.graph, &facts);
    let by_engine = facts_by_the_engine(&h.graph, &facts);
    let lines = reexport_report(&facts, &ok, &by_engine);
    for l in &lines {
        eprintln!("{l}");
    }
    assert_eq!(ok, [true, true, false]);
    assert_eq!(by_engine, [true, false, false]);
    assert_eq!(
        lines[4],
        "of the 2 found, 1 by the engine; 1 would be found without the lookup"
    );
}

// ---------------------------------------------------------------------------------------
// The module probe and the listing (module-file design, sections 2 and 8)

/// The probe of the module-file design, read from the repository.
fn module_probe_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/2026-11-module-files")
}

/// The files beside the module probe that are not the probe.
const NOT_THE_MODULE_PROBE: &[&str] = &[
    "README.md",
    "expected-module-refs.tsv",
    "oracle-on-probe.txt",
    "oracle.py",
];

/// Every module reference of `half`'s files, by [`module_references`] on `positions`,
/// the files parsed from `sources` (by path).
fn module_refs_of(
    half: &TreeDeps,
    sources: &BTreeMap<String, Vec<u8>>,
    positions: &Positions,
) -> Vec<ModuleRef> {
    let parsed = parsed_of(half, sources);
    let tree: Vec<TreeFile> = half
        .files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    module_references(&tree, positions, config().rules()).expect("unlimited")
}

/// A row of the listing (plan, "The listing"): one module reference.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListingRow {
    path: String,
    /// From 1.
    line: usize,
    /// Bytes from the start of the line, from 0; the end exclusive.
    column: usize,
    end_column: usize,
    name: String,
    /// `-` for none.
    file: String,
}

impl ListingRow {
    /// The row of `r`, whose file's bytes are `source`. Lines end at `\n`: a `\r`
    /// before it belongs to the line, and a byte-order mark is on line 1.
    fn of(r: &ModuleRef, source: &[u8]) -> ListingRow {
        let before = &source[..r.range.start];
        let line_start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        ListingRow {
            path: r.path.clone(),
            line: before.iter().filter(|&&b| b == b'\n').count() + 1,
            column: r.range.start - line_start,
            end_column: r.range.end - line_start,
            name: r.name.clone(),
            file: r.file.clone().unwrap_or_else(|| "-".to_string()),
        }
    }

    /// A line of a listing file, without its newline.
    fn parse(line: &str) -> ListingRow {
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 6, "not a row of a listing: {line:?}");
        let n = |s: &str| -> usize {
            s.parse()
                .unwrap_or_else(|_| panic!("not a number in {line:?}"))
        };
        ListingRow {
            path: cols[0].to_string(),
            line: n(cols[1]),
            column: n(cols[2]),
            end_column: n(cols[3]),
            name: cols[4].to_string(),
            file: cols[5].to_string(),
        }
    }

    fn tsv(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            self.path, self.line, self.column, self.end_column, self.name, self.file
        )
    }

    /// Whether this row holds `expected`: the same path, line and start column, a range
    /// that covers the expected one, the same file, and the same name unless the
    /// expected one is `*`.
    fn holds(&self, expected: &ListingRow) -> bool {
        self.path == expected.path
            && self.line == expected.line
            && self.column == expected.column
            && self.end_column >= expected.end_column
            && self.file == expected.file
            && (expected.name == "*" || self.name == expected.name)
    }
}

/// The listing of `refs`, the files' bytes in `sources` (by path): sorted by path, line,
/// column.
fn listing(refs: &[ModuleRef], sources: &BTreeMap<String, Vec<u8>>) -> Vec<ListingRow> {
    let mut rows: Vec<ListingRow> = refs
        .iter()
        .map(|r| {
            let source = sources
                .get(&r.path)
                .expect("a module reference is in a file of the tree");
            ListingRow::of(r, source)
        })
        .collect();
    rows.sort_by(|a, b| {
        (&a.path, a.line, a.column, a.end_column, &a.name, &a.file).cmp(&(
            &b.path,
            b.line,
            b.column,
            b.end_column,
            &b.name,
            &b.file,
        ))
    });
    rows
}

/// Writes the listing of `refs` as `<prefix>-module-refs.tsv` into `dir`, replacing that
/// file and touching no other: how many rows.
fn write_module_refs(
    dir: &Path,
    prefix: &str,
    refs: &[ModuleRef],
    sources: &BTreeMap<String, Vec<u8>>,
) -> usize {
    let rows = listing(refs, sources);
    let text: String = rows.iter().map(ListingRow::tsv).collect();
    std::fs::write(dir.join(format!("{prefix}-module-refs.tsv")), text).unwrap();
    rows.len()
}

/// The directory the listings are written to: `LEYLINE_MODULES_OUT`, else
/// `target/deps-corpus/modules`.
fn modules_out() -> PathBuf {
    target_dir_from_env("LEYLINE_MODULES_OUT").unwrap_or_else(|| kept("modules"))
}

/// How many rows of `rows` have a file, and how many have none.
fn with_and_without_file(rows: &[ListingRow]) -> (usize, usize) {
    let none = rows.iter().filter(|r| r.file == "-").count();
    (rows.len() - none, none)
}

fn module_ref(path: &str, range: Range<usize>, name: &str, file: Option<&str>) -> ModuleRef {
    ModuleRef {
        path: path.to_string(),
        range,
        name: name.to_string(),
        file: file.map(str::to_string),
    }
}

/// A made-up file: a byte-order mark, a line with a two-byte character before the
/// name, and a line ending in CRLF before the last.
const MADE_UP_SOURCE: &[u8] =
    b"\xEF\xBB\xBFimport a\n# \xC3\xA9\nx = '\xC3\xA9'; import b.c\r\nimport d\n";

#[test]
fn a_row_counts_bytes_from_the_start_of_its_line() {
    let src = MADE_UP_SOURCE;
    let row = |range, name, file| ListingRow::of(&module_ref("m.py", range, name, file), src);
    // `a` on line 1, after the byte-order mark's three bytes and `import `.
    let a = row(10..11, "a", Some("a.py"));
    assert_eq!((a.line, a.column, a.end_column), (1, 10, 11));
    // `b.c` on line 3, at byte 34 of the file, after `x = '`, the two bytes of `é` and
    // `'; import `.
    let b = row(34..37, "b.c", None);
    assert_eq!((b.line, b.column, b.end_column), (3, 17, 20));
    assert_eq!(b.file, "-");
    // The line after a CRLF starts after its `\n`: `d` at byte 46.
    let d = row(46..47, "d", Some("d/__init__.py"));
    assert_eq!((d.line, d.column, d.end_column), (4, 7, 8));
    assert_eq!(d.tsv(), "m.py\t4\t7\t8\td\td/__init__.py\n");
    assert_eq!(ListingRow::parse(d.tsv().trim_end_matches('\n')), d);
}

#[test]
fn the_listing_is_written_sorted_by_path_line_and_column() {
    let sources = BTreeMap::from([
        ("m.py".to_string(), MADE_UP_SOURCE.to_vec()),
        ("a.py".to_string(), b"import m\n".to_vec()),
    ]);
    let refs = [
        module_ref("m.py", 46..47, "d", Some("d/__init__.py")),
        module_ref("m.py", 10..11, "a", Some("a.py")),
        module_ref("a.py", 7..8, "m", Some("m.py")),
    ];
    let dir = work("module-refs-unit");
    std::fs::write(dir.join("t-module-refs.tsv"), "old\n").unwrap();
    std::fs::write(dir.join("other.tsv"), "kept\n").unwrap();
    assert_eq!(write_module_refs(&dir, "t", &refs, &sources), 3);
    assert_eq!(
        std::fs::read_to_string(dir.join("t-module-refs.tsv")).unwrap(),
        "a.py\t1\t7\t8\tm\tm.py\nm.py\t1\t10\t11\ta\ta.py\nm.py\t4\t7\t8\td\td/__init__.py\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("other.tsv")).unwrap(),
        "kept\n"
    );
}

#[test]
fn an_expected_row_is_held_by_a_row_that_covers_it() {
    let expected = ListingRow::parse("p.py\t8\t4\t10\tcelery\t-");
    let longer = ListingRow::parse("p.py\t8\t4\t16\tcelery\t-");
    assert!(expected.holds(&expected));
    assert!(longer.holds(&expected));
    assert!(!expected.holds(&longer));
    assert!(!ListingRow::parse("p.py\t8\t5\t16\tcelery\t-").holds(&expected));
    assert!(!ListingRow::parse("p.py\t8\t4\t10\tcelery\tcelery.py").holds(&expected));
    assert!(!ListingRow::parse("p.py\t8\t4\t10\tjson\t-").holds(&expected));
    let any = ListingRow::parse("p.py\t8\t4\t10\t*\t-");
    assert!(ListingRow::parse("p.py\t8\t4\t10\tjson\t-").holds(&any));
}

/// The rows of `expected-module-refs.tsv`: the probe's module references, with their
/// right files, written by hand.
fn expected_module_refs() -> Vec<ListingRow> {
    let text = std::fs::read_to_string(module_probe_dir().join("expected-module-refs.tsv"))
        .expect("expected-module-refs.tsv");
    text.lines().map(ListingRow::parse).collect()
}

/// The module probe with the real indexer: every row of `expected-module-refs.tsv` is
/// held, with its file, and the graph's edges follow (module-file design, section 8).
/// Its listing is written as `probe-module-refs.tsv` beside the others, for the oracle.
#[test]
#[ignore]
fn the_module_probe_gives_every_row_its_file() {
    let _lock = heavy();
    let Some(found) = indexer("the_module_probe_gives_every_row_its_file") else {
        return;
    };
    let p = probe_repo(
        &module_probe_dir(),
        NOT_THE_MODULE_PROBE,
        "module-probe",
        &[],
        &found,
    );
    let refs = module_refs_of(&p.half, &p.files, &p.positions);
    let rows = listing(&refs, &p.files);
    for r in &rows {
        eprint!("{}", r.tsv());
    }
    let n = write_module_refs(&modules_out(), "probe", &refs, &p.files);
    let (with, without) = with_and_without_file(&rows);
    eprintln!(
        "the module probe: {n} module references ({with} with a file, {without} without), \
         its tree at {}",
        p.tree.display()
    );
    let mut missing = Vec::new();
    for e in expected_module_refs() {
        if !rows.iter().any(|r| r.holds(&e)) {
            let on_line: Vec<&ListingRow> = rows
                .iter()
                .filter(|r| r.path == e.path && r.line == e.line)
                .collect();
            let source = &p.files[&e.path];
            let names: Vec<String> = p
                .positions
                .files
                .iter()
                .filter(|f| f.path == e.path)
                .flat_map(|f| &f.names)
                .filter(|n| {
                    ListingRow::of(&module_ref(&e.path, n.range.clone(), "", None), source).line
                        == e.line
                })
                .map(|n| format!("{:?} {:?}", n.range, n.what))
                .collect();
            missing.push(format!(
                "{} is not held: on that line the listing has {on_line:?}, the index {names:?}",
                e.tsv().trim_end()
            ));
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));

    let g = &p.half.graph;
    let uses = |address: &str| -> BTreeSet<&str> {
        let id = g.id(address).unwrap_or_else(|| panic!("no {address}"));
        g.uses[id as usize]
            .iter()
            .map(|&d| g.defs[d as usize].address.as_str())
            .collect()
    };
    let rows: [(&str, &[&str], &[&str]); 4] = [
        (
            "proj/sub/user.py:t",
            &["proj/base.py", "proj/sub/base.py"],
            &["base.py"],
        ),
        ("proj/tasks.py:t", &[], &["proj/json.py", "proj/celery.py"]),
        (
            "proj/usekit.py:t",
            &["proj/kit/tool.py", "proj/logging.py"],
            &["proj/tool.py"],
        ),
        ("tools/run.py:t", &["tools/helper.py"], &[]),
    ];
    for (from, used, not_used) in rows {
        let has = uses(from);
        eprintln!("{from}: uses {has:?}");
        for to in used {
            assert!(has.contains(to), "{from} does not use {to}: uses {has:?}");
        }
        for to in not_used {
            assert!(!has.contains(to), "{from} uses {to}: uses {has:?}");
        }
    }
}

/// A package that imports its own module by its full name (`from one import utils`),
/// and a module of it that imports that name from the package, with the real indexer:
/// the index writes `one.utils` there, a path from no directory, and the package's own
/// import decides (module-file design, section 13 item 4).
#[test]
#[ignore]
fn a_package_importing_its_own_module_keeps_its_edge() {
    let _lock = heavy();
    let Some(found) = indexer("a_package_importing_its_own_module_keeps_its_edge") else {
        return;
    };
    let root = work("own-import-tree");
    for (path, text) in [
        ("one/__init__.py", "from one import utils\n"),
        ("one/utils.py", "def helper():\n    return 1\n"),
        (
            "one/a.py",
            "from . import utils\n\n\ndef f():\n    return utils.helper()\n",
        ),
    ] {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let p = probe_repo(&root, &[], "own-import", &[], &found);
    let refs = module_refs_of(&p.half, &p.files, &p.positions);
    let rows = listing(&refs, &p.files);
    for r in &rows {
        eprint!("{}", r.tsv());
    }
    let in_a: Vec<&ListingRow> = rows.iter().filter(|r| r.path == "one/a.py").collect();
    assert!(
        !in_a.is_empty(),
        "no module reference in one/a.py: {rows:?}"
    );
    for r in in_a {
        assert_eq!(r.file, "one/utils.py", "{r:?}");
    }
    let g = &p.half.graph;
    let f = g.id("one/a.py:f").expect("one/a.py:f");
    let uses: BTreeSet<&str> = g.uses[f as usize]
        .iter()
        .map(|&d| g.defs[d as usize].address.as_str())
        .collect();
    assert!(uses.contains("one/utils.py"), "one/a.py:f uses {uses:?}");
}

/// A plain export of httpx's source at the pinned commit, for the oracle: `git archive`
/// of the corpus clone into `dir`, emptied first.
fn export_httpx(dir: &Path) {
    if dir.exists() {
        std::fs::remove_dir_all(dir).unwrap();
    }
    std::fs::create_dir_all(dir).unwrap();
    let tar = dir.with_extension("tar");
    git(
        &corpus("httpx"),
        &[
            "archive",
            "--format=tar",
            "--output",
            tar.to_str().unwrap(),
            HTTPX_COMMIT,
        ],
    );
    let out = Command::new("tar")
        .arg("-xf")
        .arg(&tar)
        .arg("-C")
        .arg(dir)
        .output()
        .expect("run tar");
    assert!(
        out.status.success(),
        "tar failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_file(&tar).unwrap();
}

/// The listing of httpx at the pinned commit, `httpx-module-refs.tsv`, and beside it the
/// export of its source the oracle reads, `httpx-source/`.
#[test]
#[ignore]
fn list_module_references() {
    let _lock = heavy();
    let Some(found) = indexer("list_module_references") else {
        return;
    };
    let out = modules_out();
    let p = Pinned::new(&found);
    let refs = module_refs_of(&p.half, &p.py, &p.positions);
    let n = write_module_refs(&out, "httpx", &refs, &p.py);
    let (with, without) = with_and_without_file(&listing(&refs, &p.py));
    export_httpx(&out.join("httpx-source"));
    eprintln!(
        "wrote {n} module references ({with} with a file, {without} without) and the source \
         to {}",
        out.display()
    );
}

// ---------------------------------------------------------------------------------------
// The indexer on httpx

#[test]
#[ignore]
fn httpx_indexes_and_has_edges() {
    let _lock = heavy();
    let Some(found) = indexer("httpx_indexes_and_has_edges") else {
        return;
    };
    let p = Pinned::new(&found);
    let c = Counts::of(&p.half.graph);
    eprintln!("httpx at {HTTPX_COMMIT}: {}", c.line());
    assert!(c.edges > 1_000, "only {} edges", c.edges);
    assert!(
        u64::from(c.off_leaf) * 100 < c.names,
        "off_leaf {} is not below 1 percent of {} names",
        c.off_leaf,
        c.names
    );
}

#[test]
#[ignore]
fn httpx_two_export_paths_agree() {
    let _lock = heavy();
    let Some(found) = indexer("httpx_two_export_paths_agree") else {
        return;
    };
    let repo_dir = corpus("httpx");
    let repo = Repo::discover(&repo_dir).unwrap();
    let commit = repo.resolve(HTTPX_COMMIT).unwrap();
    let a = work("paths/a");
    let b = work("paths/a-longer-directory/b");
    let half_a = half(&repo, &a, &commit, None);
    half(&repo, &b, &commit, None);
    assert!(
        stored(&repo, &a, &commit, &found) == stored(&repo, &b, &commit, &found),
        "the stored positions differ between the two export paths"
    );
    let mut addresses: Vec<&str> = half_a
        .graph
        .defs
        .iter()
        .map(|d| d.address.as_str())
        .collect();
    addresses.sort();
    for i in 0..SHOWN {
        let address = addresses[i * addresses.len() / SHOWN];
        let args = ["show", address, "--at", HTTPX_COMMIT, "--deps", "--json"];
        let shown_a = mj(&repo_dir, &a.join("s.db"), &args);
        let shown_b = mj(&repo_dir, &b.join("s.db"), &args);
        assert!(shown_a == shown_b, "show {address} differs");
        let v: Value = serde_json::from_slice(&shown_a).unwrap();
        assert!(v["meaning"].is_string(), "{address} has no meaning: {v}");
    }
}

/// [`SHOWN`] test functions of httpx at the pinned commit whose text contains `httpx.`:
/// definitions whose names resolve through the package. The first two in address order
/// from each of the first ten test files, in path order, that hold two such functions, so
/// that the comparison spans files.
fn httpx_test_functions(repo_dir: &Path) -> Vec<String> {
    const FILES: usize = 10;
    const PER_FILE: usize = SHOWN / FILES;
    let repo = Repo::discover(repo_dir).unwrap();
    let commit = repo.resolve(HTTPX_COMMIT).unwrap();
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in repo.files_at(&commit, &IgnoreSet::empty()).unwrap().files {
        if !(f.path.starts_with("tests/") && f.path.ends_with(".py")) {
            continue;
        }
        let source = repo.read_blob(&f.blob).unwrap();
        let parsed = parse_file(python_ready(), &source, Budget::unlimited()).expect("unlimited");
        let defs = &parsed.defs().defs;
        for (i, def) in defs.iter().enumerate() {
            let text = &source[def.start_byte as usize..def.end_byte as usize];
            let uses_httpx = text.windows(6).any(|w| w == b"httpx.");
            if def.kind == "function" && own_name(defs, i).starts_with("test") && uses_httpx {
                by_file
                    .entry(f.path.clone())
                    .or_default()
                    .push(sorcerer_leyline_lang::address(&f.path, &def.name));
            }
        }
    }
    let found: Vec<String> = by_file
        .into_values()
        .filter(|addresses| addresses.len() >= PER_FILE)
        .take(FILES)
        .flat_map(|mut addresses| {
            addresses.sort();
            addresses.truncate(PER_FILE);
            addresses
        })
        .collect();
    assert_eq!(found.len(), SHOWN, "too few test files");
    found
}

/// `show <address> --at <pinned> --deps --json` for each address, from the default store
/// of `repo_dir`, each checked to have its dependency half.
fn shown_from_the_default_store(repo_dir: &Path, addresses: &[String]) -> Vec<Vec<u8>> {
    addresses
        .iter()
        .map(|address| {
            let args = ["show", address, "--at", HTTPX_COMMIT, "--deps", "--json"];
            let shown = mj_default(repo_dir, &args);
            let v: Value = serde_json::from_slice(&shown).unwrap();
            assert_eq!(v["dependency_half"]["status"], "ok", "{address}: {v}");
            shown
        })
        .collect()
}

/// The default store is inside the clone's git directory, so the directories above the
/// export include the working tree, which holds the project's own configuration: the
/// indexer must not find it (design 8.2, the engine writes the indexer's configuration).
#[test]
#[ignore]
fn the_result_does_not_depend_on_where_the_store_is() {
    let _lock = heavy();
    let Some(_) = indexer("the_result_does_not_depend_on_where_the_store_is") else {
        return;
    };
    let dir = work("store-place");
    let clone = clone_httpx(&dir, false);
    assert!(clone.join("pyproject.toml").is_file());
    let elsewhere = dir.join("elsewhere").join("s.db");
    let addresses = httpx_test_functions(&clone);
    let from_default = shown_from_the_default_store(&clone, &addresses);
    assert!(
        clone.join(".git").join("leyline").is_dir(),
        "the default store is not in the clone's git directory"
    );
    for (address, default) in addresses.iter().zip(&from_default) {
        let args = ["show", address, "--at", HTTPX_COMMIT, "--deps", "--json"];
        let given = mj(&clone, &elsewhere, &args);
        assert!(
            *default == given,
            "show {address} differs between the default store and another:\n{}\n{}",
            String::from_utf8_lossy(default),
            String::from_utf8_lossy(&given)
        );
    }
    let args = ["diff", RELEASE_FROM, RELEASE_TO, "--json"];
    let default = mj_default(&clone, &args);
    let given = mj(&clone, &elsewhere, &args);
    let v: Value = serde_json::from_slice(&default).unwrap();
    assert_ok(&v["dependency_half"]["languages"]);
    let total = |bytes: &[u8]| {
        let v: Value = serde_json::from_slice(bytes).unwrap();
        v["through_dependency"]["total"].clone()
    };
    assert!(
        default == given,
        "the release diff differs between the default store ({} through a dependency) and \
         another ({})",
        total(&default),
        total(&given)
    );
}

/// What the dependency half says of a commit does not depend on what is checked out:
/// with the default store, a working tree changed without a commit changes nothing.
#[test]
#[ignore]
fn the_working_tree_is_not_read() {
    let _lock = heavy();
    let Some(_) = indexer("the_working_tree_is_not_read") else {
        return;
    };
    let dir = work("working-tree");
    let clone = clone_httpx(&dir, false);
    let addresses = httpx_test_functions(&clone);
    let before = shown_from_the_default_store(&clone, &addresses);

    // A new function, and a method the tests call renamed, in the working tree only.
    let models = clone.join("httpx").join("_models.py");
    let text = std::fs::read_to_string(&models).unwrap();
    let renamed_from = "    def json(self, ";
    assert_eq!(text.matches(renamed_from).count(), 1);
    let text = text.replace(renamed_from, "    def json_renamed(self, ")
        + "\n\ndef added_in_the_working_tree() -> int:\n    return 1\n";
    std::fs::write(&models, text).unwrap();
    assert!(!git(&clone, &["status", "--porcelain"]).is_empty());
    std::fs::remove_dir_all(clone.join(".git").join("leyline")).unwrap();

    let after = shown_from_the_default_store(&clone, &addresses);
    for ((address, before), after) in addresses.iter().zip(&before).zip(&after) {
        assert!(
            before == after,
            "show {address} changed with the working tree:\n{}\n{}",
            String::from_utf8_lossy(before),
            String::from_utf8_lossy(after)
        );
    }
}

/// The ranges of `name` in `source` as a whole word.
fn word_occurrences(source: &[u8], name: &str) -> Vec<Range<usize>> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
    let n = name.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n.len() <= source.len() {
        if &source[i..i + n.len()] == n
            && (i == 0 || !word(source[i - 1]))
            && source.get(i + n.len()).is_none_or(|&b| !word(b))
        {
            out.push(i..i + n.len());
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

/// The ranges of the decimal integer literals of Python source, outside strings and
/// comments. Enough for httpx: strings are skipped whole, f-strings included.
fn integer_literals(src: &[u8]) -> Vec<Range<usize>> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
    let mut out = Vec::new();
    let mut i = 0;
    while i < src.len() {
        let b = src[i];
        if b == b'#' {
            while i < src.len() && src[i] != b'\n' {
                i += 1;
            }
        } else if b == b'\'' || b == b'"' {
            let triple = src[i..].starts_with(&[b, b, b]);
            i += if triple { 3 } else { 1 };
            while i < src.len() {
                if src[i] == b'\\' {
                    i += 2;
                } else if triple && src[i..].starts_with(&[b, b, b]) {
                    i += 3;
                    break;
                } else if !triple && (src[i] == b || src[i] == b'\n') {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
        } else if b.is_ascii_digit()
            || (b == b'.' && src.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let start = i;
            let after_dot = i > 0 && src[i - 1] == b'.';
            while i < src.len() && (src[i].is_ascii_digit() || src[i] == b'_') {
                i += 1;
            }
            let plain = !after_dot && src.get(i).is_none_or(|&c| !word(c) && c != b'.');
            // Whatever else the number holds: a fraction, an exponent, a base, a suffix.
            while i < src.len()
                && (word(src[i])
                    || src[i] == b'.'
                    || ((src[i] == b'+' || src[i] == b'-') && matches!(src[i - 1], b'e' | b'E')))
            {
                i += 1;
            }
            if plain && b != b'.' {
                out.push(start..i);
            }
        } else if word(b) {
            while i < src.len() && word(src[i]) {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

#[test]
fn whole_words_only_are_occurrences() {
    let src = b"send_all(x); resend_all; send_all_x; a.send_all\nsend_all";
    let starts: Vec<usize> = word_occurrences(src, "send_all")
        .iter()
        .map(|r| r.start)
        .collect();
    assert_eq!(starts, [0, 39, 48]);
}

#[test]
fn integer_literals_skip_strings_comments_and_other_numbers() {
    let src = "x = 10  # 11\ny = \"12\" + '''13\n14''' + f\"{15}\" + b'\\'16'\n\
               z = 1.5 + 0x10 + 2e-3 + 3j + .4 + v2 + 1_000\nw = t[0]\n";
    let found: Vec<&str> = integer_literals(src.as_bytes())
        .into_iter()
        .map(|r| &src[r])
        .collect();
    assert_eq!(found, ["10", "1_000", "0"]);
}

/// `text` with `edits` (ranges, sorted and disjoint) replaced.
fn replaced(text: &[u8], edits: &[(Range<usize>, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    for (range, with) in edits {
        out.extend_from_slice(&text[at..range.start]);
        out.extend_from_slice(with);
        at = range.end;
    }
    out.extend_from_slice(&text[at..]);
    out
}

/// The addresses under `through_dependency` in a diff's JSON, causes and unattributed.
fn affected(v: &Value) -> BTreeSet<String> {
    let t = &v["through_dependency"];
    let mut out = BTreeSet::new();
    for c in t["causes"].as_array().unwrap() {
        for d in c["definitions"].as_array().unwrap() {
            out.insert(d["address"].as_str().unwrap().to_string());
        }
    }
    for d in t["unattributed"].as_array().unwrap() {
        out.insert(d["address"].as_str().unwrap().to_string());
    }
    out
}

fn changed(v: &Value) -> BTreeSet<String> {
    v["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["address"].as_str().unwrap().to_string())
        .collect()
}

/// A function to rename: its own name and every occurrence of it, by path.
struct Rename {
    def: DefId,
    name: String,
    sites: BTreeMap<String, Vec<Range<usize>>>,
    /// How many of the occurrences are outside the function's own text: its users'.
    outside: usize,
}

/// The first [`PROPERTY_CASES`] functions, in address order, whose own name is at least
/// 8 characters and every word-bounded occurrence of which in the tree's `.py` files the
/// index resolves to them (their own name included).
fn renamable(p: &Pinned) -> Vec<Rename> {
    let parsed = p.parsed();
    let names_at: BTreeMap<&str, BTreeMap<(usize, usize), &What>> = p
        .positions
        .files
        .iter()
        .map(|f| {
            let names = f
                .names
                .iter()
                .map(|n| ((n.range.start, n.range.end), &n.what))
                .collect();
            (f.path.as_str(), names)
        })
        .collect();
    let mut out = Vec::new();
    for d in p.by_address() {
        let def = &p.half.graph.defs[d as usize];
        let file = &parsed[def.file as usize];
        let defs = &file.defs().defs;
        let index = def.index as usize;
        let name = own_name(defs, index);
        if defs[index].kind != "function"
            || name.len() < 8
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let own = file.own_name_ranges(index).unwrap_or_default();
        let path = p.path(d);
        let resolved = |at: &str, r: &Range<usize>| {
            if at == path && own.contains(r) {
                return true;
            }
            match names_at.get(at).and_then(|n| n.get(&(r.start, r.end))) {
                Some(What::Defined(places)) => places
                    .iter()
                    .any(|pl| pl.path == path && own.contains(&pl.range)),
                _ => false,
            }
        };
        let mut sites = BTreeMap::new();
        let mut all_resolved = true;
        for (at, source) in &p.py {
            let found = word_occurrences(source, name);
            if found.iter().any(|r| !resolved(at, r)) {
                all_resolved = false;
                break;
            }
            if !found.is_empty() {
                sites.insert(at.clone(), found);
            }
        }
        if all_resolved {
            let own_text = defs[index].start_byte as usize..defs[index].end_byte as usize;
            let outside = sites
                .iter()
                .flat_map(|(at, ranges)| ranges.iter().map(move |r| (at, r)))
                .filter(|(at, r)| *at != path || !own_text.contains(&r.start))
                .count();
            out.push(Rename {
                def: d,
                name: name.to_string(),
                sites,
                outside,
            });
            if out.len() == PROPERTY_CASES {
                break;
            }
        }
    }
    out
}

#[test]
#[ignore]
fn httpx_rename_changes_no_meaning() {
    let _lock = heavy();
    let Some(found) = indexer("httpx_rename_changes_no_meaning") else {
        return;
    };
    let p = Pinned::new(&found);
    let cases = renamable(&p);
    assert_eq!(cases.len(), PROPERTY_CASES, "too few functions to rename");
    let dir = work("rename");
    let clone = clone_httpx(&dir, false);
    let store = dir.join("s.db");
    for Rename {
        def: d,
        name,
        sites,
        outside,
    } in &cases
    {
        git(&clone, &["checkout", "--quiet", "--detach", HTTPX_COMMIT]);
        let new_name = format!("{name}_renamed").into_bytes();
        for (path, ranges) in sites {
            let edits: Vec<(Range<usize>, Vec<u8>)> = ranges
                .iter()
                .map(|r| (r.clone(), new_name.clone()))
                .collect();
            std::fs::write(clone.join(path), replaced(&p.py[path], &edits)).unwrap();
        }
        let renamed = commit_all(&clone, &format!("rename {name}"));
        let v = mj_json(&clone, &store, &["diff", HTTPX_COMMIT, &renamed, "--json"]);
        assert_ok(&v["dependency_half"]["languages"]);
        let total = v["through_dependency"]["total"].as_u64().unwrap();
        let occurrences: usize = sites.values().map(Vec::len).sum();
        eprintln!(
            "renamed {} ({occurrences} occurrences in {} files): {} moved, {} with references updated, through a dependency {total}",
            p.address(*d),
            sites.len(),
            v["moved"].as_array().unwrap().len(),
            v["references_updated"].as_array().unwrap().len()
        );
        // The diff saw the rename: the function moved to its new name, its users had
        // their references updated, and nothing else is listed.
        let old = p.address(*d);
        let new = format!("{}{name}_renamed", old.strip_suffix(name.as_str()).unwrap());
        assert!(
            v["moved"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m["from"] == old && m["to"] == new.as_str()),
            "renaming {old}: no move to {new} in {}",
            v["moved"]
        );
        if *outside > 0 {
            assert!(
                !v["references_updated"].as_array().unwrap().is_empty(),
                "renaming {old}: {outside} uses, and no references updated"
            );
        }
        for list in ["added", "removed", "changed"] {
            assert_eq!(v[list], serde_json::json!([]), "renaming {old}: {list}");
        }
        assert_eq!(
            total,
            0,
            "renaming {} lists {}",
            p.address(*d),
            v["through_dependency"]
        );
    }
}

/// The definitions whose `meaning` an edit of `edited` changes, by a plain worklist over
/// `used_by`: X is reached when there is a path X -> ... -> `edited` along what each
/// refers to in which no edge goes into a module, except into `edited` itself. A module
/// whose own code refers to a reached definition is reached, but its users are not
/// reached through it: a reference to a module carries no `meaning` (design 8.5).
fn reach(
    used_by: &[Vec<DefId>],
    is_module: &dyn Fn(DefId) -> bool,
    edited: DefId,
) -> BTreeSet<DefId> {
    let mut reached: BTreeSet<DefId> = BTreeSet::new();
    let mut work_list = vec![edited];
    while let Some(at) = work_list.pop() {
        for &u in &used_by[at as usize] {
            if reached.insert(u) && !is_module(u) {
                work_list.push(u);
            }
        }
    }
    reached
}

#[test]
fn a_module_is_reached_but_its_users_are_not_through_it() {
    // 0 is edited; 1 is a module whose code uses it; 2 mentions the module.
    let used_by = vec![vec![1], vec![2], vec![]];
    let reached = reach(&used_by, &|d| d == 1, 0);
    assert_eq!(reached, BTreeSet::from([1]));
    // An edited module's own users are reached.
    assert_eq!(reach(&used_by, &|d| d == 1, 1), BTreeSet::from([2]));
}

/// A package in which a function is used by a module, and that module by a function of
/// another module, with the real indexer: an edit of the function lists the module it
/// is used by under `through_dependency`, and not the module's user. Reach stops at a
/// module (design 8.5); httpx at the pinned commit has no such case.
#[test]
#[ignore]
fn an_edit_reaches_a_module_but_not_its_users() {
    let _lock = heavy();
    let Some(found) = indexer("an_edit_reaches_a_module_but_not_its_users") else {
        return;
    };
    let root = work("module-reach-tree");
    for (path, text) in [
        ("one/__init__.py", ""),
        ("one/a.py", "def f():\n    return 1\n"),
        ("one/b.py", "from one.a import f\n\nf()\n"),
        (
            "one/c.py",
            "from one import b\n\n\ndef g():\n    return b\n",
        ),
    ] {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let p = probe_repo(&root, &[], "module-reach", &[], &found);
    let g = &p.half.graph;
    let is_module = |d: DefId| g.defs[d as usize].index == 0;
    let address = |d: DefId| g.defs[d as usize].address.clone();
    let f = g.id("one/a.py:f").expect("one/a.py:f");
    let b = g.id("one/b.py").expect("one/b.py");
    let c_g = g.id("one/c.py:g").expect("one/c.py:g");
    let users_of = |d: DefId| -> BTreeSet<String> {
        g.used_by[d as usize].iter().map(|&u| address(u)).collect()
    };
    assert!(
        is_module(b) && g.used_by[f as usize].contains(&b),
        "one/a.py:f is not used by the module one/b.py: used by {:?}",
        users_of(f)
    );
    assert!(
        g.used_by[b as usize].contains(&c_g),
        "one/c.py:g is not among the users of one/b.py: {:?}",
        users_of(b)
    );
    let reached = reach(&g.used_by, &is_module, f);
    assert_eq!(
        reached,
        BTreeSet::from([b]),
        "reach of one/a.py:f stopping at modules: {:?}",
        reached.iter().map(|&d| address(d)).collect::<Vec<_>>()
    );
    let beyond = reach(&g.used_by, &|_| false, f);
    assert!(
        beyond.contains(&c_g),
        "without stopping at modules, one/a.py:f reaches only {:?}",
        beyond.iter().map(|&d| address(d)).collect::<Vec<_>>()
    );
    let dir = p.tree.parent().unwrap().to_path_buf();
    let store = dir.join("s.db");
    let before = git(&p.tree, &["rev-parse", "HEAD"]);
    std::fs::write(p.tree.join("one/a.py"), "def f():\n    return 2\n").unwrap();
    let after = commit_all(&p.tree, "edit one/a.py:f");
    let v = mj_json(&p.tree, &store, &["diff", &before, &after, "--json"]);
    assert_ok(&v["dependency_half"]["languages"]);
    assert_eq!(
        changed(&v),
        BTreeSet::from(["one/a.py:f".to_string()]),
        "changed: {}",
        v["changed"]
    );
    assert_eq!(
        affected(&v),
        BTreeSet::from(["one/b.py".to_string()]),
        "through a dependency: {}",
        v["through_dependency"]
    );
}

#[test]
#[ignore]
fn httpx_edit_changes_exactly_its_reach() {
    let _lock = heavy();
    let Some(found) = indexer("httpx_edit_changes_exactly_its_reach") else {
        return;
    };
    let p = Pinned::new(&found);
    let g = &p.half.graph;
    let parsed = p.parsed();
    let is_module = |d: DefId| g.defs[d as usize].index == 0;
    // Each function with an integer literal of its own and a user, in address order,
    // with that literal.
    let editable: Vec<(DefId, Range<usize>)> = p
        .by_address()
        .into_iter()
        .filter_map(|d| {
            let def = &g.defs[d as usize];
            let file = &parsed[def.file as usize];
            let index = def.index as usize;
            let one = &file.defs().defs[index];
            if one.kind != "function" || !g.used_by[d as usize].iter().any(|&u| u != d) {
                return None;
            }
            let range = one.start_byte as usize..one.end_byte as usize;
            integer_literals(file.source())
                .into_iter()
                .find(|l| range.contains(&l.start) && file.owner_of(l.start) == Some(index))
                .map(|l| (d, l))
        })
        .collect();
    // The first five; then, if there is one, the first used by a module that is itself
    // used, where the module's users are not reached through it. httpx at the pinned
    // commit has none: its one module-level user was the name of a fallback definition
    // (`def main()` under `except ImportError:`), which is a definition of its own.
    // `an_edit_reaches_a_module_but_not_its_users` plants the case.
    let mut cases: Vec<(DefId, Range<usize>)> =
        editable.iter().take(PROPERTY_CASES).cloned().collect();
    assert_eq!(cases.len(), PROPERTY_CASES, "too few functions to edit");
    let through_module = editable
        .iter()
        .find(|(d, _)| {
            g.used_by[*d as usize]
                .iter()
                .any(|&m| is_module(m) && g.used_by[m as usize].iter().any(|&u| u != m))
        })
        .cloned();
    if let Some(through_module) = through_module
        && !cases.contains(&through_module)
    {
        cases.push(through_module);
    }
    let dir = work("edit");
    let clone = clone_httpx(&dir, false);
    let store = dir.join("s.db");
    for (d, literal) in &cases {
        git(&clone, &["checkout", "--quiet", "--detach", HTTPX_COMMIT]);
        let path = p.path(*d);
        let source = &p.py[path];
        let text = std::str::from_utf8(&source[literal.clone()]).unwrap();
        let value: u128 = text.replace('_', "").parse().unwrap();
        let edit = (literal.clone(), (value + 1).to_string().into_bytes());
        std::fs::write(clone.join(path), replaced(source, &[edit])).unwrap();
        let edited = commit_all(&clone, &format!("edit {}", p.address(*d)));
        let v = mj_json(&clone, &store, &["diff", HTTPX_COMMIT, &edited, "--json"]);
        assert_ok(&v["dependency_half"]["languages"]);
        let changed = changed(&v);
        assert!(
            changed.contains(p.address(*d)),
            "{} is not listed as changed: {changed:?}",
            p.address(*d)
        );
        let reached = reach(&g.used_by, &is_module, *d);
        let through_modules = reach(&g.used_by, &|_| false, *d).len() - reached.len();
        let expected: BTreeSet<String> = reached
            .iter()
            .map(|&r| p.address(r).to_string())
            .filter(|a| !changed.contains(a))
            .collect();
        assert!(
            !expected.is_empty(),
            "{} has a user, so something reaches it",
            p.address(*d)
        );
        let actual = affected(&v);
        eprintln!(
            "edited {} ({text} -> {}): {} changed, reach {}, through a dependency {}; \
             {through_modules} more only through a module",
            p.address(*d),
            value + 1,
            changed.len(),
            expected.len(),
            actual.len()
        );
        assert!(
            actual == expected,
            "editing {}: listed but not reached {:?}; reached but not listed {:?}",
            p.address(*d),
            actual.difference(&expected).collect::<Vec<_>>(),
            expected.difference(&actual).collect::<Vec<_>>()
        );
    }
}

#[test]
#[ignore]
fn httpx_formatting_changes_no_meaning() {
    let _lock = heavy();
    let Some(_) = indexer("httpx_formatting_changes_no_meaning") else {
        return;
    };
    if !ruff("httpx_formatting_changes_no_meaning") {
        return;
    }
    let dir = work("formatting");
    let clone = clone_httpx(&dir, false);
    let out = Command::new("ruff")
        .args([
            "format",
            "--quiet",
            "--no-cache",
            "--line-length",
            "60",
            ".",
        ])
        .current_dir(&clone)
        .output()
        .expect("run ruff");
    assert!(
        out.status.success(),
        "ruff format failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let formatted = commit_all(&clone, "ruff format --line-length 60");
    let v = mj_json(
        &clone,
        &dir.join("s.db"),
        &["diff", HTTPX_COMMIT, &formatted, "--json"],
    );
    assert_ok(&v["dependency_half"]["languages"]);
    let reformatted = v["formatting_only_files"].as_u64().unwrap();
    assert!(reformatted > 0, "the formatter changed no file");
    let changed = changed(&v);
    let t = &v["through_dependency"];
    let causes: Vec<&str> = t["causes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cause"].as_str().unwrap())
        .collect();
    eprintln!(
        "formatted: {} files formatting only, {} changed (the formatter's known differences), through a dependency {} under {} causes",
        v["formatting_only_files"],
        changed.len(),
        t["total"],
        causes.len()
    );
    assert_eq!(
        t["unattributed"],
        serde_json::json!([]),
        "unattributed: {t}"
    );
    // On httpx at the pinned commit this formatting changes no definition's shape, so
    // `changed` is empty and this loop never runs: what the test shows there is that
    // every byte offset moved and no `meaning` did (the branch below).
    for c in &causes {
        assert!(changed.contains(*c), "the cause {c} is not in changed");
    }
    if changed.is_empty() {
        assert_eq!(t["total"], 0);
    }
}

/// The lines of the demonstration's pinned file.
fn demonstration_lines(v: &Value) -> Vec<String> {
    let t = &v["through_dependency"];
    let causes = t["causes"].as_array().unwrap();
    let mut lines = vec![
        format!("total {}", t["total"]),
        format!("causes {}", causes.len()),
        format!(
            "unattributed {}",
            t["unattributed"].as_array().unwrap().len()
        ),
    ];
    for c in causes.iter().take(10) {
        lines.push(format!(
            "cause {} affected {} direct {}",
            c["cause"].as_str().unwrap(),
            c["affected"],
            c["direct"]
        ));
    }
    lines
}

const DEMONSTRATION_HEADER: &str = "\
# `leyline diff 0.27.0 0.28.1 --json` on httpx with scip-python 0.6.8 (design section
# 10, the demonstration): the total changed through a dependency, the number of causes,
# the unattributed count, and the first ten causes with their two counts.
# Regenerate with LEYLINE_BLESS=1; see crates/leyline-cli/tests/deps_corpus.rs.
";

#[test]
#[ignore]
fn httpx_release_diff_shows_causes() {
    let _lock = heavy();
    let Some(_) = indexer("httpx_release_diff_shows_causes") else {
        return;
    };
    let dir = work("release");
    let bare = clone_httpx(&dir, true);
    let v = mj_json(
        &bare,
        &dir.join("s.db"),
        &["diff", RELEASE_FROM, RELEASE_TO, "--json"],
    );
    assert_ok(&v["dependency_half"]["languages"]);
    let lists = [
        "added",
        "removed",
        "changed",
        "reordered",
        "moved",
        "references_updated",
    ];
    let counts: Vec<String> = lists
        .iter()
        .map(|l| format!("{l} {}", v[l].as_array().unwrap().len()))
        .collect();
    eprintln!(
        "diff {RELEASE_FROM} {RELEASE_TO}: {}, formatting_only_files {}",
        counts.join(", "),
        v["formatting_only_files"]
    );
    let lines = demonstration_lines(&v);
    for l in &lines {
        eprintln!("  {l}");
    }
    let unattributed = v["through_dependency"]["unattributed"].as_array().unwrap();
    eprintln!(
        "  unattributed with a name resolved differently: {} of {}",
        unattributed
            .iter()
            .filter(|u| u["resolves_differently"] == true)
            .count(),
        unattributed.len()
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/corpus-expected/httpx-through-dependency.txt");
    let text = format!("{DEMONSTRATION_HEADER}{}\n", lines.join("\n"));
    if blessing() {
        std::fs::write(&path, &text).unwrap();
        eprintln!("wrote {}", path.display());
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let expected: Vec<&str> = expected
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    assert_eq!(
        lines, expected,
        "the demonstration's counts changed (LEYLINE_BLESS=1 rewrites them)"
    );
}

#[test]
#[ignore]
fn list_edge_sample() {
    let _lock = heavy();
    let Some(found) = indexer("list_edge_sample") else {
        return;
    };
    let out = target_dir_from_env("LEYLINE_EDGES_OUT").unwrap_or_else(|| kept("edges"));
    let p = Pinned::new(&found);
    let n = write_edges(&out, "httpx", &edges(&p.half.graph), SAMPLE_SEED);
    eprintln!(
        "wrote {n} edges and a sample of {} to {}",
        SAMPLE_SIZE.min(n),
        out.display()
    );
}

#[test]
#[ignore]
fn list_lookup_edge_sample() {
    let _lock = heavy();
    let Some(found) = indexer("list_lookup_edge_sample") else {
        return;
    };
    let out = target_dir_from_env("LEYLINE_EDGES_OUT").unwrap_or_else(|| kept("edges"));
    let p = Pinned::new(&found);
    let n = write_edges(
        &out,
        "httpx-lookup",
        &lookup_edges(&p.half.graph),
        LOOKUP_SAMPLE_SEED,
    );
    eprintln!(
        "wrote {n} lookup-only edges and a sample of {} to {}",
        SAMPLE_SIZE.min(n),
        out.display()
    );
}

#[test]
#[ignore]
fn second_project_report() {
    let (Some(project), Some(commit)) = (
        std::env::var_os("LEYLINE_SECOND_PROJECT"),
        std::env::var("LEYLINE_SECOND_COMMIT").ok(),
    ) else {
        eprintln!(
            "second_project_report: LEYLINE_SECOND_PROJECT and LEYLINE_SECOND_COMMIT are not both set"
        );
        return;
    };
    let _lock = heavy();
    let Some(found) = indexer("second_project_report") else {
        return;
    };
    let out = target_dir_from_env("LEYLINE_EDGES_OUT").expect(
        "LEYLINE_EDGES_OUT: a directory under target/ for the second project's store and outputs",
    );
    let store = out.join("second-store");
    std::fs::create_dir_all(&store).unwrap();
    // No message below may name that project's path, a commit, an address or a fact's
    // text: every failure is a fixed sentence.
    let repo = Repo::discover(Path::new(&project))
        .unwrap_or_else(|_| panic!("the second project is not a git repository"));
    let commit = repo
        .resolve(&commit)
        .unwrap_or_else(|_| panic!("the second commit does not resolve"));
    let tree = repo
        .tree_id(&commit)
        .unwrap_or_else(|_| panic!("the second commit's tree cannot be read"));
    let key = key_of_tree(tree, &found);
    let cached = SqliteDepsStore::open(&deps_path(&store))
        .ok()
        .and_then(|deps| deps.positions(&key).ok())
        .unwrap_or_else(|| panic!("the second project's dependency file cannot be read"))
        .is_some();
    let t = Instant::now();
    let h = match try_half(&repo, &store, &commit, None) {
        Ok(Ok(h)) => h,
        Ok(Err(why)) => panic!(
            "the second project's dependency half is not ok: {}",
            why.status()
        ),
        Err(_) => panic!("the second project cannot be read"),
    };
    let took = t.elapsed();
    let c = Counts::of(&h.graph);
    eprintln!(
        "the second project: {}; {} in {took:.2?}",
        c.line(),
        if cached {
            "read from the store"
        } else {
            "indexed and derived"
        }
    );
    let n = write_edges(&out, "second", &edges(&h.graph), SAMPLE_SEED);
    eprintln!("the second project: wrote {n} edges and a sample");
    let n = write_edges(
        &out,
        "second-lookup",
        &lookup_edges(&h.graph),
        LOOKUP_SAMPLE_SEED,
    );
    eprintln!("the second project: wrote {n} lookup-only edges and a sample");
    let positions = SqliteDepsStore::open(&deps_path(&store))
        .ok()
        .and_then(|deps| deps.positions(&key).ok().flatten())
        .and_then(|bytes| stored_positions(&bytes).ok())
        .unwrap_or_else(|| panic!("the second project's positions cannot be read"));
    let sources: BTreeMap<String, Vec<u8>> = h
        .files
        .iter()
        .map(|(path, blob)| {
            let bytes = repo
                .read_blob(blob)
                .unwrap_or_else(|_| panic!("a file of the second project cannot be read"));
            (path.clone(), bytes)
        })
        .collect();
    let refs = module_refs_of(&h, &sources, &positions);
    let n = write_module_refs(&out, "second", &refs, &sources);
    eprintln!("the second project: wrote {n} module references");
    // The second project's facts are optional, and never committed: read only from the
    // directory `LEYLINE_DEPS_FACTS_DIR` names, when they are there.
    const NAME: &str = "second-dependency-facts.toml";
    let facts_path = std::env::var_os("LEYLINE_DEPS_FACTS_DIR")
        .map(|dir| PathBuf::from(dir).join(NAME))
        .filter(|path| path.exists());
    if let Some(path) = facts_path {
        check_hash(&path, NAME, &committed_sums("dependency-facts.sha256"));
        let facts = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| toml::from_str::<FactFile>(&text).ok())
            .unwrap_or_else(|| panic!("{NAME} is not a fact file"))
            .fact;
        // Counts only: no address of that project is printed.
        eprintln!(
            "the second project's facts: {}",
            share_line(&facts_found(&h.graph, &facts))
        );
    }
}

/// A duration in milliseconds, for the timings.
fn ms(d: Duration) -> String {
    format!("{:.0} ms", d.as_secs_f64() * 1000.0)
}

#[test]
#[ignore]
fn report_dependency_timings() {
    // A measurement harness: it fails only when the dependency half is not there.
    let _lock = heavy();
    let Some(found) = indexer("report_dependency_timings") else {
        return;
    };
    let dir = work("timings");
    let bare = clone_httpx(&dir, true);
    let repo = Repo::discover(&bare).unwrap();
    let ends = [RELEASE_FROM, RELEASE_TO].map(|r| repo.resolve(r).unwrap());

    time_each_indexer_run(&dir, &repo, &ends, &found);
    let store = time_the_diffs_through_the_binary(&dir, &bare);
    time_the_warm_dependency_half(&repo, &store, &ends, &found);
}

// Each indexer run alone, on the tree exported.
fn time_each_indexer_run(dir: &Path, repo: &Repo, ends: &[CommitId; 2], found: &Found) {
    for (name, commit) in [RELEASE_FROM, RELEASE_TO].iter().zip(ends) {
        let export = dir.join(format!("export-{name}"));
        let exported = config().export_set();
        let limits = ExportLimits {
            files: 500_000,
            bytes: 2 * 1024 * 1024 * 1024,
        };
        repo.export_tree(commit, &export, &|p| exported.is_match(p), limits)
            .unwrap();
        let t = Instant::now();
        let index = sorcerer_leyline_deps::run(
            config(),
            found,
            &export,
            &dir.join(format!("scratch-{name}")),
            Duration::from_secs(600),
        )
        .unwrap_or_else(|e| panic!("the indexer failed on {name}: {}", e.why.reason()));
        eprintln!(
            "indexer on {name}: {} ({} bytes of index)",
            ms(t.elapsed()),
            index.len()
        );
        std::fs::remove_dir_all(&export).unwrap();
    }
}

// The diff through the binary: with no dependency half, with empty stores, and warm.
// Returns the store the full diffs filled.
fn time_the_diffs_through_the_binary(dir: &Path, bare: &Path) -> PathBuf {
    let diff = ["diff", RELEASE_FROM, RELEASE_TO, "--json"];
    let syntactic = dir.join("syntactic").join("s.db");
    std::fs::create_dir_all(syntactic.parent().unwrap()).unwrap();
    let t = Instant::now();
    mj(
        bare,
        &syntactic,
        &["diff", RELEASE_FROM, RELEASE_TO, "--json", "--no-deps"],
    );
    eprintln!(
        "diff --no-deps, empty store (history indexed): {}",
        ms(t.elapsed())
    );

    let store = dir.join("full").join("s.db");
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    let t = Instant::now();
    let cold = mj(bare, &store, &diff);
    eprintln!(
        "diff, empty stores (history and two indexer runs): {}",
        ms(t.elapsed())
    );
    let v: Value = serde_json::from_slice(&cold).unwrap();
    assert_ok(&v["dependency_half"]["languages"]);
    let t = Instant::now();
    let warm = mj(bare, &store, &diff);
    eprintln!("diff, warm (same stores): {}", ms(t.elapsed()));
    assert!(cold == warm, "the warm diff differs from the cold one");
    store
}

// The wall time of each step of the dependency half, summed over the two ends.
#[derive(Default)]
struct HalfTimings {
    read: Duration,
    parse: Duration,
    build: Duration,
    hash: Duration,
}

// The warm diff's dependency half, step by step, with the library.
fn time_the_warm_dependency_half(repo: &Repo, store: &Path, ends: &[CommitId; 2], found: &Found) {
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let mut lineage = SqliteStore::open(store, &languages).unwrap();
    let options = Options::default();
    let t = Instant::now();
    let d = semantic_diff(
        repo,
        &mut lineage,
        sorcerer_leyline_lang::adapters::testing::grammars(),
        &ends[0],
        &ends[1],
        &options,
    )
    .unwrap();
    eprintln!("  semantic diff (stored history): {}", ms(t.elapsed()));
    let renames = Some(&d.renames).filter(|r| !r.is_empty());
    let deps = SqliteDepsStore::open(&SqliteDepsStore::path_beside(store)).unwrap();
    let mut halves = Vec::new();
    let mut spent = HalfTimings::default();
    for commit in ends {
        halves.push(timed_half_of(
            repo, &deps, commit, found, &options, renames, &mut spent,
        ));
    }
    let t = Instant::now();
    let through = through_dependency(&halves[0], &halves[1], &d);
    let walk = t.elapsed();
    eprintln!("  reading the two stored entries: {}", ms(spent.read));
    eprintln!("  parsing both ends: {}", ms(spent.parse));
    eprintln!("  graph, both ends: {}", ms(spent.build));
    eprintln!(
        "  meanings, both ends{}: {}",
        if renames.is_some() {
            ", both passes"
        } else {
            ", one pass (no renames)"
        },
        ms(spent.hash)
    );
    eprintln!(
        "  through_dependency: {} ({} definitions)",
        ms(walk),
        through.total
    );
}

// One end of the diff: its stored positions read, its files parsed, its graph and meanings
// built; the time of each step added to `spent`.
fn timed_half_of(
    repo: &Repo,
    deps: &SqliteDepsStore,
    commit: &CommitId,
    found: &Found,
    options: &Options,
    renames: Option<&Renames>,
    spent: &mut HalfTimings,
) -> TreeDeps {
    let t = Instant::now();
    let bytes = deps.positions(&key(repo, commit, found)).unwrap().unwrap();
    let positions = stored_positions(&bytes).unwrap();
    spent.read += t.elapsed();

    let t = Instant::now();
    let files: Vec<(String, sorcerer_leyline_history::BlobId)> =
        language_files(repo, commit, options)
            .unwrap()
            .files
            .into_iter()
            .filter(|(_, l)| l.name == python().name)
            .map(|(f, _)| (f.path, f.blob))
            .collect();
    let sources: Vec<Vec<u8>> = files
        .iter()
        .map(|(_, b)| repo.read_blob(b).unwrap())
        .collect();
    let parsed = parse_parallel(&sources);
    spent.parse += t.elapsed();
    let tree: Vec<sorcerer_leyline_deps::TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| sorcerer_leyline_deps::TreeFile { path, parsed })
        .collect();

    let t = Instant::now();
    let g = graph(&tree, &positions, config().rules()).unwrap();
    spent.build += t.elapsed();

    let t = Instant::now();
    let plain = meanings(&tree, &g, &config().binds, None).unwrap();
    let renamed = renames.map(|r| meanings(&tree, &g, &config().binds, Some(r)).unwrap());
    spent.hash += t.elapsed();

    TreeDeps {
        language: python().name,
        indexer: sorcerer_leyline_deps::IndexerId {
            name: config().indexer.clone(),
            version: found.version.clone(),
            mode: "isolated".to_string(),
        },
        files,
        graph: g,
        meanings: plain,
        meanings_renamed: renamed,
        not_covered: Vec::new(),
    }
}

/// The files parsed on as many threads as the machine has, in order.
fn parse_parallel(sources: &[Vec<u8>]) -> Vec<ParsedFile<'_>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = sources.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = sources
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .map(|src| parse_file(python_ready(), src, Budget::seconds(10.0)).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}

// ---------------------------------------------------------------------------------------
// Isolation

#[test]
#[ignore]
fn a_planted_interpreter_is_not_run() {
    let _lock = heavy();
    let Some(_) = indexer("a_planted_interpreter_is_not_run") else {
        return;
    };
    let dir = work("planted");
    let markers = dir.join("markers");
    std::fs::create_dir_all(&markers).unwrap();
    let r = TestRepo::new();
    r.write("pkg/__init__.py", "")
        .write("pkg/a.py", "def target():\n    return 1\n")
        .write(
            "pkg/b.py",
            "from pkg.a import target\n\n\ndef caller():\n    return target()\n",
        )
        .write(
            "pyrightconfig.json",
            "{\"pythonPath\": \"bin/python3\", \"venvPath\": \".\", \"venv\": \".venv\"}\n",
        );
    for at in ["", "bin/", ".venv/bin/"] {
        for name in ["python3", "python"] {
            let rel = format!("{at}{name}");
            let marker = markers.join(rel.replace('/', "-"));
            r.write(&rel, format!("#!/bin/sh\ntouch '{}'\n", marker.display()));
            testing::set_mode(&r.path().join(&rel), 0o755).unwrap();
        }
    }
    if testing::mode_of(&r.path().join("bin/python3"))
        .unwrap()
        .is_none()
    {
        testing::cannot_here(
            "a_planted_interpreter_is_not_run",
            "files have no mode, so a planted script cannot be made a program",
        );
        return;
    }
    let head = r.commit("an interpreter at every place one is looked for");
    for at in ["", "bin/", ".venv/bin/"] {
        for name in ["python3", "python"] {
            let rel = format!("{at}{name}");
            assert_eq!(
                r.git(&["ls-files", "--stage", &rel])
                    .split_whitespace()
                    .next(),
                Some("100755"),
                "{rel} is committed executable"
            );
        }
    }
    // A planted script, run directly, does write its marker: the markers are where the
    // check below looks.
    let run = Command::new(r.path().join("bin/python3"))
        .status()
        .expect("run a planted script");
    assert!(run.success());
    let marker = markers.join("bin-python3");
    assert!(marker.exists(), "a planted script wrote no marker");
    std::fs::remove_file(&marker).unwrap();
    let v = mj_json(
        r.path(),
        &dir.join("s.db"),
        &["index", &head, "--deps", "--json"],
    );
    assert_ok(&v["dependency_half"][0]["languages"]);
    let ran: Vec<String> = std::fs::read_dir(&markers)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(ran.is_empty(), "planted interpreters ran: {ran:?}");
}

/// The dependency half of a new repository holding `files`, indexed with its store
/// under `dir`.
fn half_of(dir: &Path, files: &[(&str, &str)]) -> TreeDeps {
    let r = TestRepo::new();
    for (path, text) in files {
        r.write(path, *text);
    }
    let head = r.commit("files");
    let repo = Repo::discover(r.path()).unwrap();
    let commit = repo.resolve(&head).unwrap();
    std::fs::create_dir_all(dir).unwrap();
    half(&repo, dir, &commit, None)
}

/// The names of `address` that refer to definitions, and those that do not.
fn resolved_of(deps: &TreeDeps, address: &str) -> (u32, u32) {
    let g = &deps.graph;
    let d = g.id(address).unwrap_or_else(|| panic!("no {address}")) as usize;
    (
        g.names[d].names - g.names[d].unresolved,
        g.names[d].unresolved,
    )
}

/// The tree's own indexer configuration is not exported (design 8.2): given one, the
/// indexer assumes the platform it runs on and drops the references in the other
/// platforms' branches, and `extraPaths` points it at files outside the export.
#[test]
#[ignore]
fn the_trees_own_configuration_is_not_used() {
    let _lock = heavy();
    let Some(_) = indexer("the_trees_own_configuration_is_not_used") else {
        return;
    };
    let dir = work("own-configuration");

    // Three platforms' branches, each calling `g`.
    let platforms = "import sys\n\n\ndef g():\n    return 1\n\n\n\
                     def f():\n    if sys.platform == \"linux\":\n        return g()\n    \
                     elif sys.platform == \"win32\":\n        return g()\n    else:\n        \
                     return g()\n";
    let plain = half_of(&dir.join("platforms-plain"), &[("a.py", platforms)]);
    let configured = half_of(
        &dir.join("platforms-configured"),
        &[("a.py", platforms), ("pyrightconfig.json", "{}\n")],
    );
    for deps in [&plain, &configured] {
        let g = &deps.graph;
        let f = g.id("a.py:f").unwrap() as usize;
        let to_g = g.names[f]
            .written
            .iter()
            .filter(|(_, u)| *u == Use::Defs(vec![g.id("a.py:g").unwrap()]))
            .count();
        assert_eq!(to_g, 3, "every call of g is an edge: {:?}", g.names[f]);
        assert!(g.uses[f].contains(&g.id("a.py:g").unwrap()));
    }
    assert_eq!(
        resolved_of(&configured, "a.py:f"),
        resolved_of(&plain, "a.py:f")
    );

    // A directory of the tree named like a configuration file the engine does not write,
    // holding a source file: it is exported and indexed, and changes nothing.
    let beside = half_of(
        &dir.join("platforms-directory"),
        &[("a.py", platforms), ("pyrightconfig.json/b.py", "x = 1\n")],
    );
    let g = &beside.graph;
    assert!(g.id("pyrightconfig.json/b.py").is_some());
    let f = g.id("a.py:f").unwrap() as usize;
    let to_g = g.names[f]
        .written
        .iter()
        .filter(|(_, u)| *u == Use::Defs(vec![g.id("a.py:g").unwrap()]))
        .count();
    assert_eq!(to_g, 3, "every call of g is an edge: {:?}", g.names[f]);
    assert_eq!(
        resolved_of(&beside, "a.py:f"),
        resolved_of(&plain, "a.py:f")
    );

    // A module outside the export, which `extraPaths` names.
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secretmod.py"), "def f():\n    return 1\n").unwrap();
    let user = "import secretmod\nfrom secretmod import f\n\n\n\
                def h():\n    return f() + secretmod.f()\n";
    let extra = format!(
        "{{\"extraPaths\": [{}]}}\n",
        serde_json::to_string(&outside.display().to_string()).unwrap()
    );
    let plain = half_of(&dir.join("extra-plain"), &[("a.py", user)]);
    let configured = half_of(
        &dir.join("extra-configured"),
        &[("a.py", user), ("pyrightconfig.json", &extra)],
    );
    let h = |deps: &TreeDeps| {
        let g = &deps.graph;
        g.names[g.id("a.py:h").unwrap() as usize].clone()
    };
    // The indexer makes a name it cannot import a local of the importing file: it is
    // then neither unresolved nor outside, and still no edge.
    for deps in [&plain, &configured] {
        let names = h(deps);
        assert!(
            names
                .written
                .iter()
                .all(|(_, u)| matches!(u, Use::Unresolved | Use::Outside(_) | Use::Local(_))),
            "{names:?}"
        );
        assert!(deps.graph.uses[deps.graph.id("a.py:h").unwrap() as usize].is_empty());
    }
    assert_eq!(h(&configured), h(&plain));
}
