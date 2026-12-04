//! The dependency half of one commit: what the index says is cached by tree in the
//! dependency file, and what is derived from it is derived on every call. The indexer
//! is `fake_indexer`, which logs each run and copies the index its tree's `.fake-index.pyi`
//! names.
#![cfg(unix)]

mod common;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{
    Ask, DepsConfig, Found, IndexerId, POSITIONS_VERSION, TreeDeps, Unavailable, deps_at, find_in,
    key_config,
};
use montjoie_history::{CommitId, Error, IgnoreSet, MAX_FILE_BYTES, Options, Repo};
use montjoie_lang::Renames;
use montjoie_store::{DepsKey, DepsStore, Oid, SqliteDepsStore, StoreError};
use montjoie_testkit::{TestRepo, fake_indexer};

use common::python;

const A: &str = "def target():\n    return 1\n";
const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n\n\ndef other():\n    return missing\n";

/// The index of `a.py` and `b.py` as `A` and `B`: `caller` refers to `target`.
fn index_ab() -> Vec<u8> {
    FakeIndex::new(python(), &[("a.py", A), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip()
}

/// A repository, the fake indexer, and the directory of the dependency file.
struct Setup {
    repo: TestRepo,
    tools: tempfile::TempDir,
    program: PathBuf,
    store: tempfile::TempDir,
}

impl Setup {
    fn new(indexes: &[(&str, Vec<u8>)]) -> Setup {
        let tools = tempfile::tempdir().unwrap();
        let program = fake_indexer(tools.path(), indexes);
        Setup {
            repo: TestRepo::new(),
            tools,
            program,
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
            &self.program,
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

/// `deps_at` for the repository at `repo`, with the dependency file in `dir` and the
/// indexer `program`.
fn deps_with(
    repo: &Path,
    dir: &Path,
    program: &Path,
    commit: &CommitId,
    options: &Options,
    run: bool,
    renames: Option<&Renames>,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let find = |config: &DepsConfig| -> Result<Found, Unavailable> {
        find_in(config, None, &env_for(program), None)
    };
    let ask = Ask {
        run,
        budget: Duration::from_secs(60),
        renames,
        find: &find,
        on_run: &|| {},
    };
    let mut deps =
        SqliteDepsStore::open(&SqliteDepsStore::path_beside(&dir.join("store.db"))).unwrap();
    deps_at(
        &Repo::discover(repo).unwrap(),
        &mut deps,
        dir,
        commit,
        python(),
        options,
        &ask,
    )
}

/// An executable script at `path` with the given body after `#!/bin/sh`.
fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The variables a test hands `find_in`: the program's override, and the helper's,
/// which points at any executable (the fake does not run it).
fn env_for(program: &Path) -> impl Fn(&str) -> Option<OsString> {
    let program = program.as_os_str().to_owned();
    move |name: &str| match name {
        "MONTJOIE_SCIP_PYTHON" => Some(program.clone()),
        "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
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
fn a_failed_run_stores_nothing_and_leaves_no_directory() {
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
    s.assert_no_directory();
    // A failure is not cached: the next call runs again.
    let _ = s.at(&commit, &Options::default(), true, None).unwrap();
    assert_eq!(s.runs(), 2);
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
    s.assert_no_directory();
}

#[test]
fn rebuilding_the_lineage_store_costs_no_run() {
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let store_path = s.dir().join("store.db");
    montjoie_store::SqliteStore::open(&store_path, &[]).unwrap();
    let first = s.deps(&commit);
    std::fs::remove_file(&store_path).unwrap();
    montjoie_store::SqliteStore::open(&store_path, &[]).unwrap();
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
    // A wrapper around the fake writes where it ran and where it was told to write the
    // index, so that the test sees both paths after they are gone.
    let s = Setup::new(&[("k", index_ab())]);
    let commit = s.commit_ab("k");
    let tree = s.git_repo().tree_id(&commit).unwrap().to_hex();
    let wrapper = s.tools.path().join("wrapper");
    let seen = s.tools.path().join("seen");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\n\
             for a in \"$@\"; do\n\
             \x20 if [ \"$a\" = --version ]; then exec '{fake}' \"$@\"; fi\n\
             done\n\
             /bin/pwd > '{seen}'\n\
             prev=\n\
             for a in \"$@\"; do\n\
             \x20 if [ \"$prev\" = --output ]; then echo \"$a\" >> '{seen}'; fi\n\
             \x20 prev=$a\n\
             done\n\
             exec '{fake}' \"$@\"\n",
            fake = s.program.display(),
            seen = seen.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&wrapper), None);
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
    };
    let result = deps_at(
        &s.git_repo(),
        &mut s.open(),
        s.dir(),
        &commit,
        python(),
        &Options::default(),
        &ask,
    );
    assert!(matches!(result, Ok(Ok(_))), "{result:?}");
    let seen = std::fs::read_to_string(&seen).unwrap();
    let lines: Vec<&str> = seen.lines().collect();
    let [ran_in, output] = lines[..] else {
        panic!("seen: {seen:?}")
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
    let dir = std::fs::canonicalize(s.dir()).unwrap();
    for path in [export, scratch] {
        assert_eq!(
            std::fs::canonicalize(path.parent().unwrap()).unwrap(),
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
    let program = s.tools.path().join("copier");
    script(
        &program,
        &format!(
            "for a in \"$@\"; do\n\
             \x20 if [ \"$a\" = --version ]; then echo 'fake 1.0'; exit 0; fi\n\
             done\n\
             /bin/cp -R . '{seen}'\n\
             prev=\n\
             for a in \"$@\"; do\n\
             \x20 if [ \"$prev\" = --output ]; then out=$a; fi\n\
             \x20 prev=$a\n\
             done\n\
             exec /bin/cp '{index}' \"$out\"\n",
            seen = seen.display(),
            index = index.display(),
        ),
    );
    program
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
                let name = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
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
        copier,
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
    let config = montjoie_deps::config_of(python()).unwrap();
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

/// A lock that cannot be taken is the engine's failure, named by the lock file's name.
#[test]
fn a_lock_that_cannot_be_taken_is_local() {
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
}

#[test]
fn an_ignored_target_is_text_and_costs_no_run() {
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
    assert_eq!(s.runs(), 1);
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
    let haskell = montjoie_lang::by_name("haskell").expect("haskell is registered");
    let find = |_: &DepsConfig| -> Result<Found, Unavailable> {
        panic!("a language without a config looks for no indexer")
    };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
    };
    let result = deps_at(
        &s.git_repo(),
        &mut s.open(),
        s.dir(),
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
    let slow = s.tools.path().join("slow");
    script(
        &slow,
        &format!(
            "for a in \"$@\"; do\n\
             \x20 if [ \"$a\" = --version ]; then exec '{fake}' \"$@\"; fi\n\
             done\n\
             /bin/sleep 1\n\
             exec '{fake}' \"$@\"\n",
            fake = s.program.display(),
        ),
    );
    // Both open the dependency file before either runs.
    drop(s.open());
    let (repo, dir) = (s.repo.path(), s.dir());
    let results: Vec<TreeDeps> = std::thread::scope(|scope| {
        let calls: Vec<_> = (0..2)
            .map(|_| {
                scope
                    .spawn(|| deps_with(repo, dir, &slow, &commit, &Options::default(), true, None))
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
    assert!(!message.contains('/'), "{message}");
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
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&s.program), None);
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
    };
    let result = deps_at(
        &s.git_repo(),
        &mut Unwritable(s.open()),
        s.dir(),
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
    let find = |config: &DepsConfig| find_in(config, None, &env_for(&s.program), None);
    let ask = |run: bool| Ask {
        run,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &on_run,
    };
    let at = |commit: &CommitId, run: bool| {
        deps_at(
            &s.git_repo(),
            &mut s.open(),
            s.dir(),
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
        "a.py took longer than 0 s to analyse; add it to .montjoie/ignore, or raise \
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
