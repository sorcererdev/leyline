//! The indexer's data file, and running an indexer: found by the variable its data file
//! names or on a search path given to `find_in`, isolated as the recipe says, failing
//! with one line, and killed after its budget. The indexers here are shell scripts; no
//! test sets a variable of its own process.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use montjoie_deps::{Columns, DepsConfig, Found, Unavailable, config_of, find_in, run};
use montjoie_testkit::fake_indexer;

fn python_config() -> &'static DepsConfig {
    let python = montjoie_lang::by_name("python").expect("python is registered");
    config_of(python).expect("python has a deps.toml")
}

/// An executable script at `dir/name` with the given body after `#!/bin/sh`.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The variables a test hands `find_in`: the program's override and the helper's,
/// which points at any executable (the fakes do not run it).
fn env_for(program: &Path) -> impl Fn(&str) -> Option<OsString> {
    let program = program.as_os_str().to_owned();
    move |name: &str| match name {
        "MONTJOIE_SCIP_PYTHON" => Some(program.clone()),
        "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
        _ => None,
    }
}

/// Finds `program` through its override, as `find` would with that variable set.
fn found(program: &Path) -> Found {
    find_in(python_config(), &env_for(program), None).expect("the program is found")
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
    assert_eq!(config.indexer, "scip-python");
    assert_eq!(config.program, "scip-python");
    assert_eq!(config.program_env, "MONTJOIE_SCIP_PYTHON");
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
    assert_eq!(config.star, ["wildcard_import"]);
    // `star` is required, like `binds`: left out, the file is refused.
    let text = montjoie_lang::by_name("python")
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
    let helpers: Vec<(&str, &str)> = config
        .helpers
        .iter()
        .map(|h| (h.program.as_str(), h.program_env.as_str()))
        .collect();
    assert_eq!(helpers, [("node", "MONTJOIE_NODE")]);
    assert_eq!(config.modules.symbol_suffix, "/__init__:");
    assert_eq!(config.modules.separator, ".");
    assert_eq!(
        config.modules.files,
        [
            "{name}.py",
            "{name}.pyi",
            "{name}/__init__.py",
            "{name}/__init__.pyi"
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
    let python = montjoie_lang::by_name("python").unwrap();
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
    let python = montjoie_lang::by_name("python").unwrap();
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
    let haskell = montjoie_lang::by_name("haskell").unwrap();
    assert!(config_of(haskell).is_none());
}

#[test]
fn finds_the_program_env_names() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let found = found(&fake);
    assert_eq!(found.program, fake);
    assert_eq!(found.version, "fake 1.0");
    assert_eq!(
        found.helpers,
        [("node".to_string(), PathBuf::from("/bin/sh"))]
    );
    // A version query is not an indexing run.
    assert!(!dir.path().join("runs.log").exists());
}

#[test]
fn finds_the_program_on_the_search_path() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    std::fs::copy(&fake, bin.join("scip-python")).unwrap();
    std::fs::copy("/bin/sh", bin.join("node")).unwrap();
    let path = std::env::join_paths([Path::new("/nonexistent"), &bin]).unwrap();
    let found = find_in(python_config(), &|_| None, Some(&path)).unwrap();
    assert_eq!(found.program, bin.join("scip-python"));
    assert_eq!(found.helpers, [("node".to_string(), bin.join("node"))]);
    assert_eq!(found.version, "fake 1.0");
}

#[test]
fn not_found_when_absent() {
    let err = find_in(python_config(), &|_| None, Some(OsStr::new(""))).unwrap_err();
    assert_eq!(
        err,
        Unavailable::NotFound {
            program: "scip-python".to_string(),
            program_env: "MONTJOIE_SCIP_PYTHON".to_string(),
        }
    );
    assert_eq!(err.status(), "unavailable");
    assert_eq!(
        err.reason(),
        "scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH"
    );
    assert!(find_in(python_config(), &|_| None, None).is_err());
    // An empty override is no override.
    let empty = |_: &str| Some(OsString::new());
    assert!(find_in(python_config(), &empty, None).is_err());
}

#[test]
fn a_path_that_is_not_an_executable_file_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain");
    std::fs::write(&plain, "#!/bin/sh\n").unwrap();
    for program in [plain.as_path(), dir.path()] {
        let err = find_in(python_config(), &env_for(program), None).unwrap_err();
        assert!(matches!(err, Unavailable::NotFound { .. }), "{err:?}");
    }
}

