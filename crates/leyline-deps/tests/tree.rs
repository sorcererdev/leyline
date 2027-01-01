//! The dependency half of one commit: what the index says is cached by tree in the
//! dependency file, and what is derived from it is derived on every call. The indexer
//! is `fake_indexer`, which logs each run and copies the index its tree's `.fake-index.pyi`
//! names.

mod common;

use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::time::Duration;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    Ask, DepsConfig, Edited, Found, IndexerId, Kept, Kind, MAX_NOT_COVERED, NotCovered,
    POSITIONS_VERSION, Places, TreeDeps, TreePlaces, TreePositions, Unavailable, deps_at,
    edited_tree, find_in, key_config, key_config_without, places_at, positions_at,
    top_level_binding,
};
use sorcerer_leyline_history::{CommitId, Error, IgnoreSet, MAX_FILE_BYTES, Options, Repo};
use sorcerer_leyline_lang::Renames;
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_platform::{paths, testing};
use sorcerer_leyline_store::{DepsKey, DepsStore, Oid, SqliteDepsStore, StoreError};
use sorcerer_leyline_testkit::{StandIn, TestRepo, fake_indexer, helper_program};

use common::{a_signal_can_end_a_program, python};

const MINUTE: Duration = Duration::from_secs(60);

const A: &str = "def target():\n    return 1\n";
const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n\n\ndef other():\n    return missing\n";

/// The index of `a.py` and `b.py` as `A` and `B`: `caller` refers to `target`.
fn index_ab() -> Vec<u8> {
    FakeIndex::new(python(), &[("a.py", A), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip()
}

/// A repository, the fake indexer and the helper beside it, and the directory of the
/// dependency file.
struct Setup {
    repo: TestRepo,
    tools: tempfile::TempDir,
    program: PathBuf,
    node: PathBuf,
    store: tempfile::TempDir,
}

impl Setup {
    fn new(indexes: &[(&str, Vec<u8>)]) -> Setup {
        let tools = tempfile::tempdir().unwrap();
        let program = fake_indexer(tools.path(), indexes);
        let node = helper_program(tools.path());
        Setup {
            repo: TestRepo::new(),
            tools,
            program,
            node,
            store: tempfile::tempdir().unwrap(),
        }
    }

    /// Commits `a.py`, `b.py` and `.fake-index.pyi` naming `key`.
    fn commit_ab(&self, key: &str) -> CommitId {
        self.repo
            .write("a.py", A)
            .write("b.py", B)
            .write(".fake-index.pyi", format!("{key}\n"));
        let hex = self.repo.commit("ab");
        self.resolve(&hex)
    }

    fn git_repo(&self) -> Repo {
        Repo::discover(self.repo.path()).unwrap()
    }

    fn resolve(&self, hex: &str) -> CommitId {
        self.git_repo().resolve(hex).unwrap()
    }

    fn dir(&self) -> &Path {
        self.store.path()
    }

    fn deps_path(&self) -> PathBuf {
        SqliteDepsStore::path_beside(&self.dir().join("store.db"))
    }

    fn open(&self) -> SqliteDepsStore {
        SqliteDepsStore::open(&self.deps_path()).unwrap()
    }

    /// How many times the indexer has run.
    fn runs(&self) -> usize {
        std::fs::read_to_string(self.tools.path().join("runs.log"))
            .map(|log| log.lines().count())
            .unwrap_or(0)
    }

    fn at(
        &self,
        commit: &CommitId,
        options: &Options,
        run: bool,
        renames: Option<&Renames>,
    ) -> Result<Result<TreeDeps, Unavailable>, Error> {
        deps_with(
            self.repo.path(),
            self.dir(),
            (&self.program, &self.node),
            commit,
            options,
            run,
            renames,
        )
    }

    /// Asked to run, with the default options and no renames: the dependency half.
    fn deps(&self, commit: &CommitId) -> TreeDeps {
        self.at(commit, &Options::default(), true, None)
            .unwrap()
            .unwrap()
    }

    /// The key the commit's index is stored under.
    fn key(&self, commit: &CommitId) -> DepsKey {
        DepsKey {
            tree: self.git_repo().tree_id(commit).unwrap(),
            language: "python".to_string(),
            indexer: "scip-python".to_string(),
            version: "fake 1.0".to_string(),
            mode: "isolated".to_string(),
            config: key_config(python().deps_toml().unwrap(), POSITIONS_VERSION),
        }
    }

    fn is_stored(&self, commit: &CommitId) -> bool {
        self.open().positions(&self.key(commit)).unwrap().is_some()
    }

    fn is_remembered(&self, commit: &CommitId) -> bool {
        self.open().failure(&self.key(commit)).unwrap().is_some()
    }

    /// The tree of `commit`, in hex.
    fn tree(&self, commit: &CommitId) -> String {
        self.git_repo().tree_id(commit).unwrap().to_hex()
    }

    /// The two spellings of the directory of the dependency file: as given and with its
    /// links resolved. Neither may reach a reason or the dependency file.
    fn dir_spellings(&self) -> [String; 2] {
        [
            self.dir().display().to_string(),
            paths::canonical(self.dir()).unwrap().display().to_string(),
        ]
    }

    /// `deps_at` with the indexer `program`, the default options, and `budget`; each
    /// path `on_again` is given is pushed onto `again`.
    fn call(
        &self,
        program: &Path,
        commit: &CommitId,
        run: bool,
        budget: Duration,
        again: &std::cell::RefCell<Vec<String>>,
    ) -> Result<TreeDeps, Unavailable> {
        self.call_with(
            program,
            commit,
            run,
            budget,
            &Options::default(),
            &[],
            again,
        )
    }

    /// [`Setup::call`] with `options` and the files `leave_out` asked to be left out.
    #[allow(clippy::too_many_arguments)]
    fn call_with(
        &self,
        program: &Path,
        commit: &CommitId,
        run: bool,
        budget: Duration,
        options: &Options,
        leave_out: &[(String, String)],
        again: &std::cell::RefCell<Vec<String>>,
    ) -> Result<TreeDeps, Unavailable> {
        let find = |config: &DepsConfig| find_in(config, None, &env_for(program, &self.node), None);
        let on_again = |path: &str| again.borrow_mut().push(path.to_string());
        let ask = Ask {
            run,
            budget,
            renames: None,
            find: &find,
            on_run: &|| {},
            on_again: &on_again,
            leave_out,
        };
        deps_at(
            &self.git_repo(),
            &mut self.open(),
            self.dir(),
            grammars(),
            commit,
            python(),
            options,
            &ask,
        )
        .unwrap()
    }

    /// Asked to run with the indexer `program`, a budget of a minute, `options` and the
    /// files `leave_out` asked to be left out.
    fn leaving_out(
        &self,
        program: &Path,
        commit: &CommitId,
        options: &Options,
        leave_out: &[(String, String)],
    ) -> Result<TreeDeps, Unavailable> {
        self.call_with(
            program,
            commit,
            true,
            MINUTE,
            options,
            leave_out,
            &Default::default(),
        )
    }

    /// [`Setup::call`] asked to run, with a budget of a minute and `on_again` ignored.
    fn run(&self, program: &Path, commit: &CommitId) -> Result<TreeDeps, Unavailable> {
        self.call(program, commit, true, MINUTE, &Default::default())
    }

    /// The directory of the dependency file holds no directory.
    fn assert_no_directory(&self) {
        let dirs: Vec<_> = std::fs::read_dir(self.dir())
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().unwrap().is_dir())
            .map(|e| e.file_name())
            .collect();
        assert!(dirs.is_empty(), "left behind: {dirs:?}");
    }
}

/// `deps_at` for the repository at `repo`, with the dependency file in `dir`, the indexer
/// `program` and the helper `node`.
fn deps_with(
    repo: &Path,
    dir: &Path,
    (program, node): (&Path, &Path),
    commit: &CommitId,
    options: &Options,
    run: bool,
    renames: Option<&Renames>,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let find = |config: &DepsConfig| -> Result<Found, Unavailable> {
        find_in(config, None, &env_for(program, node), None)
    };
    let ask = Ask {
        run,
        budget: Duration::from_secs(60),
        renames,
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
        options,
        &ask,
    )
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

/// The addresses `from` refers to.
fn uses(deps: &TreeDeps, from: &str) -> Vec<String> {
    let g = &deps.graph;
    let id = g.id(from).unwrap_or_else(|| panic!("no definition {from}"));
    g.uses[id as usize]
        .iter()
        .map(|&d| g.defs[d as usize].address.clone())
        .collect()
}

#[test]
fn the_first_call_runs_and_the_second_does_not() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let first = s.deps(&commit);
    assert_eq!(s.runs(), 1);
    assert_eq!(uses(&first, "b.py:caller"), ["a.py:target"]);
    assert_eq!(first.language, "python");
    assert_eq!(first.indexer.name, "scip-python");
    assert_eq!(first.indexer.version, "fake 1.0");
    assert_eq!(first.indexer.mode, "isolated");
    let paths: Vec<&str> = first.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py"]);
    let repo = s.git_repo();
    for (path, blob) in &first.files {
        assert_eq!(repo.blob_at(&commit, path).unwrap().as_ref(), Some(blob));
    }
    assert_eq!(first.meanings.len(), first.graph.defs.len());
    assert_eq!(first.meanings_renamed, None);
    let second = s.deps(&commit);
    assert_eq!(s.runs(), 1);
    assert_eq!(first, second);
}

#[test]
fn two_commits_with_one_tree_share_a_run() {
    let s = Setup::new(&[("k", index_ab())]);
    let first = s.commit_ab("k");
    let second = s.resolve(&s.repo.commit("empty"));
    assert_ne!(first, second);
    let a = s.deps(&first);
    let b = s.deps(&second);
    assert_eq!(s.runs(), 1);
    assert_eq!(a, b);
}

#[test]
fn not_asked_to_run_and_not_stored() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let result = s.at(&commit, &Options::default(), false, None).unwrap();
    assert_eq!(result, Err(Unavailable::NotStored));
    assert_eq!(s.runs(), 0);
    // Once stored, not running is enough.
    s.deps(&commit);
    let again = s.at(&commit, &Options::default(), false, None).unwrap();
    assert!(again.is_ok());
    assert_eq!(s.runs(), 1);
}

#[test]
fn a_failed_run_stores_no_positions_and_leaves_no_directory() {
    // No index is written for the key `missing`: the fake's copy fails.
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("missing");
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    assert!(
        matches!(&result, Err(Unavailable::Failed { indexer, .. }) if indexer == "scip-python"),
        "{result:?}"
    );
    assert_eq!(s.runs(), 1);
    assert!(!s.is_stored(&commit));
    assert!(s.is_remembered(&commit));
    s.assert_no_directory();
    // The failure is remembered: the next call does not run.
    let again = s.at(&commit, &Options::default(), true, None).unwrap();
    assert!(
        matches!(&again, Err(Unavailable::Remembered { .. })),
        "{again:?}"
    );
    assert_eq!(s.runs(), 1);
}

