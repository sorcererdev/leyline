//! The indexer's data file, and running an indexer: found by the variable its data file
//! names or on a search path given to `find_in`, isolated as the recipe says, failing
//! with one line, and killed after its budget. The indexers here are stand-ins (see the
//! testkit's `StandIn`); no test sets a variable of its own process.

mod common;

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::{
    Affixes, Columns, DepsConfig, Found, FoundBy, Named, RenameKinds, SetupConfig, Unavailable,
    config_of, copy_dir, find_in, home, run, setup_of, setup_program,
};
use sorcerer_leyline_platform::process::base_environment;
use sorcerer_leyline_platform::{files, paths, testing};
use sorcerer_leyline_testkit::{StandIn, copy_stand_in, fake_indexer, helper_program};

use common::a_signal_can_end_a_program;

fn python_config() -> &'static DepsConfig {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    config_of(python).expect("python has a deps.toml")
}

/// The variables a test hands `find_in`: the program's override and the helper's, `node`,
/// which may be any program (the stand-ins do not run it).
fn env_for(program: &Path, node: &Path) -> impl Fn(&str) -> Option<OsString> + use<> {
    let (program, node) = (program.as_os_str().to_owned(), node.as_os_str().to_owned());
    move |name: &str| match name {
        "LEYLINE_SCIP_PYTHON" => Some(program.clone()),
        "LEYLINE_NODE" => Some(node.clone()),
        _ => None,
    }
}

/// Finds `program` through its override, as `find` would with that variable set, with a
/// helper that does nothing written in `program`'s folder.
fn found(program: &Path) -> Found {
    let node = helper_program(program.parent().expect("a program is in a folder"));
    find_in(python_config(), None, &env_for(program, &node), None).expect("the program is found")
}

/// The file name of the program `name` on this system: with the system's extension.
fn program_file(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A stand-in at `dir/name` that answers its version `v1`; the caller adds what it does
/// when run and writes it.
fn indexer(dir: &Path, name: &str) -> StandIn {
    let mut stand_in = StandIn::new(dir, name);
    stand_in.version("v1");
    stand_in
}

/// A tree directory holding `.fake-index.pyi` with `key`, and an empty scratch directory.
fn tree_and_scratch(holder: &Path, key: &str) -> (PathBuf, PathBuf) {
    let tree = holder.join("tree");
    std::fs::create_dir(&tree).unwrap();
    std::fs::write(tree.join(".fake-index.pyi"), format!("{key}\n")).unwrap();
    (tree, holder.join("scratch"))
}

fn assert_empty(dir: &Path) {
    let left: Vec<_> = std::fs::read_dir(dir).unwrap().collect();
    assert!(left.is_empty(), "{} still holds {left:?}", dir.display());
}

#[test]
fn config_parses_pythons_file() {
    let config = python_config();
    runs_and_binds_are_read(config);
    optional_parts_may_be_left_out(config);
    required_parts_may_not(config);
    helpers_modules_and_files_are_read(config);
}

/// The indexer, how it is run, and what binds and what is implied, as Python's file says.
fn runs_and_binds_are_read(config: &DepsConfig) {
    assert_eq!(config.indexer, "scip-python");
    assert_eq!(config.program, "scip-python");
    assert_eq!(config.program_env, "LEYLINE_SCIP_PYTHON");
    assert_eq!(config.version_args, ["--version"]);
    assert_eq!(
        config.run_args,
        [
            "index",
            "--quiet",
            "--project-name",
            "repo",
            "--project-version",
            "0",
            "--environment",
            "{empty_list}",
            "--output",
            "{output}",
        ]
    );
    assert_eq!(config.columns, Columns::Utf16);
    assert_eq!(
        config.binds,
        [
            "import_statement",
            "import_from_statement",
            "future_import_statement"
        ]
    );
    assert_eq!(config.alias, ["aliased_import"]);
    assert_eq!(config.implied_members, ["__init__", "__new__"]);
}

/// What may be left out of Python's file, and the kinds a rename takes.
fn optional_parts_may_be_left_out(config: &DepsConfig) {
    // `exports` and `called` are optional: left out, the file is still read.
    assert!(config.exports.as_deref().unwrap().contains("@entry"));
    assert_eq!(
        config.called,
        Some(Affixes {
            prefix: "__".to_string(),
            suffix: "__".to_string()
        })
    );
    let text = sorcerer_leyline_lang::by_name("python")
        .unwrap()
        .deps_toml()
        .unwrap();
    let start = text.find("called = ").unwrap();
    let without_called = format!(
        "{}{}",
        &text[..start],
        &text[text[start..].find('\n').unwrap() + start + 1..]
    );
    assert_eq!(DepsConfig::parse(&without_called).unwrap().called, None);
    let start = text.find("exports = '''").unwrap();
    let end = text[start + 12..].find("'''").unwrap() + start + 15;
    let without_exports = format!("{}{}", &text[..start], &text[end..]);
    assert_eq!(DepsConfig::parse(&without_exports).unwrap().exports, None);
    // The kinds a rename takes; `[rename]` is optional, and left out, none is taken.
    assert_eq!(
        config.rename,
        RenameKinds {
            kinds: ["function", "class", "constant", "method"]
                .map(String::from)
                .to_vec(),
            method: Some("method".to_string()),
            function: Some("function".to_string()),
        }
    );
    let start = text.find("[rename]").unwrap();
    let end = text[start..]
        .find("\n\n")
        .map_or(text.len(), |e| start + e + 1);
    let without_rename = format!("{}{}", &text[..start], &text[end..]);
    assert_eq!(
        DepsConfig::parse(&without_rename).unwrap().rename,
        RenameKinds::default()
    );
    // A method's kind that is not one of the kinds is refused.
    let wrong = text.replace("method = \"method\"", "method = \"meth\"");
    assert_ne!(wrong, text);
    assert!(DepsConfig::parse(&wrong).is_err());
}

/// What may not be left out of Python's file: the star imports and the import parts.
fn required_parts_may_not(config: &DepsConfig) {
    assert_eq!(config.star, ["wildcard_import"]);
    // `star` is required, like `binds`: left out, the file is refused.
    let text = sorcerer_leyline_lang::by_name("python")
        .unwrap()
        .deps_toml()
        .unwrap();
    let line = "star = [\"wildcard_import\"]\n";
    assert!(text.contains(line));
    assert!(DepsConfig::parse(&text.replace(line, "")).is_err());
    // Where an import statement's level, module and names are: required, like `star`.
    assert_eq!(config.level, ["import_prefix"]);
    assert_eq!(config.module_field, "module_name");
    assert_eq!(config.name_field, "name");
    for line in [
        "level = [\"import_prefix\"]\n",
        "module_field = \"module_name\"\n",
        "name_field = \"name\"\n",
    ] {
        assert!(text.contains(line), "{line:?}");
        assert!(
            DepsConfig::parse(&text.replace(line, "")).is_err(),
            "{line:?}"
        );
    }
}

/// The helpers, the module rules and the files to write, as Python's file says.
fn helpers_modules_and_files_are_read(config: &DepsConfig) {
    let helpers: Vec<(&str, &str)> = config
        .helpers
        .iter()
        .map(|h| (h.program.as_str(), h.program_env.as_str()))
        .collect();
    assert_eq!(helpers, [("node", "LEYLINE_NODE")]);
    assert_eq!(config.modules.symbol_suffix, "/__init__:");
    assert_eq!(config.modules.separator, ".");
    assert_eq!(
        config.modules.files,
        [
            "{name}/__init__.py",
            "{name}.py",
            "{name}/__init__.pyi",
            "{name}.pyi"
        ]
    );
    let write: Vec<(&str, &str)> = config
        .write
        .iter()
        .map(|w| (w.path.as_str(), w.text.as_str()))
        .collect();
    assert_eq!(
        write,
        [("scip-pyrightconfig.json", r#"{"pythonPlatform": "All"}"#)]
    );
}

/// Python's data file with one more file to write, at `path`.
fn with_written_path(path: &str) -> String {
    let python = sorcerer_leyline_lang::by_name("python").unwrap();
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\0' => quoted.push_str("\\u0000"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    format!(
        "{}\n[[write]]\npath = {quoted}\ntext = \"\"\n",
        python.deps_toml().unwrap()
    )
}

#[test]
fn a_written_path_that_escapes_is_refused() {
    assert!(DepsConfig::parse(&with_written_path("conf/x.json")).is_ok());
    for path in [
        "../x", "/x", "a/../b", "", "./x", "a/./b", "a//b", "a/", "a\\b", "x\0",
    ] {
        let refused = DepsConfig::parse(&with_written_path(path));
        assert!(
            refused.as_ref().is_err_and(|e| e.starts_with("write: ")),
            "{path:?}: {refused:?}"
        );
    }
}

#[test]
fn a_written_path_the_export_could_produce_is_refused() {
    for path in ["x.py", "sub/x.pyi", "x.py/conf.json"] {
        let refused = DepsConfig::parse(&with_written_path(path));
        assert!(
            refused.as_ref().is_err_and(|e| e.starts_with("write: ")),
            "{path:?}: {refused:?}"
        );
    }
}

#[test]
fn a_path_written_twice_is_refused() {
    for path in ["conf/x.json", "conf"] {
        let text = format!(
            "{}[[write]]\npath = \"conf/x.json\"\ntext = \"\"\n",
            with_written_path(path)
        );
        let refused = DepsConfig::parse(&text);
        assert!(
            refused.as_ref().is_err_and(|e| e.starts_with("write: ")),
            "{path:?}: {refused:?}"
        );
    }
}

#[test]
fn config_refuses_an_unknown_key_and_fingerprints_the_bytes() {
    let python = sorcerer_leyline_lang::by_name("python").unwrap();
    let text = python.deps_toml().unwrap();
    assert!(DepsConfig::parse(text).is_ok());
    assert!(DepsConfig::parse(&format!("surprise = 1\n{text}")).is_err());
    let bad_columns = text.replace("columns = \"utf16\"", "columns = \"bytes\"");
    assert!(DepsConfig::parse(&bad_columns).is_err());
    // `write` is required: left out, the file is refused; `write = []` writes nothing.
    let table = text.find("[[write]]").expect("python writes a file");
    let end = table
        + text[table..]
            .find("\n\n")
            .expect("a blank line after the table");
    let without = format!("{}{}", &text[..table], &text[end + 2..]);
    assert!(DepsConfig::parse(&without).is_err());
    let none = format!("write = []\n{without}");
    assert!(DepsConfig::parse(&none).is_ok_and(|c| c.write.is_empty()));
    assert_eq!(DepsConfig::fingerprint(text), DepsConfig::fingerprint(text));
    assert_ne!(
        DepsConfig::fingerprint(text),
        DepsConfig::fingerprint(&format!("{text}\n"))
    );
}

#[test]
fn a_language_without_a_data_file_has_no_config() {
    let haskell = sorcerer_leyline_lang::by_name("haskell").unwrap();
    assert!(config_of(haskell).is_none());
}

#[test]
fn finds_the_program_env_names() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let node = helper_program(dir.path());
    let found = find_in(python_config(), None, &env_for(&fake, &node), None).unwrap();
    assert_eq!(found.program, fake);
    assert_eq!(found.version, "fake 1.0");
    assert_eq!(found.helpers, [("node".to_string(), node)]);
    // A version query is not an indexing run.
    assert!(!dir.path().join("runs.log").exists());
}

#[test]
fn finds_the_program_on_the_search_path() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let program = copy_stand_in(&fake, &bin.join(program_file("scip-python")));
    let node = StandIn::new(&bin, "node").write();
    let path = std::env::join_paths([Path::new("/nonexistent"), &bin]).unwrap();
    let found = find_in(python_config(), None, &|_| None, Some(&path)).unwrap();
    assert_eq!(found.program, program);
    assert_eq!(found.helpers, [("node".to_string(), node)]);
    assert_eq!(found.version, "fake 1.0");
}

