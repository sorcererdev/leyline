//! Stopping the runs of the indexer: `stop_runs` holds for the whole process, so this
//! file has its own test binary, and one test.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::testing::{At, FakeIndex, resume_runs};
use sorcerer_leyline_deps::{
    Ask, DepsConfig, Found, TreeDeps, Unavailable, deps_at, find_in, stop_runs,
};
use sorcerer_leyline_history::{CommitId, Error, Options, Repo};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::SqliteDepsStore;
use sorcerer_leyline_testkit::{TestRepo, helper_program, waiting_indexer};

use common::python;

const A: &str = "def target():\n    return 1\n";
const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

/// How long a test waits for what must come before it fails.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long the run and the wait may take to end once stopped: they are stopped, not
/// waited for. On a quiet machine both end within a few hundredths of a second; a run
/// waited for would end only when the stand-in gives up, after 30 seconds.
const STOPPED_WITHIN: Duration = Duration::from_secs(10);

/// `deps_at` asked to run, with a budget of a minute, the dependency file in `dir`, the
/// indexer `program` and the helper `node`; `found` is set once the indexer is found, its
/// version asked.
fn ask(
    repo: &Path,
    dir: &Path,
    program: &Path,
    node: &Path,
    commit: &CommitId,
    found: &AtomicBool,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let (program, node) = (program.as_os_str().to_owned(), node.as_os_str().to_owned());
    let env = move |name: &str| match name {
        "LEYLINE_SCIP_PYTHON" => Some(program.clone()),
        "LEYLINE_NODE" => Some(node.clone()),
        _ => None,
    };
    let find = |config: &DepsConfig| -> Result<Found, Unavailable> {
        let it = find_in(config, None, &env, None);
        found.store(true, Ordering::SeqCst);
        it
    };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let mut deps =
        SqliteDepsStore::open(&SqliteDepsStore::path_beside(&dir.join("store.db"))).unwrap();
    deps_at(
        &Repo::discover(repo).unwrap(),
        &mut deps,
        dir,
        grammars(),
        commit,
        python(),
        &Options::default(),
        &ask,
    )
}

/// The names in `dir` of what a run makes and removes: `export-*` and `scratch-*`.
fn run_dirs(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("export-") || n.starts_with("scratch-"))
        .collect()
}

/// Waits until `holds` is true; fails, saying `what`, after 30 seconds.
fn until(what: &str, holds: impl Fn() -> bool) {
    let start = Instant::now();
    while !holds() {
        assert!(start.elapsed() < PATIENCE, "waited 30 s for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn runs(tools: &Path) -> usize {
    std::fs::read_to_string(tools.join("runs.log"))
        .map(|log| log.lines().count())
        .unwrap_or(0)
}

/// A run that waits, and a second ask of the same tree waiting for its lock: after
/// `stop_runs` both end at once, the run's directories are gone, its failure is
/// not remembered, and the next ask runs the indexer again.
#[test]
fn a_stopped_run_ends_at_once_leaves_nothing_and_is_not_remembered() {
    let r = TestRepo::new();
    r.write("a.py", A)
        .write("b.py", B)
        .write(".fake-index.pyi", "k\n");
    let hex = r.commit("ab");
    let commit = Repo::discover(r.path()).unwrap().resolve(&hex).unwrap();
    let tools = tempfile::tempdir().unwrap();
    let index = FakeIndex::new(python(), &[("a.py", A), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip();
    let program: PathBuf = waiting_indexer(tools.path(), &[("k", index)]);
    let node = helper_program(tools.path());
    let store = tempfile::tempdir().unwrap();
    let (repo, dir) = (r.path(), store.path());
    let found = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let running =
            scope.spawn(|| ask(repo, dir, &program, &node, &commit, &AtomicBool::new(false)));
        let pid = tools.path().join("pid");
        until("the run to begin", || pid.exists());
        // The second ask, its indexer found, goes on to wait for the tree's lock, which
        // the run holds.
        let waiting = scope.spawn(|| ask(repo, dir, &program, &node, &commit, &found));
        until("the second ask to find its indexer", || {
            found.load(Ordering::SeqCst)
        });
        let start = Instant::now();
        stop_runs();
        let ran = running.join().unwrap().unwrap();
        let waited = waiting.join().unwrap().unwrap();
        let took = start.elapsed();
        assert!(took < STOPPED_WITHIN, "{took:?}");
        let ran = ran.expect_err("a stopped run gives no half");
        assert!(!matches!(ran, Unavailable::Remembered { .. }), "{ran:?}");
        let waited = waited.expect_err("a stopped wait gives no half");
        assert!(matches!(waited, Unavailable::Local { .. }), "{waited:?}");
    });
    assert_eq!(run_dirs(dir), Vec::<String>::new());
    assert_eq!(runs(tools.path()), 1);
    // Not remembered: the next ask runs the indexer again, and this time it ends.
    resume_runs();
    std::fs::write(tools.path().join("go"), "").unwrap();
    let deps = ask(repo, dir, &program, &node, &commit, &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    assert_eq!(runs(tools.path()), 2);
    assert!(deps.graph.id("b.py:caller").is_some());
    assert_eq!(run_dirs(dir), Vec::<String>::new());
}
