//! Stand-ins for the indexer and its installer, and the run of `leyline setup` on them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use assert_cmd::Command;

use super::run::Out;

/// An executable file at `path` holding `text`.
#[cfg(unix)]
pub fn executable(path: &Path, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

/// A stand-in indexer: it says `version` when asked its version; asked to index, it
/// copies the index the tree's `.fake-index.pyi` names from `tools`, as the fake indexer
/// does, when the tree has that file; else, when the tree has the recipe's sample (the
/// tree `setup` proves a copy on), it copies `tools/setup-sample.scip`, a real index
/// holding the sample, which this writes; otherwise it writes a file that is not empty
/// and is not an index at the path after `--output`.
pub fn stand_in_indexer(version: &str, tools: &Path) -> String {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let sample = &sorcerer_leyline_deps::setup_of(python).unwrap().sample;
    std::fs::write(
        tools.join("setup-sample.scip"),
        sorcerer_leyline_deps::testing::FakeIndex::new(python, &[(&sample.path, &sample.text)])
            .scip(),
    )
    .unwrap();
    let tools = tools.to_str().expect("a UTF-8 directory");
    assert!(!tools.contains('\''), "{tools} holds a quote");
    format!(
        "#!/bin/sh\n\
         for a in \"$@\"; do\n\
         \x20 if [ \"$a\" = --version ]; then echo '{version}'; exit 0; fi\n\
         done\n\
         out=\n\
         prev=\n\
         for a in \"$@\"; do\n\
         \x20 if [ \"$prev\" = --output ]; then out=$a; fi\n\
         \x20 prev=$a\n\
         done\n\
         if [ -f .fake-index.pyi ]; then\n\
         \x20 read -r key < .fake-index.pyi\n\
         \x20 exec /bin/cp '{tools}'/\"$key.scip\" \"$out\"\n\
         fi\n\
         if [ -f '{sample}' ]; then\n\
         \x20 exec /bin/cp '{tools}'/setup-sample.scip \"$out\"\n\
         fi\n\
         printf index > \"$out\"\n",
        sample = sample.path,
    )
}

/// Where the program of the registered recipe is, inside its copy's folder under `home`.
pub fn setup_copy(home: &Path) -> (PathBuf, PathBuf) {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = sorcerer_leyline_deps::config_of(python).expect("python has a deps.toml");
    let recipe = sorcerer_leyline_deps::setup_of(python).expect("python has a setup.toml");
    let folder =
        sorcerer_leyline_deps::copy_dir(home, python.name, &config.indexer, &recipe.version);
    let program = folder.join(&recipe.program);
    (folder, program)
}

/// A stand-in installer at `dir/installer`, named through `LEYLINE_NPM` in place of
/// the real one: it adds a line to `dir/installs.log` each time it runs, then writes
/// `indexer` at the recipe's program, in the folder it runs in. It fetches nothing.
#[cfg(unix)]
pub fn stand_in_installer(dir: &Path, indexer: &str) -> PathBuf {
    let shown = dir.to_str().expect("a UTF-8 directory");
    assert!(!shown.contains('\''), "{shown} holds a quote");
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let program = &sorcerer_leyline_deps::setup_of(python).unwrap().program;
    let parent = Path::new(program).parent().unwrap().display().to_string();
    // `setup` runs it with the tests' `PATH`, which holds nothing: every program by its
    // path.
    executable(
        &dir.join("installer"),
        &format!(
            "#!/bin/sh\n\
             echo run >> '{shown}/installs.log'\n\
             /bin/mkdir -p '{parent}'\n\
             /bin/cat > '{program}' <<'END_OF_INDEXER'\n\
             {indexer}\
             END_OF_INDEXER\n\
             /bin/chmod +x '{program}'\n"
        ),
    )
}

/// How many times the stand-in installer of `dir` has run.
pub fn installs(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("installs.log")).map_or(0, |t| t.lines().count())
}

/// `leyline setup` run from `cwd`, expecting `code`, with `LEYLINE_HOME` set to `home`,
/// `LEYLINE_SCIP_PYTHON` unset, `PATH` an empty folder, `LEYLINE_NODE` set to
/// `/bin/sh`, and `LEYLINE_NPM` to `installer`; then these variables, which may
/// replace them, and those of `remove` unset.
pub fn run_setup(
    home: &Path,
    installer: &Path,
    cwd: &Path,
    code: i32,
    env: &[(&str, OsString)],
    remove: &[&str],
) -> Out {
    let path = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env("LEYLINE_HOME", home)
        .env("PATH", path.path())
        .env("LEYLINE_NODE", "/bin/sh")
        .env("LEYLINE_NPM", installer);
    for (name, value) in env {
        cmd.env(name, value);
    }
    for name in remove {
        cmd.env_remove(name);
    }
    cmd.current_dir(cwd).arg("setup");
    let out = cmd.assert().code(code).get_output().clone();
    Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}