#[test]
fn not_found_when_absent() {
    let err = find_in(python_config(), None, &|_| None, Some(OsStr::new(""))).unwrap_err();
    assert_eq!(
        err,
        Unavailable::NotFound {
            program: "scip-python".to_string(),
            program_env: "LEYLINE_SCIP_PYTHON".to_string(),
            helper: false,
            recipe: false,
        }
    );
    assert_eq!(err.status(), "unavailable");
    assert_eq!(err.reason(), "scip-python was not found");
    assert!(find_in(python_config(), None, &|_| None, None).is_err());
    // An empty override is no override.
    let empty = |_: &str| Some(OsString::new());
    assert!(find_in(python_config(), None, &empty, None).is_err());
}

#[test]
fn a_variable_naming_what_is_not_an_executable_file_is_unusable() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain");
    std::fs::write(&plain, "#!/bin/sh\n").unwrap();
    let node = helper_program(dir.path());
    for program in [plain.as_path(), dir.path()] {
        let err = find_in(python_config(), None, &env_for(program, &node), None).unwrap_err();
        assert!(matches!(err, Unavailable::Unusable { .. }), "{err:?}");
    }
}

#[test]
fn a_missing_helper_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let env = |name: &str| (name == "LEYLINE_SCIP_PYTHON").then(|| fake.as_os_str().to_owned());
    let err = find_in(
        python_config(),
        None,
        &env,
        Some(OsStr::new("/nonexistent")),
    )
    .unwrap_err();
    assert_eq!(err.reason(), "node was not found");
}

#[test]
fn a_failing_version_command_is_failed() {
    let dir = tempfile::tempdir().unwrap();
    let bad = StandIn::new(dir.path(), "bad")
        .stderr("no such option\n")
        .exit(2)
        .write();
    let node = helper_program(dir.path());
    let err = find_in(python_config(), None, &env_for(&bad, &node), None).unwrap_err();
    assert_eq!(
        err,
        Unavailable::Failed {
            indexer: "scip-python".to_string(),
            reason: "no such option".to_string(),
        }
    );
    assert_eq!(err.reason(), "scip-python failed: no such option");
}

/// A scratch directory that is not empty is the engine's failure, not the indexer's,
/// and is named by its own name.
#[test]
fn a_scratch_directory_that_is_not_empty_is_local() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::write(scratch.join("left"), "").unwrap();
    let err = run(
        python_config(),
        &found(&fake),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err()
    .why;
    assert_eq!(err.status(), "unavailable");
    assert_eq!(
        err.reason(),
        "the dependency directory cannot be used: the scratch directory scratch is not empty"
    );
    assert!(!dir.path().join("runs.log").exists());
}

