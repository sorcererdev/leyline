//! The dependency half over the indexer's workplace: two askers of one tree share one
//! run, as the tree's lock and the second look under it make them; and the use case runs
//! as well over a workplace of a test's own as over the disk.

mod common;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Barrier;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sorcerer_leyline_deps::domain::tree::{Ran, ToRun};
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::usecases::deps_of_tree;
use sorcerer_leyline_deps::{Ask, DepsConfig, Found, TreeDeps, Unavailable, deps_at, find_in};
use sorcerer_leyline_history::{CommitId, Error, Options, Repo};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::{Oid, SqliteDepsStore};
use sorcerer_leyline_testkit::{StandIn, TestRepo, fake_indexer, helper_program};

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
        grammars(),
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

/// What the test's workplace was asked to do, in order.
type Log = Rc<RefCell<Vec<&'static str>>>;

/// A workplace that touches no disk and starts no program: its lock is a value that logs
/// when it is taken and dropped, and its run logs and hands back `index` as the index.
struct Pretend {
    log: Log,
    index: Vec<u8>,
}

/// The lock of [`Pretend`]: logs `release` when dropped.
struct Held(Log);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.borrow_mut().push("release");
    }
}

impl Workplace for Pretend {
    type Lock = Held;

    fn lock(&self, _tree: &Oid) -> Result<Held, Unavailable> {
        self.log.borrow_mut().push("lock");
        Ok(Held(Rc::clone(&self.log)))
    }

    fn run(&self, _run: &ToRun<'_>) -> Result<Ran, Unavailable> {
        self.log.borrow_mut().push("run");
        Ok(Ran {
            result: Ok(self.index.clone()),
            exported: BTreeSet::from(["a.py".to_string(), "b.py".to_string()]),
            unexported: None,
            removed: Ok(()),
        })
    }

    fn keep_errors(&self, _tree: &Oid, _tail: &[u8]) {
        self.log.borrow_mut().push("keep_errors");
    }
}

/// The use case over the test's workplace, with a real repository and a real dependency
/// file, gives the half `deps_at` gives over the disk for the same sources; it takes the
/// lock once, calls `on_run` under it before its one run, and releases it after; asked
/// again, it finds the half stored and asks nothing of the workplace.
#[test]
fn the_use_case_runs_over_a_workplace_that_is_not_the_disk() {
    let (r, commit) = repo_ab();
    let tools = tempfile::tempdir().unwrap();
    let program = fake_indexer(tools.path(), &[("k", index_ab())]);
    let node = helper_program(tools.path());
    let env = env_for(&program, &node);
    let find =
        |config: &DepsConfig| -> Result<Found, Unavailable> { find_in(config, None, &env, None) };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let repo = Repo::discover(r.path()).unwrap();
    let options = Options::default();
    // Over the disk, in a dependency directory of its own.
    let on_disk = tempfile::tempdir().unwrap();
    let mut disk_deps = SqliteDepsStore::open(&deps_path(on_disk.path())).unwrap();
    let expected = deps_at(
        &repo,
        &mut disk_deps,
        on_disk.path(),
        grammars(),
        &commit,
        python(),
        &options,
        &ask,
    )
    .unwrap()
    .unwrap();
    // Over the test's workplace, which logs the call of `on_run` with its own steps.
    let log: Log = Rc::default();
    let workplace = Pretend {
        log: Rc::clone(&log),
        index: index_ab(),
    };
    let on_run = || log.borrow_mut().push("on_run");
    let ask = Ask {
        on_run: &on_run,
        ..ask
    };
    let store = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&deps_path(store.path())).unwrap();
    let half = deps_of_tree::deps_at(
        &repo,
        &mut deps,
        &workplace,
        grammars(),
        &commit,
        python(),
        &options,
        &ask,
    )
    .unwrap()
    .unwrap();
    assert_eq!(half, expected);
    assert_eq!(*log.borrow(), ["lock", "on_run", "run", "release"]);
    let again = deps_of_tree::deps_at(
        &repo,
        &mut deps,
        &workplace,
        grammars(),
        &commit,
        python(),
        &options,
        &ask,
    )
    .unwrap()
    .unwrap();
    assert_eq!(again, expected);
    assert_eq!(*log.borrow(), ["lock", "on_run", "run", "release"]);
    // The pretend run started no program: the fake indexer ran once, over the disk.
    let logged = std::fs::read_to_string(tools.path().join("runs.log")).unwrap();
    assert_eq!(logged.lines().count(), 1);
}