#[test]
fn a_garbage_index_is_failed_and_stores_nothing() {
    let s = Setup::new(&[("k", b"not protobuf".to_vec())]);
    let commit = s.commit_ab("k");
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    assert!(
        matches!(&result, Err(Unavailable::Failed { .. })),
        "{result:?}"
    );
    assert!(!s.is_stored(&commit));
    // An index that cannot be read is a failure like another: remembered.
    assert!(s.is_remembered(&commit));
    s.assert_no_directory();
}

#[test]
fn rebuilding_the_lineage_store_costs_no_run() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let store_path = s.dir().join("store.db");
    sorcerer_leyline_store::SqliteStore::open(&store_path, &[]).unwrap();
    let first = s.deps(&commit);
    std::fs::remove_file(&store_path).unwrap();
    sorcerer_leyline_store::SqliteStore::open(&store_path, &[]).unwrap();
    let second = s.deps(&commit);
    assert_eq!(s.runs(), 1);
    assert_eq!(first, second);
}

#[test]
fn a_stale_export_is_removed_first() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let tree = s.git_repo().tree_id(&commit).unwrap().to_hex();
    for name in [format!("export-{tree}"), format!("scratch-{tree}")] {
        let stale = s.dir().join(name);
        std::fs::create_dir_all(stale.join("sub")).unwrap();
        std::fs::write(stale.join("sub").join("stale.py"), "def stale(): pass\n").unwrap();
    }
    let deps = s.deps(&commit);
    assert_eq!(uses(&deps, "b.py:caller"), ["a.py:target"]);
    assert_eq!(s.runs(), 1);
    s.assert_no_directory();
}

#[test]
fn the_export_and_scratch_are_siblings_and_are_removed() {
    // A wrapper around the fake writes where it ran and the arguments it was given, among
    // them where to write the index, so that the test sees both paths after they are gone.
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let tree = s.git_repo().tree_id(&commit).unwrap().to_hex();
    let seen = s.tools.path().join("seen");
    let args = s.tools.path().join("args");
    let wrapper = StandIn::new(s.tools.path(), "wrapper")
        .version("fake 1.0")
        .record_cwd(&seen)
        .record_arguments(&args)
        .run_other(&s.program)
        .write();
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&wrapper, &s.node), None);
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let result = deps_at(
        &s.git_repo(),
        &mut s.open(),
        s.dir(),
        grammars(),
        &commit,
        python(),
        &Options::default(),
        &ask,
    );
    assert!(matches!(result, Ok(Ok(_))), "{result:?}");
    let seen = std::fs::read_to_string(&seen).unwrap();
    let args = std::fs::read_to_string(&args).unwrap();
    // Every value that follows an `--output`, as the script it stands for wrote them.
    let given: Vec<&str> = args.lines().collect();
    let outputs = given
        .windows(2)
        .filter(|pair| pair[0] == "--output")
        .map(|pair| pair[1]);
    let lines: Vec<&str> = seen.lines().chain(outputs).collect();
    let [ran_in, output] = lines[..] else {
        panic!("seen: {seen:?}, arguments: {args:?}")
    };
    let export = Path::new(ran_in);
    let scratch = Path::new(output).parent().unwrap();
    assert_eq!(
        export.file_name().unwrap().to_str(),
        Some(&*format!("export-{tree}"))
    );
    assert_eq!(
        scratch.file_name().unwrap().to_str(),
        Some(&*format!("scratch-{tree}"))
    );
    // Both are directly in the directory of the dependency file (seen, perhaps, through
    // another spelling of it).
    let dir = paths::canonical(s.dir()).unwrap();
    for path in [export, scratch] {
        assert_eq!(
            paths::canonical(path.parent().unwrap()).unwrap(),
            dir,
            "{}",
            path.display()
        );
    }
    assert!(!s.dir().join(format!("export-{tree}")).exists());
    assert!(!s.dir().join(format!("scratch-{tree}")).exists());
    s.assert_no_directory();
}

#[test]
fn a_failed_export_is_unavailable_and_leaves_nothing() {
    let s = Setup::new(&[("k", index_ab())]);
    let r = &s.repo;
    r.write("blob.txt", "escaped\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    // A tree `{ "..": { "escaped.py": blob } }`, which no export may write.
    let inner = mktree(r, &format!("100644 blob {blob}\tescaped.py\n"));
    let outer = literal_tree(r, &[(b"40000", b"..", &inner)]);
    let commit = s.resolve(&r.git(&["commit-tree", &outer, "-m", "crafted"]));
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    // The engine's failure, not the indexer's, said once and with no path.
    assert_eq!(
        result,
        Err(Unavailable::Local {
            reason: "the tree could not be exported: the tree has an entry named \"..\", \
                     which is not exported"
                .to_string()
        })
    );
    assert_eq!(s.runs(), 0);
    assert!(!s.is_stored(&commit));
    s.assert_no_directory();
    let around: Vec<_> = std::fs::read_dir(s.dir())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        // The dependency file, and the lock file, which stays.
        .filter(|n| {
            let n = n.to_string_lossy();
            !n.starts_with("store.deps.db") && !n.starts_with("lock-")
        })
        .collect();
    assert!(around.is_empty(), "left behind: {around:?}");
}

/// An indexer that copies the directory it runs in to `seen` and then writes the index
/// of `tree`: its path.
fn copier(s: &Setup, tree: &[(&str, &str)], seen: &Path) -> PathBuf {
    let index = s.tools.path().join("copied.scip");
    std::fs::write(&index, FakeIndex::new(python(), tree).scip()).unwrap();
    StandIn::new(s.tools.path(), "copier")
        .version("fake 1.0")
        .copy_tree(seen)
        .copy_file(&index)
        .write()
}

/// The files under `dir`, by their paths from it, with their text.
fn files_under(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(d) = pending.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                // A relative name is written with `/`, on every system.
                let name = path
                    .strip_prefix(dir)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

/// What the indexer saw in the directory it ran in, for `commit` with the indexer
/// `copier` that copies it to `seen`.
fn seen_by_the_indexer(
    s: &Setup,
    commit: &CommitId,
    copier: &Path,
    seen: &Path,
) -> Vec<(String, String)> {
    let result = deps_with(
        s.repo.path(),
        s.dir(),
        (copier, &s.node),
        commit,
        &Options::default(),
        true,
        None,
    )
    .unwrap();
    assert!(result.is_ok(), "{result:?}");
    s.assert_no_directory();
    files_under(seen)
}

/// The indexer finds a configuration of the engine's own in the directory it runs in,
/// beside the exported sources, so it never searches the directories above the export
/// (design 8.2).
#[test]
fn the_indexer_finds_the_engines_configuration() {
    let s = Setup::new(&[]);
    let seen = s.tools.path().join("seen");
    let program = copier(&s, &[("a.py", A)], &seen);
    s.repo.write("a.py", A).write("sub/c.py", "x = 1\n");
    let commit = s.resolve(&s.repo.commit("sources"));
    let config = sorcerer_leyline_deps::config_of(python()).unwrap();
    assert_eq!(config.write.len(), 1);
    assert_eq!(config.write[0].path, "scip-pyrightconfig.json");
    let expected = vec![
        ("a.py".to_string(), A.to_string()),
        (
            "scip-pyrightconfig.json".to_string(),
            r#"{"pythonPlatform": "All"}"#.to_string(),
        ),
        ("sub/c.py".to_string(), "x = 1\n".to_string()),
    ];
    assert_eq!(seen_by_the_indexer(&s, &commit, &program, &seen), expected);
}

/// The indexer is shown the source files and their stubs, and the engine's own
/// configuration: not the tree's, which would change what it indexes (design 8.2).
#[test]
fn the_indexer_is_shown_only_the_source_files() {
    let s = Setup::new(&[]);
    let seen = s.tools.path().join("seen");
    let program = copier(&s, &[("a.py", A)], &seen);
    let stub = "def target() -> int: ...\n";
    s.repo
        .write("a.py", A)
        .write("b.pyi", stub)
        .write("pyrightconfig.json", "{}\n")
        .write("pyproject.toml", "[tool.pyright]\n")
        .write("README.md", "hello\n");
    let commit = s.resolve(&s.repo.commit("with configuration"));
    let expected = vec![
        ("a.py".to_string(), A.to_string()),
        ("b.pyi".to_string(), stub.to_string()),
        (
            "scip-pyrightconfig.json".to_string(),
            r#"{"pythonPlatform": "All"}"#.to_string(),
        ),
    ];
    assert_eq!(seen_by_the_indexer(&s, &commit, &program, &seen), expected);
}

/// A directory of the tree under a configuration name the engine does not write is
/// exported like any other: the engine's file is written beside it and the half is there.
#[test]
fn a_directory_named_like_another_configuration_is_exported() {
    let s = Setup::new(&[]);
    let seen = s.tools.path().join("seen");
    let program = copier(&s, &[("a.py", A)], &seen);
    s.repo.write("a.py", A).write("pyrightconfig.json/x.py", A);
    let commit = s.resolve(&s.repo.commit("a directory"));
    let expected = vec![
        ("a.py".to_string(), A.to_string()),
        ("pyrightconfig.json/x.py".to_string(), A.to_string()),
        (
            "scip-pyrightconfig.json".to_string(),
            r#"{"pythonPlatform": "All"}"#.to_string(),
        ),
    ];
    assert_eq!(seen_by_the_indexer(&s, &commit, &program, &seen), expected);
}

/// A file the engine writes that the export already holds, here as a directory, is the
/// engine's failure: nothing runs, nothing is stored and nothing is left.
#[test]
fn a_written_file_the_export_holds_is_local() {
    let s = Setup::new(&[("k", index_ab())]);
    s.repo.write("scip-pyrightconfig.json/x.py", A);
    let commit = s.commit_ab("k");
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    let Err(Unavailable::Local { reason }) = result else {
        panic!("{result:?}");
    };
    assert!(
        reason
            .starts_with("the tree could not be exported: cannot write scip-pyrightconfig.json: ",),
        "{reason}"
    );
    assert_eq!(s.runs(), 0);
    assert!(!s.is_stored(&commit));
    s.assert_no_directory();
}

/// A lock that cannot be taken is the engine's failure, named by the lock file's name;
/// it is not remembered, so the next call, the lock free, runs.
#[test]
fn a_local_failure_is_not_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let tree = s.git_repo().tree_id(&commit).unwrap().to_hex();
    // A directory where the lock file goes: it cannot be opened for writing.
    std::fs::create_dir_all(s.dir().join(format!("lock-{tree}"))).unwrap();
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    let Err(why @ Unavailable::Local { .. }) = &result else {
        panic!("{:?}", result.map(|_| ()))
    };
    let message = why.reason();
    let prefix = format!("the dependency directory cannot be used: cannot lock lock-{tree}: ");
    assert!(message.starts_with(&prefix), "{message}");
    assert!(
        !message.contains(&s.dir().display().to_string()),
        "{message}"
    );
    assert_eq!(s.runs(), 0);
    assert!(!s.is_stored(&commit));
    assert!(!s.is_remembered(&commit));
    std::fs::remove_dir(s.dir().join(format!("lock-{tree}"))).unwrap();
    s.deps(&commit);
    assert_eq!(s.runs(), 1);
}

/// Ignoring a file the export would hold leaves it out of the export: another key, and
/// one more run (indexer-failures design, 6.7).
#[test]
fn an_ignored_target_is_text_and_costs_one_more_run() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let all = s.deps(&commit);
    assert_eq!(uses(&all, "b.py:caller"), ["a.py:target"]);
    let ignoring = Options {
        ignore: IgnoreSet::parse("a.py\n").unwrap(),
        ..Options::default()
    };
    let deps = s.at(&commit, &ignoring, true, None).unwrap().unwrap();
    assert!(uses(&deps, "b.py:caller").is_empty());
    assert_eq!(deps.graph.id("a.py:target"), None);
    let paths: Vec<&str> = deps.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["b.py"]);
    assert!(deps.not_covered.is_empty());
    assert_eq!(s.runs(), 2);
}