#[test]
fn runs_the_fake_and_reads_its_index() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(
        dir.path(),
        &[("one", b"first".to_vec()), ("two", b"2".to_vec())],
    );
    let found = found(&fake);
    let (tree, scratch) = tree_and_scratch(dir.path(), "two");
    let bytes = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap();
    assert_eq!(bytes, b"2");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("runs.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert_empty(&scratch);
    // The tree is left as it was.
    let names: BTreeSet<_> = std::fs::read_dir(&tree)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, BTreeSet::from([OsString::from(".fake-index.pyi")]));
}

#[test]
fn the_arguments_and_working_directory_are_the_recipes() {
    let dir = tempfile::tempdir().unwrap();
    let args = dir.path().join("args.txt");
    // As the script it stands for wrote them, the arguments and folder of the run alone:
    // the version is answered first, so that the run's are all the file holds.
    let program = indexer(dir.path(), "args")
        .record_arguments(&args)
        .record_cwd(&args)
        .copy_argument(8, 10)
        .write();
    let found = found(&program);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    // The empty list's file is copied to the output, so the index read back is `[]`.
    let bytes = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap();
    assert_eq!(bytes, b"[]");
    let lines: Vec<String> = std::fs::read_to_string(&args)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let config = python_config();
    assert_eq!(lines.len(), config.run_args.len() + 1);
    assert_eq!(lines[..7], config.run_args[..7]);
    assert_eq!(lines[8], "--output");
    // `{empty_list}` and `{output}` are absolute paths in the scratch directory.
    for at in [7, 9] {
        let path = Path::new(&lines[at]);
        assert!(path.is_absolute(), "{path:?}");
        assert!(path.starts_with(&scratch), "{path:?}");
    }
    assert_ne!(lines[7], lines[9]);
    // The working directory is the tree's root: the child reports it as it was given, which
    // may spell a folder by another name of it (a short name), so both are read through
    // `paths::canonical`.
    assert_eq!(
        paths::canonical(Path::new(&lines[10])).unwrap(),
        paths::canonical(&tree).unwrap()
    );
}

#[test]
fn a_failing_program_is_failed_with_its_last_line() {
    let dir = tempfile::tempdir().unwrap();
    let program = indexer(dir.path(), "fails")
        .stderr("first line\n")
        .stderr("the \x1b[1mlast\x1b[0m line\n\n")
        .exit(3)
        .write();
    let found = found(&program);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let err = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err()
    .why;
    assert_eq!(
        err,
        Unavailable::Failed {
            indexer: "scip-python".to_string(),
            reason: "the [1mlast[0m line".to_string(),
        }
    );
    assert_eq!(err.status(), "unavailable");
    assert_empty(&scratch);
}

#[test]
fn a_long_last_line_is_cut_to_200_characters() {
    let dir = tempfile::tempdir().unwrap();
    let program = indexer(dir.path(), "long")
        .stderr(&format!("{}\n", "é".repeat(300)))
        .exit(1)
        .write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let err = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err()
    .why;
    let Unavailable::Failed { reason, .. } = err else {
        panic!("{err:?}")
    };
    assert_eq!(reason, "é".repeat(200));
}

#[test]
fn no_output_is_failed() {
    let dir = tempfile::tempdir().unwrap();
    // One ends with 0 having written nothing; the other writes an empty index.
    for (name, writes) in [("silent", false), ("empty", true)] {
        let mut program = indexer(dir.path(), name);
        if writes {
            program.write_output(b"");
        } else {
            program.exit(0);
        }
        let program = program.write();
        let holder = dir.path().join(format!("run-{name}"));
        std::fs::create_dir(&holder).unwrap();
        let (tree, scratch) = tree_and_scratch(&holder, "unused");
        let err = run(
            python_config(),
            &found(&program),
            &tree,
            &scratch,
            Duration::from_secs(30),
        )
        .unwrap_err()
        .why;
        assert!(
            matches!(&err, Unavailable::Failed { reason, .. } if reason == "it wrote no index"),
            "{name}: {err:?}"
        );
        assert_empty(&scratch);
    }
}

#[test]
fn a_slow_program_is_over_budget_and_is_killed() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let program = indexer(dir.path(), "slow")
        .write_pid(&pid_file)
        .sleep_ms(30_000)
        .write();
    let found = found(&program);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let start = Instant::now();
    let err = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(1),
    )
    .unwrap_err()
    .why;
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        err,
        Unavailable::OverBudget {
            indexer: "scip-python".to_string(),
            seconds: 1,
        }
    );
    assert_eq!(
        err.reason(),
        "scip-python took longer than 1 s (--indexer-budget)"
    );
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    let alive = testing::is_running(pid.trim().parse().unwrap());
    assert!(!alive, "process {} is still running", pid.trim());
    assert_empty(&scratch);
}

// The indexer as npm installs it: behind the small file npm puts in front of a program on
// this system (`testing::front_as_npm_writes`), found on `PATH` by its bare name.

/// A folder for the stand-ins and a folder `bin` for `PATH`, made under `holder`.
fn tools_and_bin(holder: &Path) -> (PathBuf, PathBuf) {
    let (tools, bin) = (holder.join("tools"), holder.join("bin"));
    std::fs::create_dir(&tools).unwrap();
    std::fs::create_dir(&bin).unwrap();
    (tools, bin)
}

/// Puts npm's front for `target` in `bin` as `scip-python`, and the helper `node` beside it;
/// the front's path.
fn behind_npms_front(target: &Path, bin: &Path) -> PathBuf {
    let front = testing::front_as_npm_writes(target, bin, "scip-python").unwrap();
    StandIn::new(bin, "node").write();
    front
}

/// `find_in` with no variable and `bin` alone on `PATH`.
fn found_on(bin: &Path) -> Found {
    let path = std::env::join_paths([bin]).unwrap();
    find_in(python_config(), None, &|_| None, Some(&path)).expect("the program is found")
}