#[test]
fn a_missing_helper_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_indexer(dir.path(), &[]);
    let env = |name: &str| (name == "MONTJOIE_SCIP_PYTHON").then(|| fake.as_os_str().to_owned());
    let err = find_in(python_config(), &env, Some(OsStr::new("/nonexistent"))).unwrap_err();
    assert_eq!(
        err.reason(),
        "node was not found; set MONTJOIE_NODE or put it on PATH"
    );
}

#[test]
fn a_failing_version_command_is_failed() {
    let dir = tempfile::tempdir().unwrap();
    let bad = script(dir.path(), "bad", "echo 'no such option' >&2\nexit 2");
    let err = find_in(python_config(), &env_for(&bad), None).unwrap_err();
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
    .unwrap_err();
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
    let program = script(
        dir.path(),
        "args",
        &format!(
            "for a in \"$@\"; do echo \"$a\"; done > '{}'\n/bin/pwd -P >> '{}'\n\
             for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n\
             /bin/cat \"$8\" > \"${{10}}\"",
            args.display(),
            args.display()
        ),
    );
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
    // The working directory is the tree's root.
    assert_eq!(Path::new(&lines[10]), tree.canonicalize().unwrap());
}

#[test]
fn a_failing_program_is_failed_with_its_last_line() {
    let dir = tempfile::tempdir().unwrap();
    let program = script(
        dir.path(),
        "fails",
        "for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n\
         echo 'first line' >&2\nprintf 'the \\033[1mlast\\033[0m line\\n\\n' >&2\nexit 3",
    );
    let found = found(&program);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let err = run(
        python_config(),
        &found,
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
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
    let program = script(
        dir.path(),
        "long",
        &format!(
            "for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n\
             echo '{}' >&2\nexit 1",
            "é".repeat(300)
        ),
    );
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
    let err = run(
        python_config(),
        &found(&program),
        &tree,
        &scratch,
        Duration::from_secs(30),
    )
    .unwrap_err();
    let Unavailable::Failed { reason, .. } = err else {
        panic!("{err:?}")
    };
    assert_eq!(reason, "é".repeat(200));
}

#[test]
fn no_output_is_failed() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [("silent", "exit 0"), ("empty", ": > \"${10}\"")] {
        let program = script(
            dir.path(),
            name,
            &format!(
                "for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n{body}"
            ),
        );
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
        .unwrap_err();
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
    let program = script(
        dir.path(),
        "slow",
        &format!(
            "for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n\
             echo $$ > '{}'\nexec /bin/sleep 30",
            pid_file.display()
        ),
    );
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
    .unwrap_err();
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
    let alive = std::process::Command::new("/bin/kill")
        .args(["-0", pid.trim()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success();
    assert!(!alive, "process {} is still running", pid.trim());
    assert_empty(&scratch);
}

#[test]
fn the_child_sees_only_the_recipes_environment() {
    let dir = tempfile::tempdir().unwrap();
    let program = script(
        dir.path(),
        "env",
        "for a in \"$@\"; do [ \"$a\" = --version ] && echo v1 && exit 0; done\n\
         /usr/bin/env > \"${10}\"\n\
         /bin/ls \"$PATH\" >> \"${10}\"",
    );
    let found = found(&program);
    let (tree, scratch) = tree_and_scratch(dir.path(), "unused");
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
    // The shell running the script sets `PWD`, `SHLVL` and `_` itself; the runner gives
    // `PATH` and nothing else.
    let shells = BTreeSet::from(["PWD", "SHLVL", "_"]);
    let given: BTreeSet<&str> = names.difference(&shells).copied().collect();
    assert_eq!(given, BTreeSet::from(["PATH"]));
    // This process's variables, set by cargo (which sets `CARGO_MANIFEST_DIR` for a
    // test) and by the shell that started it, are not inherited.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(!names.contains("CARGO_MANIFEST_DIR") && !names.contains("HOME"));
    // PATH is one absolute directory holding only the helpers.
    let path = vars.iter().find_map(|l| l.strip_prefix("PATH=")).unwrap();
    assert!(
        !path.contains(':') && Path::new(path).is_absolute(),
        "{path}"
    );
    assert_eq!(listing, ["node"]);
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