#[test]
fn a_file_over_the_limit_is_not_read() {
    let big = format!(
        "def big():\n    return 1\n#{}\n",
        "x".repeat(MAX_FILE_BYTES as usize)
    );
    let index = FakeIndex::new(python(), &[("a.py", A), ("b.py", B), ("big.py", &big)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip();
    let s = Setup::new(&[("k", index)]);
    s.repo.write("big.py", &big);
    let commit = s.commit_ab("k");
    let deps = s.deps(&commit);
    let paths: Vec<&str> = deps.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py"]);
    assert_eq!(deps.graph.id("big.py:big"), None);
    assert_eq!(uses(&deps, "b.py:caller"), ["a.py:target"]);
}

#[test]
fn renames_give_a_second_set_of_meanings() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let mut renames = Renames::default();
    renames
        .names
        .insert("missing".to_string(), "found".to_string());
    let deps = s
        .at(&commit, &Options::default(), true, Some(&renames))
        .unwrap()
        .unwrap();
    let renamed = deps.meanings_renamed.as_ref().expect("renames were given");
    assert_eq!(renamed.len(), deps.meanings.len());
    let other = deps.graph.id("b.py:other").unwrap() as usize;
    let target = deps.graph.id("a.py:target").unwrap() as usize;
    // `missing` is unresolved, written as its text: renamed, it is written otherwise.
    assert_ne!(renamed[other], deps.meanings[other]);
    assert_eq!(renamed[target], deps.meanings[target]);
    // The plain set is the one given without renames.
    assert_eq!(deps.meanings, s.deps(&commit).meanings);
    // Empty renames give none.
    let none = s
        .at(
            &commit,
            &Options::default(),
            true,
            Some(&Renames::default()),
        )
        .unwrap()
        .unwrap();
    assert_eq!(none.meanings_renamed, None);
    // So do renames of modules alone: only names written as text are rewritten.
    let modules_only = Renames {
        names: Default::default(),
        modules: vec![("a".to_string(), "c".to_string())],
    };
    let none = s
        .at(&commit, &Options::default(), true, Some(&modules_only))
        .unwrap()
        .unwrap();
    assert_eq!(none.meanings_renamed, None);
    assert_eq!(s.runs(), 1);
}

#[test]
fn a_language_without_a_config_has_none() {
    let s = Setup::new(&[]);
    let commit = s.commit_ab("k");
    let haskell = sorcerer_leyline_lang::by_name("haskell").expect("haskell is registered");
    let find = |_: &DepsConfig| -> Result<Found, Unavailable> {
        panic!("a language without a config looks for no indexer")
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
    let result = deps_at(
        &s.git_repo(),
        &mut s.open(),
        s.dir(),
        grammars(),
        &commit,
        haskell,
        &Options::default(),
        &ask,
    )
    .unwrap();
    assert_eq!(result, Err(Unavailable::NoIndexer));
    assert_eq!(s.runs(), 0);
}

/// `git mktree` of the given listing; returns the tree's id.
fn mktree(r: &TestRepo, listing: &str) -> String {
    use std::io::Write;
    let mut child = std::process::Command::new("git")
        .args(["mktree"])
        .current_dir(r.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(listing.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A tree object written as given, bypassing git's checks of entry names; returns its id.
fn literal_tree(r: &TestRepo, entries: &[(&[u8], &[u8], &str)]) -> String {
    let mut bytes = Vec::new();
    for (mode, name, id) in entries {
        bytes.extend_from_slice(mode);
        bytes.push(b' ');
        bytes.extend_from_slice(name);
        bytes.push(0);
        for i in (0..id.len()).step_by(2) {
            bytes.push(u8::from_str_radix(&id[i..i + 2], 16).unwrap());
        }
    }
    let file = r.path().join("tree.bin");
    std::fs::write(&file, bytes).unwrap();
    r.git(&["hash-object", "-w", "-t", "tree", "--literally", "tree.bin"])
}

#[test]
fn two_processes_on_one_tree_run_the_indexer_once() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    // The fake, a second slower when indexing, so that the two calls overlap.
    let slow = StandIn::new(s.tools.path(), "slow")
        .version("fake 1.0")
        .sleep_ms(1000)
        .run_other(&s.program)
        .write();
    // Both open the dependency file before either runs.
    drop(s.open());
    let (repo, dir, node) = (s.repo.path(), s.dir(), s.node.as_path());
    let results: Vec<TreeDeps> = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    deps_with(
                        repo,
                        dir,
                        (&slow, node),
                        &commit,
                        &Options::default(),
                        true,
                        None,
                    )
                })
            })
            .collect();
        calls
            .into_iter()
            .map(|c| c.join().unwrap().unwrap().unwrap())
            .collect()
    });
    assert_eq!(s.runs(), 1);
    assert_eq!(results[0], results[1]);
    assert_eq!(uses(&results[0], "b.py:caller"), ["a.py:target"]);
    s.assert_no_directory();
}

#[test]
fn a_cached_entry_that_does_not_decode_names_the_dependency_file() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    s.open()
        .put_positions(&s.key(&commit), b"\xffnot positions")
        .unwrap();
    let result = s.at(&commit, &Options::default(), true, None).unwrap();
    let Err(why @ Unavailable::Store { reason }) = &result else {
        panic!("{:?}", result.map(|_| ()))
    };
    assert_eq!(why.status(), "unavailable");
    let message = why.reason();
    assert!(
        message.starts_with("the dependency file cannot be used: "),
        "{message}"
    );
    assert!(message.ends_with(reason.as_str()), "{message}");
    assert!(message.contains("store.deps.db"), "{message}");
    // By its name: no path reaches the reason.
    assert!(
        !message.contains('/') && !message.contains(MAIN_SEPARATOR),
        "{message}"
    );
    assert_eq!(s.runs(), 0);
}

/// The dependency file, refusing every write.
struct Unwritable(SqliteDepsStore);

impl DepsStore for Unwritable {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.positions(key)
    }

    fn put_positions(&mut self, _: &DepsKey, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Invalid("refused by the test".to_string()))
    }

    fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.failure(key)
    }

    fn put_failure(&mut self, _: &DepsKey, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Invalid("refused by the test".to_string()))
    }

    fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.places(key, derived)
    }

    fn put_places(&mut self, _: &DepsKey, _: &[u8; 32], _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Invalid("refused by the test".to_string()))
    }

    fn forget_failures(&mut self, _: &Oid, _: &str) -> Result<u64, StoreError> {
        Err(StoreError::Invalid("refused by the test".to_string()))
    }

    fn file_name(&self) -> String {
        self.0.file_name()
    }
}

#[test]
fn a_dependency_file_that_cannot_be_written_is_unavailable_not_an_error() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&s.program, &s.node), None);
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let result = deps_at(
        &s.git_repo(),
        &mut Unwritable(s.open()),
        s.dir(),
        grammars(),
        &commit,
        python(),
        &Options::default(),
        &ask,
    )
    .unwrap();
    assert_eq!(
        result,
        Err(Unavailable::Store {
            reason: "invalid record: refused by the test".to_string()
        })
    );
    assert_eq!(
        result.unwrap_err().reason(),
        "the dependency file cannot be used: invalid record: refused by the test"
    );
    assert_eq!(s.runs(), 1);
    s.assert_no_directory();
}

#[test]
fn on_run_is_called_once_just_before_a_run_and_never_for_a_hit() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let other = {
        s.repo.write("c.py", "x = 1\n");
        s.resolve(&s.repo.commit("other tree"))
    };
    // The runs the indexer had made each time `on_run` was called.
    let calls = std::cell::RefCell::new(Vec::new());
    let on_run = || calls.borrow_mut().push(s.runs());
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&s.program, &s.node), None);
    let ask = |run: bool| Ask {
        run,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &on_run,
        on_again: &|_| {},
        leave_out: &[],
    };
    let at = |commit: &CommitId, run: bool| {
        deps_at(
            &s.git_repo(),
            &mut s.open(),
            s.dir(),
            grammars(),
            commit,
            python(),
            &Options::default(),
            &ask(run),
        )
        .unwrap()
    };
    assert!(at(&commit, true).is_ok());
    assert_eq!(*calls.borrow(), [0]);
    assert_eq!(s.runs(), 1);
    // Stored: no run, no call.
    assert!(at(&commit, true).is_ok());
    assert!(at(&commit, false).is_ok());
    assert_eq!(*calls.borrow(), [0]);
    // Not stored and not asked to run: no call.
    assert_eq!(at(&other, false), Err(Unavailable::NotStored));
    assert_eq!(*calls.borrow(), [0]);
    assert_eq!(s.runs(), 1);
}

#[test]
fn an_empty_half_has_no_definition() {
    let indexer = IndexerId {
        name: "scip-python".to_string(),
        version: "fake 1.0".to_string(),
        mode: "isolated".to_string(),
    };
    let empty = TreeDeps::empty("python", indexer.clone());
    assert_eq!(empty.language, "python");
    assert_eq!(empty.indexer, indexer);
    assert!(empty.files.is_empty());
    assert!(empty.graph.defs.is_empty());
    assert!(empty.meanings.is_empty());
    assert_eq!(empty.meanings_renamed, None);
    assert!(empty.not_covered.is_empty());
    assert_eq!(empty.graph.totals(), (0, 0));
}

#[test]
fn a_file_over_the_budget_makes_the_half_unavailable() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let spent = Options {
        file_budget_seconds: 0.0,
        ..Options::default()
    };
    let result = s.at(&commit, &spent, true, None).unwrap();
    let expected = Unavailable::OverFileBudget {
        path: Some("a.py".to_string()),
        seconds: 0.0,
    };
    assert_eq!(result, Err(expected.clone()));
    assert_eq!(expected.status(), "unavailable");
    assert_eq!(
        expected.reason(),
        "a.py took longer than 0 s to analyse; add it to .leyline/ignore, or raise \
         --file-budget"
    );
    // What the index says is valid whatever the budget: it was stored.
    assert!(s.is_stored(&commit));
    assert_eq!(s.runs(), 1);
    let unknown = Unavailable::OverFileBudget {
        path: None,
        seconds: 2.5,
    };
    assert_eq!(
        unknown.reason(),
        "the definitions took longer than 2.5 s to analyse; raise --file-budget"
    );
}