#[test]
fn an_indexer_behind_npms_front_is_found_on_path_asked_its_version_and_gives_an_index() {
    let dir = tempfile::tempdir().unwrap();
    let (tools, bin) = tools_and_bin(dir.path());
    let target = fake_indexer(&tools, &[("k", b"the index".to_vec())]);
    let front = behind_npms_front(&target, &bin);
    let found = found_on(&bin);
    assert_eq!(found.by, FoundBy::Path);
    assert_eq!(found.program, front);
    assert_eq!(found.version, "fake 1.0");
    let (tree, scratch) = tree_and_scratch(dir.path(), "k");
    let bytes = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap();
    assert_eq!(bytes, b"the index");
    assert_eq!(
        std::fs::read_to_string(tools.join("runs.log"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert_empty(&scratch);
}

/// Stopped while it waits, the run ends, and nothing it started runs after: not the
/// front, which is the runner's own child and is waited for before `run` answers, and not
/// the indexer the front started, whose id it wrote.
#[test]
fn a_run_behind_npms_front_stopped_while_it_waits_leaves_nothing_running() {
    let dir = tempfile::tempdir().unwrap();
    let (tools, bin) = tools_and_bin(dir.path());
    let pid_file = tools.join("pid");
    // It does not watch the process that started it: only the stop may end it.
    let target = indexer(&tools, "waits")
        .write_pid(&pid_file)
        .wait_for(&tools.join("go"), 600, false)
        .write();
    behind_npms_front(&target, &bin);
    let found = found_on(&bin);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let start = Instant::now();
    let failure = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(5),
    )
    .unwrap_err();
    assert!(
        start.elapsed() < Duration::from_secs(15),
        "{:?}",
        start.elapsed()
    );
    assert!(
        matches!(failure.why, Unavailable::OverBudget { .. }),
        "{:?}",
        failure.why
    );
    let pid = std::fs::read_to_string(&pid_file).expect("the indexer ran and wrote its id");
    let pid: u32 = pid.trim().parse().unwrap();
    assert!(!testing::is_running(pid), "the indexer {pid} still runs");
    assert_empty(&scratch);
}

/// An argument that cannot be given safely to a command file (a line break would end the
/// line `cmd.exe` reads) is a failed run that says so, and the program does not start.
/// Where the front is not a command file, the argument reaches the program as it is.
#[test]
fn an_argument_a_command_file_cannot_take_is_a_failed_run_that_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (tools, bin) = tools_and_bin(dir.path());
    let args = tools.join("args.txt");
    let target = indexer(&tools, "records")
        .record_arguments(&args)
        .copy_argument(8, 10)
        .write();
    let front = behind_npms_front(&target, &bin);
    let found = found_on(&bin);
    let toml = python_deps_toml().replace(r#""repo""#, r#""re\npo""#);
    let config = DepsConfig::parse(&toml).unwrap();
    assert!(config.run_args.iter().any(|a| a == "re\npo"), "{toml}");
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let ran = run(&config, &found, &tree, &scratch, Duration::from_secs(30));
    let command_file = front
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    if command_file {
        let failure = ran.unwrap_err();
        assert!(failure.engine, "{failure:?}");
        let Unavailable::Failed { reason, .. } = &failure.why else {
            panic!("{:?}", failure.why)
        };
        assert!(
            reason.contains("batch file arguments are invalid"),
            "{reason}"
        );
        assert!(!args.exists(), "the program started");
    } else {
        assert_eq!(ran.unwrap(), b"[]");
        let recorded = std::fs::read_to_string(&args).unwrap();
        assert!(recorded.contains("\nre\npo\n"), "{recorded}");
    }
    assert_empty(&scratch);
}

// A helper started by its bare name: the indexer as npm installs a script, whose front
// starts `node` from `PATH` (`testing::front_as_npm_writes_for_a_script`).

/// The recipe's arguments with one that holds a space, a `%` and a `&`.
fn odd_argument_config() -> DepsConfig {
    let toml = python_deps_toml().replace(r#""repo""#, r#""a b%PATH%&c""#);
    let config = DepsConfig::parse(&toml).unwrap();
    assert!(config.run_args.iter().any(|a| a == "a b%PATH%&c"), "{toml}");
    config
}

/// The set-up of a run whose indexer is npm's front for a script, which starts `node` by
/// its bare name. `node` is a stand-in in a folder of its own, found on `PATH`, that
/// answers its version `node 1` (the version is asked of it too), records its arguments
/// in `tools/args`, then does what `helper` adds. The tree holds, beside the index's key
/// `k`, a program a bare `node` would name in the tree itself, which leaves `tools/marker`
/// when run.
struct BareNode {
    _dir: tempfile::TempDir,
    tools: PathBuf,
    tree: PathBuf,
    scratch: PathBuf,
    found: Found,
}

impl BareNode {
    fn new(helper: impl FnOnce(&mut StandIn)) -> BareNode {
        let dir = tempfile::tempdir().unwrap();
        let (tools, bin) = tools_and_bin(dir.path());
        let helpers = dir.path().join("helpers");
        std::fs::create_dir(&helpers).unwrap();
        // The script the front leads to: on a system that starts it, it starts `node` by
        // its bare name from `PATH`, as `#!/usr/bin/env node` would.
        let script = StandIn::new(&tools, "script")
            .run_other(Path::new("node"))
            .write();
        testing::front_as_npm_writes_for_a_script(&script, &bin, "scip-python").unwrap();
        let mut node = StandIn::new(&helpers, "node");
        node.version("node 1").record_arguments(&tools.join("args"));
        helper(&mut node);
        node.write();
        let (tree, scratch) = tree_and_scratch(dir.path(), "k");
        StandIn::new(&tree, "node")
            .touch(&tools.join("marker"))
            .copy_file(&tools.join("k.scip"))
            .write();
        std::fs::write(tools.join("k.scip"), "the tree's").unwrap();
        let path = std::env::join_paths([&bin, &helpers]).unwrap();
        let found = find_in(python_config(), None, &|_| None, Some(&path)).unwrap();
        BareNode {
            _dir: dir,
            tools,
            tree,
            scratch,
            found,
        }
    }

    /// `run` on this set-up, whose failure it answers as it is.
    #[allow(clippy::result_large_err)]
    fn run(&self, config: &DepsConfig) -> Result<Vec<u8>, sorcerer_leyline_deps::RunFailure> {
        run(
            config,
            &self.found,
            &self.tree,
            &self.scratch,
            Duration::from_secs(30),
        )
    }

    /// The arguments `node` was given, a line each.
    fn arguments(&self) -> Vec<String> {
        std::fs::read_to_string(self.tools.join("args"))
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }
}

#[test]
fn a_helper_started_by_its_bare_name_is_the_helpers_and_gets_every_argument_whole() {
    let index = tempfile::tempdir().unwrap();
    std::fs::write(index.path().join("k.scip"), "the helper's").unwrap();
    let places = BareNode::new(|node| {
        node.copy_index(index.path());
    });
    assert_eq!(places.found.version, "node 1");
    let config = odd_argument_config();
    assert_eq!(places.run(&config).unwrap(), b"the helper's");
    // The recipe's arguments end what `node` was given (before them, on a system that
    // runs the script through `node`, comes the script's path), each whole.
    let args = places.arguments();
    assert!(args.len() >= config.run_args.len(), "{args:?}");
    let tail = &args[args.len() - config.run_args.len()..];
    for (got, recipe) in tail.iter().zip(&config.run_args) {
        if !recipe.starts_with('{') {
            assert_eq!(got, recipe, "{args:?}");
        }
    }
    assert!(!places.tools.join("marker").exists());
    assert_empty(&places.scratch);
}

#[test]
fn a_helper_started_by_its_bare_name_that_fails_makes_a_failed_run() {
    let places = BareNode::new(|node| {
        node.stderr("the helper failed here\n").exit(3);
    });
    let failure = places.run(&odd_argument_config()).unwrap_err();
    assert!(!failure.engine, "{failure:?}");
    assert_eq!(
        failure.why,
        Unavailable::Failed {
            indexer: "scip-python".to_string(),
            reason: "the helper failed here".to_string(),
        }
    );
    assert!(!places.arguments().is_empty());
    assert_empty(&places.scratch);
}

/// The tree is not a trusted folder: a program it holds under a helper's name is never run
/// in the helper's place, though the indexer runs in the tree and names `node` bare.
#[test]
fn a_program_the_tree_holds_is_never_run_for_a_helper() {
    let index = tempfile::tempdir().unwrap();
    std::fs::write(index.path().join("k.scip"), "the helper's").unwrap();
    let places = BareNode::new(|node| {
        node.copy_index(index.path());
    });
    assert_eq!(places.run(python_config()).unwrap(), b"the helper's");
    assert!(!places.tools.join("marker").exists(), "the tree's node ran");
    assert!(!places.arguments().is_empty(), "the helper did not run");
}

/// The indexer's real error output on a tree it could not analyse whole, with `{export}`
/// where the export's directory was.
fn fatal_error_output() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("data")
        .join("fatal-error-output.txt")
}

/// The line of python's `deps.toml` that gives its failure pattern.
const FAILURE_LINE: &str =
    r#"file = "currentFilepath: '(?<path>[^'\\n]+)',\\s+error: (?<why>[^\\n]+)""#;

/// The line of python's `deps.toml` that marks the lines never taken as a reason.
const SKIP_LINE: &str = r#"skip = "^\\s*at .*:\\d+:\\d+\\)?$""#;

fn the_fatal_file() -> Named {
    Named {
        path: "/x/export-ab/tests/model_enums/tests.py".to_string(),
        why: "Error: Debug Failure. False expression.".to_string(),
    }
}

#[test]
fn the_real_fatal_error_names_its_file() {
    let text = std::fs::read_to_string(fatal_error_output())
        .unwrap()
        .replace("{export}", "/x/export-ab");
    let pattern = python_config().failure.as_ref().expect("python has one");
    assert_eq!(pattern.find(&text), Some(the_fatal_file()));
}

#[test]
fn the_last_match_is_the_one_used() {
    let text = "  currentFilepath: '/x/a.py',\n  error: first\n\
                something between\n\
                  currentFilepath: '/x/b.py',\n  error: second \n";
    let pattern = python_config().failure.as_ref().unwrap();
    assert_eq!(
        pattern.find(text),
        Some(Named {
            path: "/x/b.py".to_string(),
            why: "second".to_string(),
        })
    );
    assert_eq!(pattern.find("nothing named here"), None);
}

/// A coloured error line puts no escape code into the why: control characters are taken
/// out before it is trimmed and cut, as from a last line.
#[test]
fn the_why_loses_its_control_characters() {
    let pattern = python_config().failure.as_ref().unwrap();
    let text = "  currentFilepath: '/x/a.py',\n  error: \x07Error: boom \x1b\r\n";
    assert_eq!(
        pattern.find(text),
        Some(Named {
            path: "/x/a.py".to_string(),
            why: "Error: boom".to_string(),
        })
    );
    let coloured = "  currentFilepath: '/x/a.py',\n  error: \x1b[31mError: boom\x1b[0m\n";
    let why = pattern.find(coloured).unwrap().why;
    assert!(!why.contains('\x1b'), "{why:?}");
}

#[test]
fn a_pattern_without_a_path_group_is_refused() {
    let text = python_deps_toml();
    assert!(text.contains(FAILURE_LINE));
    assert!(DepsConfig::parse(text).is_ok());
    let without = text.replace(FAILURE_LINE, r#"file = "error: (?<why>[^\\n]+)""#);
    assert!(DepsConfig::parse(&without).is_err());
}

#[test]
fn a_pattern_that_does_not_compile_is_refused() {
    let text = python_deps_toml();
    assert!(text.contains(FAILURE_LINE));
    let broken = text.replace(FAILURE_LINE, r#"file = "(?<path>[^'""#);
    assert!(DepsConfig::parse(&broken).is_err());
}

fn python_deps_toml() -> &'static str {
    sorcerer_leyline_lang::by_name("python")
        .unwrap()
        .deps_toml()
        .unwrap()
}

#[test]
fn a_failed_run_carries_what_it_named_and_its_tail() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = std::fs::read_to_string(fatal_error_output()).unwrap();
    let output = dir.path().join("error-output");
    std::fs::write(&output, fixture.replace("{export}", "/x/export-ab")).unwrap();
    let program = indexer(dir.path(), "fatal")
        .stderr_file(&output)
        .exit(1)
        .write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let failure = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
    assert_eq!(failure.named, Some(the_fatal_file()));
    assert_eq!(failure.tail, std::fs::read(&output).unwrap());
    assert!(!failure.signalled);
    let Unavailable::Failed { reason, .. } = &failure.why else {
        panic!("{:?}", failure.why)
    };
    // Not `}`, nor a frame of the stack trace under it, which holds a path of the machine.
    assert_eq!(reason, "error: Error: Debug Failure. False expression.");
    assert!(!reason.contains("/opt/"), "{reason}");
    assert_empty(&scratch);
}

/// The reason of a run that failed on `error_output` under the `deps.toml` `toml`.
fn reason_of(toml: &str, error_output: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("error-output");
    std::fs::write(&output, error_output).unwrap();
    let program = indexer(dir.path(), "fails")
        .stderr_file(&output)
        .exit(1)
        .write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let config = DepsConfig::parse(toml).unwrap();
    let failure = run(
        &config,
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
    let Unavailable::Failed { reason, .. } = failure.why else {
        panic!("{:?}", failure.why)
    };
    reason
}

/// Without `skip`, the last line is a frame of the stack trace: a path that starts at the
/// root is given by its last part, before the cut.
#[test]
fn a_path_from_the_root_in_a_reason_is_given_by_its_last_part() {
    let text = python_deps_toml();
    assert!(text.contains(SKIP_LINE));
    let without_skip = text.replace(SKIP_LINE, "");
    let fixture = std::fs::read_to_string(fatal_error_output())
        .unwrap()
        .replace("{export}", "/x/export-ab");
    assert_eq!(
        reason_of(&without_skip, &fixture),
        "at <anonymous> (typeEvaluator.ts:5812:55)"
    );
    // With it, and with no match of `file`: the line above the frames.
    let unnamed = fixture.replace("currentFilepath", "somewhere");
    assert_eq!(
        reason_of(text, &unnamed),
        "error: Error: Debug Failure. False expression."
    );
    let long = format!("cannot read '/a/b/{}/x.py': gone", "c".repeat(300));
    assert_eq!(reason_of(text, &long), "cannot read 'x.py': gone");
    for (line, shown) in [
        ("see /usr/lib/x/y.so now", "see y.so now"),
        ("see [/usr/lib/y.so]", "see [y.so]"),
        ("\"/a/b/c.py\" failed", "\"c.py\" failed"),
        (
            "one /root is not a path of two parts",
            "one /root is not a path of two parts",
        ),
        ("a/b/c is relative", "a/b/c is relative"),
    ] {
        assert_eq!(reason_of(text, line), shown, "{line}");
    }
}

#[test]
fn a_path_from_the_root_in_a_why_is_given_by_its_last_part() {
    let pattern = python_config().failure.as_ref().unwrap();
    let text = "  currentFilepath: '/x/a.py',\n  error: cannot read '/a/b/export-ab/x.py'\n";
    assert_eq!(
        pattern.find(text),
        Some(Named {
            path: "/x/a.py".to_string(),
            why: "cannot read 'x.py'".to_string(),
        })
    );
}

#[test]
fn a_skip_that_does_not_compile_is_refused() {
    let text = python_deps_toml();
    assert!(text.contains(SKIP_LINE));
    let broken = text.replace(SKIP_LINE, r#"skip = "(at""#);
    assert!(DepsConfig::parse(&broken).is_err());
}

#[test]
fn a_run_ended_by_a_signal_says_so() {
    let dir = tempfile::tempdir().unwrap();
    if !a_signal_can_end_a_program(dir.path()) {
        testing::cannot_here(
            "a_run_ended_by_a_signal_says_so",
            "the system has no signals, so no run is ended by one",
        );
        return;
    }
    let program = indexer(dir.path(), "killed").end_as_by_a_signal().write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let failure = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
    assert!(failure.signalled, "{failure:?}");
    assert!(matches!(failure.why, Unavailable::Failed { .. }));
    assert_eq!(failure.named, None);
}

#[test]
fn only_the_end_of_a_long_error_output_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let program = indexer(dir.path(), "long")
        .stderr_repeat("x", 3_145_728)
        .stderr("\n  currentFilepath: '/x/a.py',\n  error: Error: boom\n")
        .exit(1)
        .write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let failure = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
    assert_eq!(
        failure.named,
        Some(Named {
            path: "/x/a.py".to_string(),
            why: "Error: boom".to_string(),
        })
    );
    assert_eq!(failure.tail.len(), 64 * 1024);
}

#[test]
fn a_run_over_its_budget_is_not_signalled() {
    let dir = tempfile::tempdir().unwrap();
    let program = indexer(dir.path(), "slow")
        .stderr_file(&fatal_error_output())
        .sleep_ms(30_000)
        .write();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let failure = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(1),
    )
    .unwrap_err();
    assert!(
        matches!(failure.why, Unavailable::OverBudget { .. }),
        "{:?}",
        failure.why
    );
    assert!(!failure.signalled);
    assert_eq!(failure.named, None);
}

#[test]
fn the_child_sees_only_the_recipes_environment() {
    let dir = tempfile::tempdir().unwrap();
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    // The environment, then what the folder of the helpers holds (the runner makes it in
    // the scratch directory, as `bin`): written beside, and copied as the index.
    let seen = dir.path().join("seen");
    let helpers = scratch.join("bin");
    let program = indexer(dir.path(), "env")
        .record_environment(&seen)
        .record_listing(&helpers, &seen)
        .copy_file(&seen)
        .write();
    let found = found(&program);
    let text = String::from_utf8(
        run(
            python_config(),
            &found,
            &tree,
            &scratch,
            Duration::from_secs(30),
        )
        .unwrap(),
    )
    .unwrap();
    let (vars, listing): (Vec<&str>, Vec<&str>) = text.lines().partition(|l| l.contains('='));
    let names: BTreeSet<&str> = vars.iter().map(|l| l.split_once('=').unwrap().0).collect();
    // The runner gives `PATH`, what the system needs for a program to start, and nothing
    // else.
    let base = base_environment(&|name| std::env::var_os(name));
    let mut expected: BTreeSet<&str> = base.iter().map(|(n, _)| n.to_str().unwrap()).collect();
    expected.insert("PATH");
    assert_eq!(names, expected);
    // This process's variables, set by cargo (which sets `CARGO_MANIFEST_DIR` for a
    // test) and by the shell that started it, are not inherited: nor the user's home.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(!names.contains("CARGO_MANIFEST_DIR"));
    for (home, _) in testing::user_home_vars(Path::new("")) {
        assert!(!names.contains(home), "{home}");
    }
    // PATH is one absolute directory holding only the helpers: the one listed.
    let path = vars.iter().find_map(|l| l.strip_prefix("PATH=")).unwrap();
    assert!(
        std::env::split_paths(path).count() == 1 && Path::new(path).is_absolute(),
        "{path}"
    );
    assert_eq!(Path::new(path), helpers);
    // It holds what the system's way of putting a helper there makes for `node`, alone.
    let side = dir.path().join("side");
    std::fs::create_dir(&side).unwrap();
    let made = files::link_helper(&found.helpers[0].1, &side.join("node")).unwrap();
    assert_eq!(listing, [made.file_name().unwrap().to_str().unwrap()]);
    // And what is made there is what a search for the bare name finds.
    assert_eq!(files::program_on(&side, "node"), Some(made.clone()));
    // Each variable of the base environment has the value it gives, not another.
    for (name, value) in &base {
        let line = format!("{}={}", name.to_str().unwrap(), value.to_str().unwrap());
        assert!(vars.contains(&line.as_str()), "{line}");
    }
}

#[test]
fn the_core_names_no_language() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending = vec![src];
    let mut seen = 0;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            seen += 1;
            let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
            for word in ["python", "haskell"] {
                assert!(!text.contains(word), "{} names {word}", path.display());
            }
        }
    }
    assert!(seen > 0);
}

