//! The dependency half over the indexer's workplace: two askers of one tree share one
//! run, as the tree's lock and the second look under it make them.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{Ask, DepsConfig, Found, TreeDeps, Unavailable, deps_at, find_in};
use sorcerer_leyline_history::{CommitId, Error, Options, Repo};
use sorcerer_leyline_store::SqliteDepsStore;
use sorcerer_leyline_testkit::{StandIn, TestRepo, helper_program};

use common::python;

const A: &str = "def target():\n    return 1\n";
const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

/// The index of `a.py` and `b.py` as `A` and `B`: `caller` refers to `target`.
fn index_ab() -> Vec<u8> {
    FakeIndex::new(python(), &[("a.py", A), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip()
}

/// A repository whose one commit holds `a.py`, `b.py` and `.fake-index.pyi` naming the
/// index `k`, and that commit.
fn repo_ab() -> (TestRepo, CommitId) {
    let r = TestRepo::new();
    r.write("a.py", A)
        .write("b.py", B)
        .write(".fake-index.pyi", "k\n");
    let hex = r.commit("ab");
    let commit = Repo::discover(r.path()).unwrap().resolve(&hex).unwrap();
    (r, commit)
}

/// The dependency file in `dir`.
fn deps_path(dir: &Path) -> PathBuf {
    SqliteDepsStore::path_beside(&dir.join("store.db"))
}

/// The variables a test hands `find_in`: the program's override, and the helper's, `node`,
/// which may be any program (the stand-ins do not run it).
fn env_for(program: &Path, node: &Path) -> impl Fn(&str) -> Option<OsString> + use<> {
    let (program, node) = (program.as_os_str().to_owned(), node.as_os_str().to_owned());
    move |name: &str| match name {
        "LEYLINE_SCIP_PYTHON" => Some(program.clone()),
        "LEYLINE_NODE" => Some(node.clone()),
        _ => None,
    }
}

/// `deps_at` of `commit` asked to run, with the dependency file `deps` in `dir`, the
/// indexer `program` and the helper `node`; each call of `on_run` adds one to `runs`.
fn ask_counting(
    repo: &Path,
    deps: &mut SqliteDepsStore,
    dir: &Path,
    (program, node): (&Path, &Path),
    commit: &CommitId,
    runs: &AtomicUsize,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let env = env_for(program, node);
    let find =
        |config: &DepsConfig| -> Result<Found, Unavailable> { find_in(config, None, &env, None) };
    let on_run = || {
        runs.fetch_add(1, Ordering::SeqCst);
    };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &on_run,
        on_again: &|_| {},
        leave_out: &[],
    };
    deps_at(
        &Repo::discover(repo).unwrap(),
        deps,
        dir,
        commit,
        python(),
        &Options::default(),
        &ask,
    )
}

/// Two threads ask for the same commit at once, each through its own handle on the one
/// dependency file, the indexer taking a moment: the indexer starts once, and both have
/// the same half. Whichever comes second either waits for the lock and then finds the
/// first's entry, or comes after it is stored and finds it at once: in neither order does
/// it run the indexer, so the count does not depend on how the two threads are timed.
#[test]
fn two_askers_of_one_tree_run_the_indexer_once() {
    let (r, commit) = repo_ab();
    let tools = tempfile::tempdir().unwrap();
    std::fs::write(tools.path().join("k.scip"), index_ab()).unwrap();
    // The fake indexer, a moment slower when indexing, so that the two asks overlap.
    let slow = StandIn::new(tools.path(), "slow-indexer")
        .version("fake 1.0")
        .log(&tools.path().join("runs.log"))
        .sleep_ms(500)
        .copy_index(tools.path())
        .write();
    let node = helper_program(tools.path());
    let store = tempfile::tempdir().unwrap();
    let (repo, dir) = (r.path(), store.path());
    // Each its own handle, both opened before either asks.
    let mut first = SqliteDepsStore::open(&deps_path(dir)).unwrap();
    let mut second = SqliteDepsStore::open(&deps_path(dir)).unwrap();
    let runs = AtomicUsize::new(0);
    let start = Barrier::new(2);
    let (slow, node, commit) = (slow.as_path(), node.as_path(), &commit);
    let (runs_ref, start_ref) = (&runs, &start);
    let results: Vec<TreeDeps> = std::thread::scope(|scope| {
        let calls: Vec<_> = [&mut first, &mut second]
            .into_iter()
            .map(|deps| {
                scope.spawn(move || {
                    start_ref.wait();
                    ask_counting(repo, deps, dir, (slow, node), commit, runs_ref)
                })
            })
            .collect();
        calls
            .into_iter()
            .map(|c| c.join().unwrap().unwrap().unwrap())
            .collect()
    });
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    let logged = std::fs::read_to_string(tools.path().join("runs.log")).unwrap();
    assert_eq!(logged.lines().count(), 1);
    assert_eq!(results[0], results[1]);
    assert!(results[0].graph.id("b.py:caller").is_some());
}