#[test]
fn the_positions_version_is_in_the_key() {
    let toml = python().deps_toml().unwrap();
    assert_ne!(key_config(toml, 1), key_config(toml, 2));
    assert_ne!(key_config(toml, 1), key_config("other", 1));
    assert_ne!(key_config(toml, 1), DepsConfig::fingerprint(toml));
}

/// A stand-in indexer named `name`: it answers its version as the fake does, logs each
/// run in the fake's log, and then does the steps `body` adds, in which
/// [`copy_index`] writes the index the tree's `.fake-index.pyi` names, as the fake does.
fn stand_in(s: &Setup, name: &str, body: impl FnOnce(&mut StandIn)) -> PathBuf {
    let mut stand_in = StandIn::new(s.tools.path(), name);
    stand_in
        .version("fake 1.0")
        .log(&s.tools.path().join("runs.log"));
    body(&mut stand_in);
    stand_in.write()
}

/// The step that writes the index the first line of the tree's `.fake-index.pyi` names
/// to the path after `--output`.
fn copy_index<'a>(s: &Setup, stand_in: &'a mut StandIn) -> &'a mut StandIn {
    stand_in.copy_index_plain(s.tools.path())
}

/// The path of `name` in the directory the stand-in runs in, as a script's `$PWD/name`.
fn in_cwd(name: &str) -> String {
    format!("{{cwd}}{MAIN_SEPARATOR}{name}")
}

/// The two lines of error output by which the indexer names `what` (a stand-in's text, in
/// which `{cwd}` is the directory it runs in) as a file it could not analyse, and its
/// failure.
fn naming(stand_in: &mut StandIn, what: &str) {
    stand_in
        .stderr(&format!("currentFilepath: '{what}',\n"))
        .stderr("  error: Error: boom\n")
        .exit(1);
}

/// A stand-in that, while a file `name` is in its working directory, names it as a file
/// it could not analyse and fails, and otherwise copies its index.
fn fails_on(s: &Setup, name: &str) -> PathBuf {
    stand_in(s, "fails-on", |b| {
        b.if_exists(Path::new(name), |b| naming(b, &in_cwd(name)));
        copy_index(s, b);
    })
}

/// A stand-in that always fails, its error output being `lines`.
fn always_fails(s: &Setup, lines: &[&str]) -> PathBuf {
    stand_in(s, "always-fails", |b| {
        for line in lines {
            b.stderr(&format!("{line}\n"));
        }
        b.exit(1);
    })
}

/// `a.py`, `b.py` and `.fake-index.pyi` naming `k`, with `extra` files of the text `x = 1`.
fn commit_with(s: &Setup, extra: &[&str]) -> CommitId {
    for path in extra {
        s.repo.write(path, "x = 1\n");
    }
    s.commit_ab("k")
}

fn not_covered(path: &str) -> NotCovered {
    NotCovered {
        path: path.to_string(),
        why: "Error: boom".to_string(),
    }
}

#[test]
fn a_file_the_indexer_names_is_left_out_and_the_run_repeated() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let program = fails_on(&s, "bad.py");
    let again = std::cell::RefCell::new(Vec::new());
    let first = s.call(&program, &commit, true, MINUTE, &again).unwrap();
    assert_eq!(s.runs(), 2);
    assert_eq!(*again.borrow(), ["bad.py"]);
    assert_eq!(first.not_covered, [not_covered("bad.py")]);
    // The engine still reads the file: it is in the syntactic half.
    let paths: Vec<&str> = first.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py", "bad.py"]);
    assert_eq!(uses(&first, "b.py:caller"), ["a.py:target"]);
    // Stored with the file not covered, under today's key, by no absolute path.
    let stored = s.open().positions(&s.key(&commit)).unwrap().unwrap();
    for dir in s.dir_spellings() {
        assert!(
            !stored.windows(dir.len()).any(|w| w == dir.as_bytes()),
            "{dir}"
        );
    }
    assert!(!s.is_remembered(&commit));
    s.assert_no_directory();
    let second = s.call(&program, &commit, true, MINUTE, &again).unwrap();
    assert_eq!(s.runs(), 2);
    assert_eq!(*again.borrow(), ["bad.py"]);
    assert_eq!(first, second);
}

#[test]
fn the_second_export_does_not_hold_the_file() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let seen = s.tools.path().join("seen");
    let program = stand_in(&s, "fails-or-copies", |b| {
        b.if_exists(Path::new("bad.py"), |b| naming(b, &in_cwd("bad.py")))
            .copy_tree(&seen);
        copy_index(&s, b);
    });
    let deps = s.run(&program, &commit).unwrap();
    assert_eq!(deps.not_covered, [not_covered("bad.py")]);
    assert_eq!(s.runs(), 2);
    let names: Vec<String> = files_under(&seen).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [".fake-index.pyi", "a.py", "b.py", "scip-pyrightconfig.json"]
    );
}

#[test]
fn six_named_files_are_a_failure_that_is_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    let six = ["c1.py", "c2.py", "c3.py", "c4.py", "c5.py", "c6.py"];
    let commit = commit_with(&s, &six);
    let program = stand_in(&s, "names-six", |b| {
        for f in six {
            b.if_exists(Path::new(f), |b| naming(b, &in_cwd(f)));
        }
        copy_index(&s, b);
    });
    let again = std::cell::RefCell::new(Vec::new());
    let result = s.call(&program, &commit, true, MINUTE, &again);
    let expected = Unavailable::CannotAnalyse {
        indexer: "scip-python".to_string(),
        files: six.iter().map(|f| f.to_string()).collect(),
        outside: false,
    };
    assert_eq!(result, Err(expected.clone()));
    assert_eq!(MAX_NOT_COVERED, 5);
    assert_eq!(s.runs(), 6);
    assert_eq!(*again.borrow(), six[..5]);
    assert_eq!(expected.status(), "unavailable");
    assert_eq!(
        expected.reason(),
        "scip-python could not analyse more than 5 files (c1.py, c2.py, c3.py, c4.py, c5.py, \
         c6.py)"
    );
    assert!(!s.is_stored(&commit));
    s.assert_no_directory();
    let next = s.run(&program, &commit);
    let remembered = Unavailable::Remembered {
        indexer: "scip-python".to_string(),
        detail: "it could not analyse more than 5 files (c1.py, c2.py, c3.py, c4.py, c5.py, \
                 c6.py)"
            .to_string(),
        over_budget: None,
        files: six.iter().map(|f| f.to_string()).collect(),
    };
    assert_eq!(next, Err(remembered.clone()));
    assert_eq!(remembered.status(), "unavailable");
    assert_eq!(
        remembered.reason(),
        "scip-python failed when it last ran on this tree: it could not analyse more than 5 \
         files (c1.py, c2.py, c3.py, c4.py, c5.py, c6.py)"
    );
    assert_eq!(s.runs(), 6);
}

#[test]
fn a_name_outside_the_export_is_a_failure() {
    // What the stand-in names (its text: `{cwd}` the directory it runs in, `{scratch}` the
    // absolute path of the scratch directory beside the export), what it is taken for,
    // and how many runs. An absolute name outside the export is given by its last part
    // only. None: the pattern stops at a single quote, so a name that holds one names
    // nothing, and the run is a plain failure.
    let cases: [(String, Option<&str>, usize); 7] = [
        ("/etc/passwd".to_string(), Some("passwd"), 1),
        (format!("{{scratch}}{MAIN_SEPARATOR}x.py"), Some("x.py"), 1),
        (in_cwd("../x.py"), Some("../x.py"), 1),
        (
            in_cwd("scip-pyrightconfig.json"),
            Some("scip-pyrightconfig.json"),
            1,
        ),
        (in_cwd("a\"b.py"), Some("a\"b.py"), 1),
        (in_cwd("a'b.py"), None, 1),
        // Named again once left out: no longer a file of the export.
        (in_cwd("bad.py"), Some("bad.py"), 2),
    ];
    for (named, name, runs) in cases {
        let s = Setup::new(&[("k", index_ab())]);
        let commit = commit_with(&s, &["bad.py", "a'b.py"]);
        let scratch = format!("{{cwd_parent}}{MAIN_SEPARATOR}scratch-{}", s.tree(&commit));
        let program = stand_in(&s, "names", |b| {
            naming(b, &named.replace("{scratch}", &scratch));
        });
        let result = s.run(&program, &commit);
        let (expected, detail, files) = match name {
            Some(name) => {
                let expected = Unavailable::CannotAnalyse {
                    indexer: "scip-python".to_string(),
                    files: vec![name.to_string()],
                    outside: true,
                };
                assert_eq!(
                    expected.reason(),
                    format!(
                        "scip-python could not analyse {name}, which is not a file of the export"
                    )
                );
                let detail =
                    format!("it could not analyse {name}, which is not a file of the export");
                (expected, detail, vec![name.to_string()])
            }
            None => {
                let expected = Unavailable::Failed {
                    indexer: "scip-python".to_string(),
                    reason: "error: Error: boom".to_string(),
                };
                (expected, "error: Error: boom".to_string(), Vec::new())
            }
        };
        assert_eq!(result, Err(expected.clone()), "{named}");
        assert_eq!(s.runs(), runs, "{named}");
        let reason = expected.reason();
        assert!(
            !reason
                .split(' ')
                .any(|word| word.starts_with(MAIN_SEPARATOR) || Path::new(word).is_absolute()),
            "{named}: {reason}"
        );
        let remembered = s.open().failure(&s.key(&commit)).unwrap().unwrap();
        let held = |text: &str| remembered.windows(text.len()).any(|w| w == text.as_bytes());
        for dir in s.dir_spellings() {
            assert!(!held(&dir), "{named}: {dir}");
        }
        for path in ["/etc".to_string(), format!("{MAIN_SEPARATOR}scratch-")] {
            assert!(!held(&path), "{named}: {path}");
        }
        assert!(!s.is_stored(&commit), "{named}");
        s.assert_no_directory();
        assert_eq!(
            s.run(&program, &commit),
            Err(Unavailable::Remembered {
                indexer: "scip-python".to_string(),
                detail,
                over_budget: None,
                files,
            }),
            "{named}"
        );
        assert_eq!(s.runs(), runs, "{named}");
    }
}