// How the indexer is found (design 6.4): the variable, then the copy `setup` installed,
// then `PATH`; and the user's folder that copy is in (design 6.3).

/// Where a test's stand-ins are: a program for the variable, one for the setup copy,
/// and a `PATH` directory holding the program and `node`. Each prints its own version.
struct Places {
    _dir: tempfile::TempDir,
    variable: PathBuf,
    setup: PathBuf,
    bin: PathBuf,
    /// The program in `bin`.
    on_path: PathBuf,
    /// The helper in `bin`.
    node: PathBuf,
}

impl Places {
    fn new() -> Places {
        let dir = tempfile::tempdir().unwrap();
        let mut made = Vec::new();
        for place in ["variable", "setup", "bin"] {
            let sub = dir.path().join(place);
            std::fs::create_dir(&sub).unwrap();
            made.push(
                StandIn::new(&sub, "scip-python")
                    .stdout(&format!("{place} 1.0\n"))
                    .write(),
            );
        }
        let bin = dir.path().join("bin");
        let node = StandIn::new(&bin, "node").write();
        Places {
            variable: made[0].clone(),
            setup: made[1].clone(),
            on_path: made[2].clone(),
            node,
            bin,
            _dir: dir,
        }
    }

    fn path(&self) -> OsString {
        std::env::join_paths([&self.bin]).unwrap()
    }
}

/// Variables holding only these, by name.
fn vars(pairs: &[(&str, &OsStr)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let pairs: Vec<(String, OsString)> = pairs
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_os_string()))
        .collect();
    move |name: &str| {
        pairs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    }
}

#[test]
fn the_variable_comes_first() {
    let p = Places::new();
    let env = vars(&[("LEYLINE_SCIP_PYTHON", p.variable.as_os_str())]);
    let path = p.path();
    let found = find_in(python_config(), Some(&p.setup), &env, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Variable);
    assert_eq!(found.program, p.variable);
    assert_eq!(found.version, "variable 1.0");
}

#[test]
fn the_setup_copy_comes_before_path() {
    let p = Places::new();
    let path = p.path();
    let found = find_in(python_config(), Some(&p.setup), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Setup);
    assert_eq!(found.program, p.setup);
    assert_eq!(found.version, "setup 1.0");
    // The helper is found as before: on PATH.
    assert_eq!(found.helpers, [("node".to_string(), p.node.clone())]);
}

#[test]
fn path_is_last() {
    let p = Places::new();
    let path = p.path();
    let found = find_in(python_config(), None, &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Path);
    assert_eq!(found.program, p.on_path);
    // A setup copy that is not there is passed over.
    let absent = p.setup.with_file_name("absent");
    let found = find_in(python_config(), Some(&absent), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Path);
}