#[test]
fn a_plain_failure_is_remembered_and_not_run_again() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let program = always_fails(&s, &["Traceback:", "it went wrong", "}"]);
    let first = s.run(&program, &commit);
    assert_eq!(
        first,
        Err(Unavailable::Failed {
            indexer: "scip-python".to_string(),
            reason: "it went wrong".to_string(),
        })
    );
    assert_eq!(s.runs(), 1);
    let expected = Unavailable::Remembered {
        indexer: "scip-python".to_string(),
        detail: "it went wrong".to_string(),
        over_budget: None,
        files: Vec::new(),
    };
    assert_eq!(s.run(&program, &commit), Err(expected.clone()));
    assert_eq!(
        expected.reason(),
        "scip-python failed when it last ran on this tree: it went wrong"
    );
    assert_eq!(s.runs(), 1);
    // Another program under the same key is not run either.
    assert_eq!(s.run(&s.program, &commit), Err(expected));
    assert_eq!(s.runs(), 1);
}

#[test]
fn a_signalled_run_is_not_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    if !a_signal_can_end_a_program(s.tools.path()) {
        testing::cannot_here(
            "a_signalled_run_is_not_remembered",
            "the system has no signals, so no run is ended by one",
        );
        return;
    }
    let program = stand_in(&s, "killed", |b| {
        b.end_as_by_a_signal();
    });
    let first = s.run(&program, &commit);
    assert!(
        matches!(&first, Err(Unavailable::Failed { .. })),
        "{first:?}"
    );
    assert!(!s.is_remembered(&commit));
    s.assert_no_directory();
    let _ = s.run(&program, &commit);
    assert_eq!(s.runs(), 2);
}

#[test]
fn a_remembered_run_over_budget_runs_again_only_with_a_larger_budget() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let program = stand_in(&s, "slow", |b| {
        copy_index(&s, b.sleep_ms(2000));
    });
    let none = Default::default();
    let second = Duration::from_secs(1);
    assert_eq!(
        s.call(&program, &commit, true, second, &none),
        Err(Unavailable::OverBudget {
            indexer: "scip-python".to_string(),
            seconds: 1,
        })
    );
    assert_eq!(s.runs(), 1);
    let remembered = Unavailable::Remembered {
        indexer: "scip-python".to_string(),
        detail: "took longer than 1 s (--indexer-budget)".to_string(),
        over_budget: Some(1),
        files: Vec::new(),
    };
    assert_eq!(
        remembered.reason(),
        "scip-python took longer than 1 s when it last ran on this tree (--indexer-budget)"
    );
    // The same budget, or a smaller one: not run.
    for budget in [second, Duration::from_millis(500)] {
        assert_eq!(
            s.call(&program, &commit, true, budget, &none),
            Err(remembered.clone())
        );
    }
    assert_eq!(s.runs(), 1);
    // A larger one: run, stored, and the failure forgotten.
    let deps = s.call(&program, &commit, true, Duration::from_secs(30), &none);
    assert!(deps.is_ok(), "{deps:?}");
    assert_eq!(s.runs(), 2);
    assert!(s.is_stored(&commit));
    assert!(!s.is_remembered(&commit));
}

#[test]
fn two_processes_on_one_failing_tree_run_the_indexer_once() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    // A second to fail, so that the two calls overlap.
    let slow = stand_in(&s, "slow-fail", |b| {
        b.sleep_ms(1000).stderr("it went wrong\n").exit(1);
    });
    // Both open the dependency file before either runs.
    drop(s.open());
    let (repo, dir, node) = (s.repo.path(), s.dir(), s.node.as_path());
    let mut results: Vec<Unavailable> = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    deps_with(
                        repo,
                        dir,
                        (&slow, node),
                        &commit,
                        &Options::default(),
                        true,
                        None,
                    )
                })
            })
            .collect();
        calls
            .into_iter()
            .map(|c| c.join().unwrap().unwrap().unwrap_err())
            .collect()
    });
    results.sort_by_key(|why| matches!(why, Unavailable::Remembered { .. }));
    assert_eq!(s.runs(), 1);
    assert_eq!(
        results,
        [
            Unavailable::Failed {
                indexer: "scip-python".to_string(),
                reason: "it went wrong".to_string(),
            },
            Unavailable::Remembered {
                indexer: "scip-python".to_string(),
                detail: "it went wrong".to_string(),
                over_budget: None,
                files: Vec::new(),
            },
        ]
    );
    s.assert_no_directory();
}

#[test]
fn the_error_output_is_kept_beside_the_dependency_file() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let errors = s.dir().join(format!("errors-{}.txt", s.tree(&commit)));
    let program = always_fails(&s, &["first", "it went wrong"]);
    let _ = s.run(&program, &commit);
    assert_eq!(
        std::fs::read_to_string(&errors).unwrap(),
        "first\nit went wrong\n"
    );
    // After a run that left a file out: that run's error output.
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let errors = s.dir().join(format!("errors-{}.txt", s.tree(&commit)));
    let deps = s.run(&fails_on(&s, "bad.py"), &commit).unwrap();
    assert_eq!(deps.not_covered, [not_covered("bad.py")]);
    let kept = std::fs::read_to_string(&errors).unwrap();
    // The stand-in names the file by its absolute path, with the system's separator.
    let named = kept
        .strip_prefix("currentFilepath: '")
        .and_then(|rest| rest.split_once("',"))
        .map(|(path, _)| path);
    assert!(
        named.is_some_and(|path| Path::new(path).is_absolute()),
        "{kept}"
    );
    assert!(
        kept.ends_with(&format!("{MAIN_SEPARATOR}bad.py',\n  error: Error: boom\n")),
        "{kept}"
    );
}

/// A failing run that wrote no error output removes the file of the run before, so that
/// `index --deps` never names the error output of another run.
#[test]
fn a_failing_run_with_no_error_output_removes_the_file() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let errors = s.dir().join(format!("errors-{}.txt", s.tree(&commit)));
    if !a_signal_can_end_a_program(s.tools.path()) {
        testing::cannot_here(
            "a_failing_run_with_no_error_output_removes_the_file",
            "the system has no signals, so no run is ended by one",
        );
        return;
    }
    // Neither is remembered: a signal ends both.
    let noisy = stand_in(&s, "noisy-killed", |b| {
        b.stderr("it went wrong\n").end_as_by_a_signal();
    });
    let _ = s.run(&noisy, &commit);
    assert_eq!(std::fs::read_to_string(&errors).unwrap(), "it went wrong\n");
    let quiet = stand_in(&s, "quiet-killed", |b| {
        b.end_as_by_a_signal();
    });
    let _ = s.run(&quiet, &commit);
    assert_eq!(s.runs(), 2);
    assert!(!errors.exists());
}

#[test]
fn not_asked_to_run_says_not_stored_whatever_is_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let program = always_fails(&s, &["it went wrong"]);
    let none = Default::default();
    assert!(s.call(&program, &commit, true, MINUTE, &none).is_err());
    assert!(s.is_remembered(&commit));
    assert_eq!(
        s.call(&program, &commit, false, MINUTE, &none),
        Err(Unavailable::NotStored)
    );
    assert_eq!(s.runs(), 1);
}

#[test]
fn a_named_file_the_engine_does_not_read_is_left_out_and_not_listed() {
    let big = format!(
        "def big():\n    return 1\n#{}\n",
        "x".repeat(MAX_FILE_BYTES as usize)
    );
    let s = Setup::new(&[("k", index_ab())]);
    s.repo.write("big.py", &big);
    let commit = s.commit_ab("k");
    let again = std::cell::RefCell::new(Vec::new());
    let deps = s
        .call(&fails_on(&s, "big.py"), &commit, true, MINUTE, &again)
        .unwrap();
    assert_eq!(s.runs(), 2);
    assert_eq!(*again.borrow(), ["big.py"]);
    assert!(deps.not_covered.is_empty());
    assert_eq!(uses(&deps, "b.py:caller"), ["a.py:target"]);
}

#[test]
fn a_failure_that_cannot_be_remembered_is_unavailable_for_the_store() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let program = always_fails(&s, &["it went wrong"]);
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&program, &s.node), None);
    let ask = Ask {
        run: true,
        budget: MINUTE,
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let result = deps_at(
        &s.git_repo(),
        &mut Unwritable(s.open()),
        s.dir(),
        grammars(),
        &commit,
        python(),
        &Options::default(),
        &ask,
    )
    .unwrap();
    assert_eq!(
        result,
        Err(Unavailable::Store {
            reason: "invalid record: refused by the test".to_string()
        })
    );
    assert_eq!(s.runs(), 1);
    assert!(!s.is_remembered(&commit));
    s.assert_no_directory();
}

/// A program that could not be started is the engine's failure around the run, not the
/// indexer's: not remembered. The stand-in takes away its own right to run and then
/// answers its version, so that the run cannot start it.
#[test]
fn a_run_that_could_not_be_started_is_not_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    // Asked anything else it fails; but once asked its version, it cannot be started.
    let program = StandIn::new(s.tools.path(), "unstartable")
        .drop_own_right_to_run()
        .version("fake 1.0")
        .exit(1)
        .write();
    let result = s.run(&program, &commit);
    if testing::mode_of(&program).unwrap().is_none() {
        testing::cannot_here(
            "a_run_that_could_not_be_started_is_not_remembered",
            "files have no mode, so a program cannot take away its own right to run",
        );
        return;
    }
    let Err(Unavailable::Failed { reason, .. }) = &result else {
        panic!("{result:?}")
    };
    assert!(reason.contains("ermission denied"), "{reason}");
    assert!(!s.is_remembered(&commit));
    s.assert_no_directory();
    // Executable again and asked again, it is run again: the same failure, not a
    // remembered one.
    testing::set_mode(&program, 0o755).unwrap();
    let again = s.run(&program, &commit);
    assert!(
        matches!(&again, Err(Unavailable::Failed { .. })),
        "{again:?}"
    );
    assert!(!s.is_remembered(&commit));
}

/// A stand-in that copies the directory it runs in to `seen` and then copies its index.
fn copies_to(s: &Setup, seen: &Path) -> PathBuf {
    stand_in(s, "copies-to", |b| {
        copy_index(s, b.copy_tree(seen));
    })
}

/// The names of the files under `dir`, by their paths from it.
fn names_under(dir: &Path) -> Vec<String> {
    files_under(dir).into_iter().map(|(n, _)| n).collect()
}

fn ignoring(patterns: &str) -> Options {
    Options {
        ignore: IgnoreSet::parse(patterns).unwrap(),
        ..Options::default()
    }
}

/// `paths` asked to be left out, each with the why `why`.
fn asked(paths: &[&str], why: &str) -> Vec<(String, String)> {
    paths
        .iter()
        .map(|p| (p.to_string(), why.to_string()))
        .collect()
}

const MATCH: &str = "left out to match the other revision";

/// The key of `commit` with the files `ignored` and those `asked` for left out by request.
fn key_without(s: &Setup, commit: &CommitId, ignored: &[&str], asked: &[&str]) -> DepsKey {
    let mut key = s.key(commit);
    let owned = |paths: &[&str]| -> Vec<String> { paths.iter().map(|p| p.to_string()).collect() };
    key.config = key_config_without(key.config, &owned(ignored), &owned(asked));
    key
}

fn is_stored_under(s: &Setup, key: &DepsKey) -> bool {
    s.open().positions(key).unwrap().is_some()
}