#[test]
fn an_unusable_variable_is_its_own_reason() {
    let p = Places::new();
    let missing = p.variable.with_file_name("missing");
    let env = vars(&[("LEYLINE_SCIP_PYTHON", missing.as_os_str())]);
    let path = p.path();
    let err = find_in(python_config(), Some(&p.setup), &env, Some(&path)).unwrap_err();
    assert_eq!(
        err,
        Unavailable::Unusable {
            program: "scip-python".to_string(),
            program_env: "LEYLINE_SCIP_PYTHON".to_string(),
        }
    );
    assert_eq!(err.status(), "unavailable");
    assert_eq!(
        err.reason(),
        "LEYLINE_SCIP_PYTHON names a file that cannot be run"
    );
    // A helper's variable likewise.
    let env = vars(&[
        ("LEYLINE_SCIP_PYTHON", p.variable.as_os_str()),
        ("LEYLINE_NODE", missing.as_os_str()),
    ]);
    let err = find_in(python_config(), None, &env, Some(&path)).unwrap_err();
    assert_eq!(err.reason(), "LEYLINE_NODE names a file that cannot be run");
}

#[test]
fn not_installed_anywhere() {
    let dir = tempfile::tempdir().unwrap();
    let setup = dir.path().join("not-installed").join("scip-python");
    let path = OsStr::new("/nonexistent");
    let err = find_in(python_config(), Some(&setup), &|_| None, Some(path)).unwrap_err();
    assert_eq!(
        err,
        Unavailable::NotFound {
            program: "scip-python".to_string(),
            program_env: "LEYLINE_SCIP_PYTHON".to_string(),
            helper: false,
            recipe: true,
        }
    );
    assert_eq!(err.reason(), "scip-python is not installed");
    // No setup copy to look for: a config with no recipe, or no home to put one in.
    let err = find_in(python_config(), None, &|_| None, Some(path)).unwrap_err();
    assert!(
        matches!(
            err,
            Unavailable::NotFound {
                recipe: false,
                helper: false,
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(err.reason(), "scip-python was not found");
}

#[test]
fn a_missing_helper_says_which() {
    let p = Places::new();
    let err = find_in(
        python_config(),
        Some(&p.setup),
        &|_| None,
        Some(OsStr::new("/nonexistent")),
    )
    .unwrap_err();
    assert_eq!(
        err,
        Unavailable::NotFound {
            program: "node".to_string(),
            program_env: "LEYLINE_NODE".to_string(),
            helper: true,
            recipe: false,
        }
    );
    assert_eq!(err.reason(), "node was not found");
}

#[test]
fn a_damaged_setup_copy_is_skipped() {
    let p = Places::new();
    let path = p.path();
    // A directory where the program should be is no program.
    let dir = p.setup.parent().unwrap();
    let found = find_in(python_config(), Some(dir), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Path);
    // Nor is a file at the program's place that is not a program: without the right to
    // run where files have a mode, without a program's extension where a program is
    // known by it. `setup_program` gives that place, and it is passed over.
    let home = p.setup.parent().unwrap().join("home");
    let place = home
        .join("indexers")
        .join("python")
        .join("scip-python-0.6.8")
        .join("node_modules")
        .join(".bin")
        .join("scip-python");
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    files::create_new_plain(&place)
        .and_then(|mut file| std::io::Write::write_all(&mut file, b"not a program"))
        .unwrap();
    let env = vars(&[("LEYLINE_HOME", home.as_os_str())]);
    let given = setup_program(python_config(), &env);
    assert_eq!(given.as_deref(), Some(place.as_path()));
    let found = find_in(python_config(), given.as_deref(), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Path);
    // Nor is a copy that has lost its right to run.
    testing::set_mode(&p.setup, 0o644).unwrap();
    if testing::mode_of(&p.setup).unwrap().is_none() {
        testing::cannot_here(
            "a_damaged_setup_copy_is_skipped",
            "files have no mode, so a copy cannot lose its right to run",
        );
        return;
    }
    let found = find_in(python_config(), Some(&p.setup), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.by, FoundBy::Path);
}

#[test]
fn home_from_the_variable() {
    // An absolute folder on every system, to stand for a path given whole.
    let root = std::env::current_dir().unwrap();
    let given = root.join("somewhere").join("my home");
    let env = vars(&[("LEYLINE_HOME", given.as_os_str())]);
    assert_eq!(home(&env), Some(given.clone()));
    let env = vars(&[("LEYLINE_HOME", OsStr::new("relative/home"))]);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(home(&env), Some(cwd.join("relative").join("home")));
    // Not UTF-8: taken as it is.
    let odd = root.join(testing::name_not_utf8());
    assert_eq!(
        home(&vars(&[("LEYLINE_HOME", odd.as_os_str())])),
        Some(odd.clone())
    );
    // Empty is unset.
    let env = vars(&[("LEYLINE_HOME", OsStr::new(""))]);
    assert_eq!(home(&env), None);
    // With the user's home given: what the home gives, as if the variable were unset.
    let h = root.join("h");
    let env = with_home(&h, &[("LEYLINE_HOME", OsStr::new(""))]);
    assert_eq!(home(&env), cache_home(&env));
    assert_eq!(home(&env), home(&with_home(&h, &[])));
    // Where the home variables alone give a cache folder (not on a system that reads it
    // from another variable), that answer is not `None`.
    if sorcerer_leyline_platform::dirs::user_cache_dir(&env).is_some() {
        assert_ne!(home(&env), None);
    }
}

/// Variables holding `pairs` and those that make `home` the user's home folder.
fn with_home(home: &Path, pairs: &[(&str, &OsStr)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let homes = testing::user_home_vars(home);
    let mut all: Vec<(&str, &OsStr)> = homes.iter().map(|(n, v)| (*n, v.as_os_str())).collect();
    all.extend_from_slice(pairs);
    vars(&all)
}

/// Where `home` puts the engine's folder under the user's cache folder that `env` gives,
/// as the platform crate answers it (its tables hold each system's answers).
fn cache_home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    sorcerer_leyline_platform::dirs::user_cache_dir(env).map(|d| d.join("leyline"))
}

#[test]
fn home_without_the_variable() {
    assert_eq!(home(&|_| None), None);
    assert_eq!(home(&with_home(Path::new(""), &[])), None);
    // Absolute folders on every system.
    let root = std::env::current_dir().unwrap();
    let (h, x) = (root.join("h"), root.join("x"));
    let only_home = with_home(&h, &[]);
    let both = with_home(&h, &[("XDG_CACHE_HOME", x.as_os_str())]);
    let only_xdg = vars(&[("XDG_CACHE_HOME", x.as_os_str())]);
    for env in [
        &only_home as &dyn Fn(&str) -> Option<OsString>,
        &both,
        &only_xdg,
    ] {
        assert_eq!(home(env), cache_home(env));
    }
    // A relative or empty XDG_CACHE_HOME is not used.
    for xdg in ["", "relative"] {
        let env = with_home(&h, &[("XDG_CACHE_HOME", OsStr::new(xdg))]);
        assert_eq!(home(&env), cache_home(&env));
        assert_eq!(home(&env), home(&only_home));
    }
}

#[test]
fn the_old_folder_on_a_mac_is_not_the_users_folder_and_is_left_alone() {
    // The folder an earlier Leyline used on macOS, with a copy in it.
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path().join("h");
    let library = h.join("Library");
    let old = copy_dir(
        &library.join("Caches").join("leyline"),
        "python",
        "scip-python",
        "0.6.8",
    );
    std::fs::create_dir_all(&old).unwrap();
    let marker = old.join("marker");
    std::fs::write(&marker, "x").unwrap();
    let env = with_home(&h, &[]);
    let found = home(&env);
    // Wherever the home gives a cache folder (not on a system that reads it from another
    // variable), it gives the user's folder, and that is not under the old one.
    if sorcerer_leyline_platform::dirs::user_cache_dir(&env).is_some() {
        assert_ne!(found, None);
    }
    if let Some(found) = &found {
        assert!(!found.starts_with(&library), "{}", found.display());
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "x");
}

#[test]
fn copy_dir_is_under_indexers() {
    assert_eq!(
        copy_dir(Path::new("/h"), "python", "scip-python", "0.6.8"),
        PathBuf::from("/h/indexers/python/scip-python-0.6.8")
    );
}

/// What `find` looks for as the setup copy: the registered language's recipe, in the
/// user's folder.
#[test]
fn the_setup_program_is_the_recipes() {
    // An absolute folder on every system: on Unix the place below is
    // `<cwd>/h/indexers/python/scip-python-0.6.8/node_modules/.bin/scip-python`.
    let h = std::env::current_dir().unwrap().join("h");
    let env = vars(&[("LEYLINE_HOME", h.as_os_str())]);
    let place = h
        .join("indexers")
        .join("python")
        .join("scip-python-0.6.8")
        .join("node_modules")
        .join(".bin")
        .join("scip-python");
    assert_eq!(setup_program(python_config(), &env), Some(place));
    // A copy there: its program, as the folder holds it.
    let dir = tempfile::tempdir().unwrap();
    let env = vars(&[("LEYLINE_HOME", dir.path().as_os_str())]);
    let bin = dir
        .path()
        .join("indexers")
        .join("python")
        .join("scip-python-0.6.8")
        .join("node_modules")
        .join(".bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = StandIn::new(&bin, "scip-python").write();
    assert_eq!(setup_program(python_config(), &env), Some(program));
    // No home, no copy to look for.
    assert_eq!(setup_program(python_config(), &|_| None), None);
    // A config that is no registered language's has no recipe.
    let mut other = python_config().clone();
    other.indexer = "another".to_string();
    assert_eq!(setup_program(&other, &env), None);
}

/// The lockfile `setup` installs from: every package pinned by a registry URL and a
/// sha512 integrity, none running an install script, the indexer at the recipe's
/// version (goal 5).
#[test]
fn the_lockfile_pins_every_package() {
    let python = sorcerer_leyline_lang::by_name("python").unwrap();
    let lock: serde_json::Value =
        serde_json::from_str(python.setup_file("package-lock.json").unwrap()).unwrap();
    let packages = lock["packages"].as_object().expect("a packages map");
    let root = &packages[""];
    assert_eq!(
        root["dependencies"],
        serde_json::json!({ "@sourcegraph/scip-python": "0.6.8" })
    );
    let others: Vec<(&String, &serde_json::Value)> =
        packages.iter().filter(|(k, _)| !k.is_empty()).collect();
    assert_eq!(others.len(), 61);
    for (name, package) in &others {
        let integrity = package["integrity"].as_str().unwrap_or_default();
        assert!(integrity.starts_with("sha512-"), "{name}: {integrity:?}");
        let resolved = package["resolved"].as_str().unwrap_or_default();
        assert!(
            resolved.starts_with("https://registry.npmjs.org/"),
            "{name}: {resolved:?}"
        );
        assert!(package.get("hasInstallScript").is_none(), "{name}");
    }
    assert_eq!(
        packages["node_modules/@sourcegraph/scip-python"]["version"],
        "0.6.8"
    );
}

#[test]
fn the_recipe_parses() {
    let python = sorcerer_leyline_lang::by_name("python").unwrap();
    let recipe = setup_of(python).expect("python has a setup.toml");
    assert_eq!(recipe.version, "0.6.8");
    assert_eq!(recipe.installer, "npm");
    assert_eq!(recipe.installer_env, "LEYLINE_NPM");
    assert_eq!(
        recipe.args,
        ["ci", "--ignore-scripts", "--no-audit", "--no-fund"]
    );
    assert_eq!(recipe.files, ["package.json", "package-lock.json"]);
    assert_eq!(recipe.program, "node_modules/.bin/scip-python");
    assert_eq!(recipe.sample.path, "sample.py");
    assert_eq!(recipe.sample.text, "x = 1\n");
    for name in &recipe.files {
        let text = python.setup_file(name).expect("the file is carried");
        assert!(!text.is_empty(), "{name}");
    }
    assert_eq!(python.setup_file("absent.json"), None);
    let package = python.setup_file("package.json").unwrap();
    assert!(package.contains("\"@sourcegraph/scip-python\":\"0.6.8\""));
    assert!(!package.contains('^'));
    let lock = python.setup_file("package-lock.json").unwrap();
    assert!(lock.contains("\"@sourcegraph/scip-python\": \"0.6.8\""));
    assert!(!lock.contains("^0.6.8"));
    // Unknown keys are refused.
    let text = python.setup_toml().unwrap();
    assert!(SetupConfig::parse(text).is_ok());
    assert!(SetupConfig::parse(&format!("{text}extra = 1\n")).is_err());
    // Paths inside the folder or the tree are relative, of plain components.
    for (key, value) in [
        ("program", "\"../x\""),
        ("program", "\"/usr/bin/x\""),
        ("program", "\"\""),
        ("program", "\"a/./x\""),
        ("files", "[\"package.json\", \"../package-lock.json\"]"),
        ("files", "[\"/etc/passwd\"]"),
        ("sample", "{ path = \"../sample.py\", text = \"x = 1\\n\" }"),
        (
            "sample",
            "{ path = \"/tmp/sample.py\", text = \"x = 1\\n\" }",
        ),
    ] {
        let changed: String = text
            .lines()
            .map(|line| {
                if line.starts_with(&format!("{key} = ")) {
                    format!("{key} = {value}\n")
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        assert_ne!(changed, text, "{key} is in the recipe");
        assert!(
            SetupConfig::parse(&changed).is_err(),
            "{key} = {value} was taken"
        );
    }
    // A language without a recipe has none.
    let haskell = sorcerer_leyline_lang::by_name("haskell").unwrap();
    assert_eq!(haskell.setup_toml(), None);
    assert!(setup_of(haskell).is_none());
}

#[test]
fn a_name_the_language_calls() {
    let config = python_config();
    assert!(config.calls("__init__"));
    assert!(config.calls("__all__"));
    for name in ["_private", "__mangled", "run", "__", "___", ""] {
        assert!(!config.calls(name), "{name:?}");
    }
    assert!(config.calls("____"));
}