#[test]
fn an_ignored_file_is_not_exported() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["vendor/x.py"]);
    let seen = s.tools.path().join("seen");
    let deps = s
        .leaving_out(&copies_to(&s, &seen), &commit, &ignoring("vendor/\n"), &[])
        .unwrap();
    assert_eq!(
        names_under(&seen),
        [".fake-index.pyi", "a.py", "b.py", "scip-pyrightconfig.json"]
    );
    // Ignored, the file is not read either, and not recorded as not covered.
    let paths: Vec<&str> = deps.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py"]);
    assert!(deps.not_covered.is_empty());
    assert_eq!(s.runs(), 1);
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &["vendor/x.py"], &[])
    ));
    assert!(!s.is_stored(&commit));
}

#[test]
fn the_key_is_today_s_when_nothing_is_left_out() {
    let config = key_config(python().deps_toml().unwrap(), POSITIONS_VERSION);
    assert_eq!(key_config_without(config, &[], &[]), config);
    let owned = |paths: &[&str]| -> Vec<String> { paths.iter().map(|p| p.to_string()).collect() };
    let both = |ignored: &[&str], asked: &[&str]| {
        key_config_without(config, &owned(ignored), &owned(asked))
    };
    for as_asked in [false, true] {
        let one = |p: &[&str]| if as_asked { both(&[], p) } else { both(p, &[]) };
        assert_ne!(one(&["x.py"]), config);
        assert_eq!(one(&["b.py", "a.py"]), one(&["a.py", "b.py", "a.py"]));
        assert_ne!(one(&["a.py", "b.py"]), one(&["a.pyb.py"]));
        assert_ne!(one(&["a.py"]), one(&["b.py"]));
    }
    // A file ignored and the same file asked for are two keys, and each list is under
    // its own count.
    assert_ne!(both(&["x.py"], &[]), both(&[], &["x.py"]));
    assert_ne!(both(&["a.py", "b.py"], &[]), both(&["a.py"], &["b.py"]));

    let s = Setup::new(&[("k", index_ab())]);
    s.repo.write("README.md", "hello\n");
    let commit = s.commit_ab("k");
    s.deps(&commit);
    assert_eq!(s.runs(), 1);
    // An ignore set that matches no file the export holds, and paths asked to be left out
    // that are no such file, leave nothing out: today's key, and no second run.
    let deps = s
        .leaving_out(
            &s.program,
            &commit,
            &ignoring("README.md\nnowhere/\n"),
            &asked(&["README.md", "nowhere.py", "sub"], MATCH),
        )
        .unwrap();
    assert_eq!(s.runs(), 1);
    assert!(deps.not_covered.is_empty());
    assert_eq!(uses(&deps, "b.py:caller"), ["a.py:target"]);
}

#[test]
fn changing_what_is_ignored_runs_again_and_keeps_both() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["c1.py", "c2.py"]);
    let (first, second) = (ignoring("c1.py\n"), ignoring("c2.py\n"));
    s.leaving_out(&s.program, &commit, &first, &[]).unwrap();
    assert_eq!(s.runs(), 1);
    s.leaving_out(&s.program, &commit, &second, &[]).unwrap();
    assert_eq!(s.runs(), 2);
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &["c1.py"], &[])
    ));
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &["c2.py"], &[])
    ));
    s.leaving_out(&s.program, &commit, &first, &[]).unwrap();
    s.leaving_out(&s.program, &commit, &second, &[]).unwrap();
    assert_eq!(s.runs(), 2);
}

#[test]
fn a_file_asked_to_be_left_out_is_not_covered_with_its_why() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let seen = s.tools.path().join("seen");
    let program = copies_to(&s, &seen);
    let deps = s
        .leaving_out(
            &program,
            &commit,
            &Options::default(),
            &asked(&["bad.py"], MATCH),
        )
        .unwrap();
    let expected = NotCovered {
        path: "bad.py".to_string(),
        why: MATCH.to_string(),
    };
    assert_eq!(deps.not_covered, [expected]);
    assert_eq!(
        names_under(&seen),
        [".fake-index.pyi", "a.py", "b.py", "scip-pyrightconfig.json"]
    );
    // The engine still reads it.
    let paths: Vec<&str> = deps.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py", "bad.py"]);
    assert_eq!(s.runs(), 1);
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &[], &["bad.py"])
    ));
    assert!(!s.is_stored(&commit));
    // Asked again, the same answer from what is stored.
    let again = s
        .leaving_out(
            &program,
            &commit,
            &Options::default(),
            &asked(&["bad.py"], MATCH),
        )
        .unwrap();
    assert_eq!(s.runs(), 1);
    assert_eq!(deps, again);
}

#[test]
fn left_out_by_request_does_not_count_towards_five() {
    let s = Setup::new(&[("k", index_ab())]);
    let named = ["c1.py", "c2.py", "c3.py", "c4.py", "c5.py"];
    let requested = ["d1.py", "d2.py", "d3.py", "d4.py", "d5.py"];
    let all: Vec<&str> = named.iter().chain(&requested).copied().collect();
    let commit = commit_with(&s, &all);
    let program = stand_in(&s, "names-five", |b| {
        for f in &all {
            b.if_exists(Path::new(f), |b| naming(b, &in_cwd(f)));
        }
        copy_index(&s, b);
    });
    let deps = s
        .leaving_out(
            &program,
            &commit,
            &Options::default(),
            &asked(&requested, MATCH),
        )
        .unwrap();
    assert_eq!(s.runs(), 6);
    let mut expected: Vec<NotCovered> = requested
        .iter()
        .map(|p| NotCovered {
            path: p.to_string(),
            why: MATCH.to_string(),
        })
        .collect();
    expected.extend(named.iter().map(|p| not_covered(p)));
    assert_eq!(deps.not_covered, expected);
}

/// A half made with a file ignored does not answer for the same file asked for: the
/// first records nothing, the second records it as not covered.
#[test]
fn a_file_ignored_then_asked_for_runs_again_and_is_recorded() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let ignored = s
        .leaving_out(&s.program, &commit, &ignoring("bad.py\n"), &[])
        .unwrap();
    assert!(ignored.not_covered.is_empty());
    assert_eq!(s.runs(), 1);
    let deps = s
        .leaving_out(
            &s.program,
            &commit,
            &Options::default(),
            &asked(&["bad.py"], MATCH),
        )
        .unwrap();
    assert_eq!(s.runs(), 2);
    assert_eq!(
        deps.not_covered,
        [NotCovered {
            path: "bad.py".to_string(),
            why: MATCH.to_string(),
        }]
    );
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &["bad.py"], &[])
    ));
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &[], &["bad.py"])
    ));
}

/// A file both ignored and asked for is ignored: left out, not recorded, and in the key
/// as an ignored file alone.
#[test]
fn a_file_both_ignored_and_asked_for_is_ignored() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let seen = s.tools.path().join("seen");
    let deps = s
        .leaving_out(
            &copies_to(&s, &seen),
            &commit,
            &ignoring("bad.py\n"),
            &asked(&["bad.py"], MATCH),
        )
        .unwrap();
    assert!(deps.not_covered.is_empty());
    assert_eq!(
        names_under(&seen),
        [".fake-index.pyi", "a.py", "b.py", "scip-pyrightconfig.json"]
    );
    assert_eq!(s.runs(), 1);
    assert!(is_stored_under(
        &s,
        &key_without(&s, &commit, &["bad.py"], &[])
    ));
    // The same call again answers from what is stored, and so does the ignore set alone.
    s.leaving_out(&s.program, &commit, &ignoring("bad.py\n"), &[])
        .unwrap();
    assert_eq!(s.runs(), 1);
}

/// The dependency file, keeping the last table of names written to it, and refusing to
/// read what the index says or the table when asked to.
struct Watched {
    deps: SqliteDepsStore,
    refuse_half: bool,
    refuse_table: bool,
    /// The key, the `derived` and the bytes of the last table written.
    put: Option<(DepsKey, [u8; 32], Vec<u8>)>,
}

impl Watched {
    fn new(s: &Setup) -> Watched {
        Watched {
            deps: s.open(),
            refuse_half: false,
            refuse_table: false,
            put: None,
        }
    }
}

fn refused() -> StoreError {
    StoreError::Invalid("refused by the test".to_string())
}

impl DepsStore for Watched {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        if self.refuse_half {
            return Err(refused());
        }
        self.deps.positions(key)
    }

    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.deps.put_positions(key, bytes)
    }

    fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        if self.refuse_half {
            return Err(refused());
        }
        self.deps.failure(key)
    }

    fn put_failure(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.deps.put_failure(key, bytes)
    }

    fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError> {
        if self.refuse_table {
            return Err(refused());
        }
        self.deps.places(key, derived)
    }

    fn put_places(
        &mut self,
        key: &DepsKey,
        derived: &[u8; 32],
        bytes: &[u8],
    ) -> Result<(), StoreError> {
        self.put = Some((key.clone(), *derived, bytes.to_vec()));
        self.deps.put_places(key, derived, bytes)
    }

    fn forget_failures(&mut self, tree: &Oid, language: &str) -> Result<u64, StoreError> {
        self.deps.forget_failures(tree, language)
    }

    fn file_name(&self) -> String {
        self.deps.file_name()
    }
}

/// `places_at` on `deps` with the fake indexer, `options` and `fresh`, asked to run or not.
fn places_in<D: DepsStore>(
    s: &Setup,
    deps: &mut D,
    commit: &CommitId,
    options: &Options,
    run: bool,
    fresh: bool,
) -> Result<TreePlaces, Unavailable> {
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&s.program, &s.node), None);
    let ask = Ask {
        run,
        budget: MINUTE,
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    places_at(
        &s.git_repo(),
        deps,
        s.dir(),
        grammars(),
        commit,
        python(),
        options,
        &ask,
        fresh,
    )
    .unwrap()
}

/// [`places_in`] on the dependency file, asked to run: the table and how it was had.
fn places(s: &Setup, commit: &CommitId, options: &Options, fresh: bool) -> (Places, Kept) {
    let got = places_in(s, &mut s.open(), commit, options, true, fresh).unwrap();
    (got.places, got.kept)
}

#[test]
fn a_second_call_reads_the_kept_table() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let (first, kept) = places(&s, &commit, &Options::default(), false);
    assert_eq!(kept, Kept::Derived);
    assert!(first.id("b.py:caller").is_some());
    assert_eq!(s.runs(), 1);
    // What the index says cannot be read, nor may the indexer run: the table alone answers,
    // and nothing is parsed, which is done only against what the index says.
    let mut half_refused = Watched {
        refuse_half: true,
        ..Watched::new(&s)
    };
    let second = places_in(
        &s,
        &mut half_refused,
        &commit,
        &Options::default(),
        false,
        false,
    )
    .unwrap();
    assert_eq!(second.kept, Kept::Read);
    assert_eq!(second.places, first);
    assert_eq!(half_refused.put, None);
    assert_eq!(s.runs(), 1);
}

#[test]
fn fresh_derives_again() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let (first, _) = places(&s, &commit, &Options::default(), false);
    let (again, kept) = places(&s, &commit, &Options::default(), true);
    assert_eq!(kept, Kept::Derived);
    assert_eq!(again, first);
    assert_eq!(s.runs(), 1);
    assert_eq!(
        places(&s, &commit, &Options::default(), false).1,
        Kept::Read
    );
}

#[test]
fn another_tree_derives_again() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    places(&s, &commit, &Options::default(), false);
    let other = commit_with(&s, &["c.py"]);
    let (table, kept) = places(&s, &other, &Options::default(), false);
    assert_eq!(kept, Kept::Derived);
    assert!(table.files.iter().any(|f| f.path == "c.py"));
}

#[test]
fn another_file_budget_derives_again() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let (first, _) = places(&s, &commit, &Options::default(), false);
    let slower = Options {
        file_budget_seconds: 20.0,
        ..Options::default()
    };
    let (again, kept) = places(&s, &commit, &slower, false);
    assert_eq!(kept, Kept::Derived);
    assert_eq!(again, first);
    // The positions' key is the same: the indexer does not run again.
    assert_eq!(s.runs(), 1);
    assert_eq!(places(&s, &commit, &slower, false).1, Kept::Read);
}

#[test]
fn an_ignored_file_is_in_unread() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["vendor/x.py"]);
    let (table, kept) = places(&s, &commit, &ignoring("vendor/\n"), false);
    assert_eq!(kept, Kept::Derived);
    assert_eq!(table.unread, ["vendor/x.py"]);
    let paths: Vec<&str> = table.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py"]);
    let (all, _) = places(&s, &commit, &Options::default(), false);
    assert!(all.unread.is_empty());
}

#[test]
fn damaged_kept_bytes_are_derived_again_and_replaced() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let mut watched = Watched::new(&s);
    let first = places_in(&s, &mut watched, &commit, &Options::default(), true, false).unwrap();
    let (key, derived, bytes) = watched.put.take().unwrap();
    drop(watched);
    s.open()
        .put_places(&key, &derived, &bytes[..bytes.len() / 2])
        .unwrap();
    let (again, kept) = places(&s, &commit, &Options::default(), false);
    assert_eq!(kept, Kept::Derived);
    assert_eq!(again, first.places);
    assert_eq!(
        s.open().places(&key, &derived).unwrap(),
        Some(bytes.clone())
    );
    assert_eq!(
        places(&s, &commit, &Options::default(), false).1,
        Kept::Read
    );
    assert_eq!(s.runs(), 1);
}

/// A table found under what it is kept under, but written in an older encoding, is
/// derived again from the stored index: the indexer does not run. A table kept before
/// names had kinds is not even found, since what a table is kept under holds
/// [`PLACES_VERSION`](sorcerer_leyline_deps::PLACES_VERSION); the row here is the other
/// way a table can be old.
#[test]
fn a_table_kept_under_an_older_version_is_derived_again_without_the_indexer() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let mut watched = Watched::new(&s);
    places_in(&s, &mut watched, &commit, &Options::default(), true, false).unwrap();
    let (key, derived, mut bytes) = watched.put.take().unwrap();
    drop(watched);
    bytes[0] = 1;
    s.open().put_places(&key, &derived, &bytes).unwrap();
    let got = places_in(
        &s,
        &mut s.open(),
        &commit,
        &Options::default(),
        false,
        false,
    )
    .unwrap();
    assert_eq!(got.kept, Kept::Derived);
    let kinds: Vec<Kind> = got.places.names.iter().map(|name| name.kind).collect();
    assert!(kinds.contains(&Kind::Import), "{kinds:?}");
    assert!(kinds.contains(&Kind::Call), "{kinds:?}");
    assert_eq!(s.runs(), 1);
}

#[test]
fn no_half_no_table() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let result = places_in(
        &s,
        &mut s.open(),
        &commit,
        &Options::default(),
        false,
        false,
    );
    assert_eq!(result.map(|_| ()), Err(Unavailable::NotStored));
    assert_eq!(s.runs(), 0);
}

#[test]
fn a_store_error_on_the_table_is_not_a_failure() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    // What the index says is stored; the table cannot be written.
    s.deps(&commit);
    for _ in 0..2 {
        let got = places_in(
            &s,
            &mut Unwritable(s.open()),
            &commit,
            &Options::default(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(got.kept, Kept::Derived);
        assert!(got.places.id("b.py:caller").is_some());
    }
    // A table kept that cannot be read.
    let (kept_table, _) = places(&s, &commit, &Options::default(), false);
    let mut table_refused = Watched {
        refuse_table: true,
        ..Watched::new(&s)
    };
    let got = places_in(
        &s,
        &mut table_refused,
        &commit,
        &Options::default(),
        true,
        false,
    )
    .unwrap();
    assert_eq!(got.kept, Kept::Derived);
    assert_eq!(got.places, kept_table);
    assert_eq!(s.runs(), 1);
}

/// `positions_at` for `commit`, run with the indexer `program`.
fn positions_with(
    s: &Setup,
    program: &Path,
    commit: &CommitId,
    run: bool,
) -> Result<TreePositions, Unavailable> {
    let find = |config: &DepsConfig| find_in(config, None, &env_for(program, &s.node), None);
    let ask = Ask {
        run,
        budget: MINUTE,
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    positions_at(
        &s.git_repo(),
        &mut s.open(),
        s.dir(),
        commit,
        python(),
        &Options::default(),
        &ask,
    )
    .unwrap()
}

#[test]
fn positions_at_gives_the_stored_row_and_runs_once() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["bad.py"]);
    let program = fails_on(&s, "bad.py");
    let first = positions_with(&s, &program, &commit, true).unwrap();
    assert_eq!(s.runs(), 2);
    let second = positions_with(&s, &program, &commit, true).unwrap();
    assert_eq!(s.runs(), 2);
    assert_eq!(first, second);
    assert_eq!(first.not_covered, [not_covered("bad.py")]);
    assert_eq!(first.indexer.name, "scip-python");
    assert_eq!(first.indexer.version, "fake 1.0");
    assert_eq!(first.indexer.mode, "isolated");
    // It is the row `deps_at` reads, as the store holds it.
    let stored = s.open().positions(&s.key(&commit)).unwrap().unwrap();
    assert_eq!(
        sorcerer_leyline_deps::testing::stored_positions(&stored),
        Ok(first.positions.clone())
    );
    assert!(!first.positions.definitions.is_empty());
    // Asked not to run, with nothing stored for another tree, it is unavailable.
    let other = s.resolve(&s.repo.write("c.py", "y = 2\n").commit("c"));
    assert_eq!(
        positions_with(&s, &program, &other, false),
        Err(Unavailable::NotStored)
    );
    assert_eq!(s.runs(), 2);
}

/// What the index says beyond references changes no answer about a commit.
#[test]
fn a_commit_is_read_as_before() {
    let files = [("a.py", A), ("b.py", B)];
    let plain = FakeIndex::new(python(), &files).refer(At("b.py", "target", 2), "a.py:target");
    let rich = FakeIndex::new(python(), &files)
        .refer(At("b.py", "target", 2), "a.py:target")
        .define(At("b.py", "missing", 1), "b.py:ghost")
        .implements("b.py:caller", "a.py:target")
        .implements_outside("b.py:other", "builtins/object#");
    assert_ne!(plain.scip(), rich.scip());
    let read = |index: Vec<u8>| {
        let s = Setup::new(&[("k", index)]);
        let commit = s.commit_ab("k");
        s.deps(&commit)
    };
    assert_eq!(read(plain.scip()), read(rich.scip()));
}

/// `a.py` as an edit makes it: a longer first line.
const A_EDITED: &str = "def target():\n    return 12345\n\n\ndef extra():\n    return 2\n";

/// The index of `a.py` as `A_EDITED` and `b.py` as `B`.
fn index_edited() -> Vec<u8> {
    FakeIndex::new(python(), &[("a.py", A_EDITED), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip()
}

/// The edits that give `a.py` the text `A_EDITED`.
fn edit_a() -> std::collections::BTreeMap<String, Vec<u8>> {
    [("a.py".to_string(), A_EDITED.as_bytes().to_vec())].into()
}

/// `edited_tree` for `commit`, run with the indexer `program`.
fn edited_tree_with(
    s: &Setup,
    program: &Path,
    commit: &CommitId,
    edits: &std::collections::BTreeMap<String, Vec<u8>>,
    left_out: &[NotCovered],
) -> Result<Result<Edited, Unavailable>, Error> {
    let find = |config: &DepsConfig| find_in(config, None, &env_for(program, &s.node), None);
    let ask = Ask {
        run: true,
        budget: MINUTE,
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    edited_tree(
        &s.git_repo(),
        s.dir(),
        grammars(),
        commit,
        python(),
        &Options::default(),
        &ask,
        edits,
        left_out,
    )
}

/// What `edited_tree` says by position for `commit`, run with the indexer `program`.
fn edited_with(
    s: &Setup,
    program: &Path,
    commit: &CommitId,
    edits: &std::collections::BTreeMap<String, Vec<u8>>,
    left_out: &[NotCovered],
) -> Result<Result<sorcerer_leyline_deps::Positions, Unavailable>, Error> {
    edited_tree_with(s, program, commit, edits, left_out)
        .map(|edited| edited.map(|edited| edited.positions))
}

#[test]
fn an_edited_tree_is_indexed_with_its_own_bytes() {
    let s = Setup::new(&[("k", index_ab()), ("e", index_edited())]);
    s.repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let commit = s.commit_ab("k");
    let got = edited_with(&s, &s.program, &commit, &edit_a(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(s.runs(), 1);
    // What a commit holding the edited text says of it, from the same index.
    let t = Setup::new(&[("k", index_edited())]);
    t.repo
        .write("a.py", A_EDITED)
        .write("b.py", B)
        .write(".fake-index.pyi", "k\n");
    let expected = positions_with(&t, &t.program, &t.resolve(&t.repo.commit("e")), true).unwrap();
    assert_eq!(got, expected.positions);
    // It is not what the commit says of its own bytes.
    let own = positions_with(&s, &s.program, &commit, true).unwrap();
    assert_ne!(got, own.positions);
}

#[test]
fn a_file_left_out_is_not_exported() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = commit_with(&s, &["x.py"]);
    let seen = s.tools.path().join("seen");
    // Each run adds a line to `seen`: `no` when the export it runs in does not hold `x.py`
    // (it was left out), `yes` when it does.
    let program = stand_in(&s, "looks", |b| {
        copy_index(&s, b.record_exists(Path::new("x.py"), &seen));
    });
    edited_with(&s, &program, &commit, &edit_a(), &[not_covered("x.py")])
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), "no\n");
    std::fs::remove_file(&seen).unwrap();
    // Without being left out it is there.
    edited_with(&s, &program, &commit, &edit_a(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), "yes\n");
    // A path to edit that the export does not hold is an error.
    let missing = edited_with(&s, &program, &commit, &edit_a(), &[not_covered("a.py")]);
    assert!(matches!(missing, Err(Error::Export(_))), "{missing:?}");
    s.assert_no_directory();
}

#[test]
fn nothing_is_stored_for_an_edited_tree() {
    let s = Setup::new(&[("k", index_ab()), ("e", index_edited())]);
    s.repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let commit = s.commit_ab("k");
    edited_with(&s, &s.program, &commit, &edit_a(), &[])
        .unwrap()
        .unwrap();
    assert!(!s.is_stored(&commit));
    assert!(!s.is_remembered(&commit));
    assert_eq!(s.runs(), 1);
    // The commit's own answer is the commit's, and runs.
    let own = positions_with(&s, &s.program, &commit, true).unwrap();
    assert_eq!(s.runs(), 2);
    assert!(s.is_stored(&commit));
    let again = edited_with(&s, &s.program, &commit, &edit_a(), &[])
        .unwrap()
        .unwrap();
    assert_ne!(again, own.positions);
    assert_eq!(positions_with(&s, &s.program, &commit, false).unwrap(), own);
    assert_eq!(s.runs(), 3);
}

#[test]
fn a_failed_run_is_not_remembered() {
    let s = Setup::new(&[("k", index_ab())]);
    s.repo.write(".fake-fails.pyi", "a.py\n");
    let commit = s.commit_ab("k");
    let picky = sorcerer_leyline_testkit::picky_indexer(s.tools.path(), &[]);
    let expected = Unavailable::CannotAnalyse {
        indexer: "scip-python".to_string(),
        files: vec!["a.py".to_string()],
        outside: false,
    };
    let first = edited_with(&s, &picky, &commit, &edit_a(), &[]).unwrap();
    assert_eq!(first, Err(expected.clone()));
    assert_eq!(s.runs(), 1);
    let second = edited_with(&s, &picky, &commit, &edit_a(), &[]).unwrap();
    assert_eq!(second, Err(expected));
    assert_eq!(s.runs(), 2);
    assert!(!s.is_remembered(&commit));
    assert!(!s.is_stored(&commit));
}

#[test]
fn the_directories_are_removed() {
    let s = Setup::new(&[("k", index_ab())]);
    s.repo.write(".fake-fails.pyi", "b.py\n");
    let commit = s.commit_ab("k");
    // While it runs, the directories are there, beside the commit's names.
    let during = s.tools.path().join("during");
    let program = stand_in(&s, "lists", |b| {
        copy_index(&s, b.record_listing(s.dir(), &during));
    });
    edited_with(&s, &program, &commit, &edit_a(), &[])
        .unwrap()
        .unwrap();
    let tree = s.tree(&commit);
    let listed = std::fs::read_to_string(&during).unwrap();
    assert!(
        listed.contains(&format!("export-edited-{tree}")),
        "{listed}"
    );
    assert!(
        listed.contains(&format!("scratch-edited-{tree}")),
        "{listed}"
    );
    assert!(!listed.contains(&format!("export-{tree}")), "{listed}");
    s.assert_no_directory();
    // And after a failure.
    let picky = sorcerer_leyline_testkit::picky_indexer(s.tools.path(), &[]);
    let failed = edited_with(&s, &picky, &commit, &edit_a(), &[]).unwrap();
    assert!(failed.is_err());
    s.assert_no_directory();
}

/// `b.py` as an edit makes it: `other` now calls `extra`, which `a.py` as `A_EDITED`
/// defines.
const B_EDITED: &str = "from a import target, extra\n\n\ndef caller():\n    return target()\n\n\ndef other():\n    return extra()\n";

/// The index of `a.py` as `A_EDITED` and `b.py` as `B_EDITED`.
fn index_edited_two() -> Vec<u8> {
    FakeIndex::new(python(), &[("a.py", A_EDITED), ("b.py", B_EDITED)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .refer(At("b.py", "extra", 2), "a.py:extra")
        .scip()
}

/// The edits that give `a.py` the text `A_EDITED` and `b.py` the text `B_EDITED`.
fn edit_two() -> std::collections::BTreeMap<String, Vec<u8>> {
    [
        ("a.py".to_string(), A_EDITED.as_bytes().to_vec()),
        ("b.py".to_string(), B_EDITED.as_bytes().to_vec()),
    ]
    .into()
}

/// The addresses `address` uses in `graph`.
fn uses_of(graph: &sorcerer_leyline_deps::Graph, address: &str) -> Vec<String> {
    let at = graph
        .defs
        .iter()
        .position(|d| d.address == address)
        .unwrap();
    graph.uses[at]
        .iter()
        .map(|&d| graph.defs[d as usize].address.clone())
        .collect()
}

#[test]
fn the_graph_of_an_edited_tree_is_that_of_the_commit_it_would_be() {
    let s = Setup::new(&[("k", index_ab()), ("e", index_edited_two())]);
    s.repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let commit = s.commit_ab("k");
    let got = edited_tree_with(&s, &s.program, &commit, &edit_two(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(s.runs(), 1);
    assert_eq!(uses_of(&got.graph, "b.py:other"), ["a.py:extra"]);
    // What a commit holding the edited text, and the same other files, makes of the
    // same index.
    let t = Setup::new(&[("k", index_edited_two())]);
    t.repo
        .write("a.py", A_EDITED)
        .write("b.py", B_EDITED)
        .write(".fake-index.pyi", "k\n")
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let second = t.resolve(&t.repo.commit("edited"));
    let expected = t.deps(&second);
    assert_eq!(got.graph, expected.graph);
    assert_eq!(
        got.positions,
        positions_with(&t, &t.program, &second, false)
            .unwrap()
            .positions
    );
    // It is not the graph of the commit's own bytes.
    let own = s.deps(&commit);
    assert_ne!(got.graph, own.graph);
    assert!(uses_of(&own.graph, "b.py:other").is_empty());
}

#[test]
fn no_edits_give_the_commits_graph() {
    let s = Setup::new(&[("k", index_ab())]);
    s.repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "k\n");
    let commit = s.commit_ab("k");
    let got = edited_tree_with(&s, &s.program, &commit, &Default::default(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(s.runs(), 1);
    assert!(!s.is_stored(&commit));
    let own = s.deps(&commit);
    assert_eq!(got.graph, own.graph);
    assert_eq!(
        got.positions,
        positions_with(&s, &s.program, &commit, false)
            .unwrap()
            .positions
    );
    assert_eq!(uses_of(&got.graph, "b.py:caller"), ["a.py:target"]);
}

#[test]
fn a_commit_asked_after_its_edited_tree_is_unchanged() {
    let s = Setup::new(&[("k", index_ab()), ("e", index_edited_two())]);
    s.repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let commit = s.commit_ab("k");
    let before = s.deps(&commit);
    assert_eq!(s.runs(), 1);
    let edited = edited_tree_with(&s, &s.program, &commit, &edit_two(), &[])
        .unwrap()
        .unwrap();
    assert_eq!(s.runs(), 2);
    assert_ne!(edited.graph, before.graph);
    // Asked again in the same process, from the dependency file and without running.
    let after = s
        .at(&commit, &Options::default(), false, None)
        .unwrap()
        .unwrap();
    assert_eq!(after, before);
    assert_eq!(s.runs(), 2);
    // A commit asked first after an edited tree, with nothing stored, is its own too.
    let fresh = Setup::new(&[("k", index_ab()), ("e", index_edited_two())]);
    fresh
        .repo
        .write(sorcerer_leyline_testkit::EDITED_INDEX_FILE, "e\n");
    let commit = fresh.commit_ab("k");
    edited_tree_with(&fresh, &fresh.program, &commit, &edit_two(), &[])
        .unwrap()
        .unwrap();
    assert!(!fresh.is_stored(&commit));
    assert_eq!(fresh.deps(&commit), before);
}

#[test]
fn a_top_level_binding_follows_imports_and_stars() {
    let tree: &[(&str, &str)] = &[
        (
            "pkg/m.py",
            "def f():\n    return 1\n\n\ndef g():\n    return 2\n",
        ),
        ("pkg/own.py", "def own():\n    return 0\n"),
        ("pkg/imp.py", "from .m import f\n"),
        ("pkg/star.py", "from .m import *\n"),
        (
            "pkg/twice.py",
            "def g():\n    return 0\n\n\nfrom .m import g\n",
        ),
        ("pkg/chain1.py", "from .chain2 import *\n"),
        ("pkg/chain2.py", "from .chain3 import *\n"),
        ("pkg/chain3.py", "def deep():\n    return 3\n"),
        (
            "pkg/shadow.py",
            "from .m import *\n\n\ndef f():\n    return 9\n",
        ),
    ];
    let index = FakeIndex::new(python(), tree)
        .refer(At("pkg/imp.py", "f", 1), "pkg/m.py:f")
        .refer(At("pkg/twice.py", "g", 2), "pkg/m.py:g")
        .scip();
    let setup = Setup::new(&[("k", index)]);
    for (path, text) in tree {
        setup.repo.write(path, text);
    }
    setup.repo.write(".fake-index.pyi", "k\n");
    let commit = setup.resolve(&setup.repo.commit("pkg"));
    let deps = setup.deps(&commit);
    let file = |path: &str| deps.files.iter().position(|(p, _)| p == path).unwrap();
    let addresses = |path: &str, text: &str| -> Vec<String> {
        top_level_binding(&deps, file(path), text)
            .iter()
            .map(|&d| deps.graph.defs[d as usize].address.clone())
            .collect()
    };
    // A member of its own.
    assert_eq!(addresses("pkg/own.py", "own"), ["pkg/own.py:own"]);
    // A name it imports.
    assert_eq!(addresses("pkg/imp.py", "f"), ["pkg/m.py:f"]);
    // A name a star import brings.
    assert_eq!(addresses("pkg/star.py", "f"), ["pkg/m.py:f"]);
    assert_eq!(addresses("pkg/star.py", "g"), ["pkg/m.py:g"]);
    // A name bound twice: the later binding, the import, gives it.
    assert_eq!(addresses("pkg/twice.py", "g"), ["pkg/m.py:g"]);
    // A name a chain of star imports brings.
    assert_eq!(addresses("pkg/chain1.py", "deep"), ["pkg/chain3.py:deep"]);
    assert_eq!(addresses("pkg/chain2.py", "deep"), ["pkg/chain3.py:deep"]);
    // A star-imported name the module then defines itself is its own.
    assert_eq!(addresses("pkg/shadow.py", "f"), ["pkg/shadow.py:f"]);
    assert_eq!(addresses("pkg/shadow.py", "g"), ["pkg/m.py:g"]);
    // A name not bound.
    assert!(addresses("pkg/own.py", "f").is_empty());
    assert!(addresses("pkg/imp.py", "g").is_empty());
    assert!(addresses("pkg/star.py", "missing").is_empty());
    // A file index the tree does not have binds nothing.
    assert!(top_level_binding(&deps, deps.files.len(), "f").is_empty());
    assert!(top_level_binding(&deps, usize::MAX, "f").is_empty());
}
