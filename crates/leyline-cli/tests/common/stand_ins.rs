//! Stand-ins for the indexer and its installer, and the run of `leyline setup` on them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use sorcerer_leyline_platform::{files, testing};
use sorcerer_leyline_testkit::{StandIn, helper_program};

use super::run::Out;

/// An executable file at `path` holding `text`, written by the test process itself. Only
/// `live.rs` uses it, until its scripts become stand-ins: every other test makes its
/// programs with the testkit's `StandIn`, which never writes a runnable file from here.
pub fn executable(path: &Path, text: &str) -> PathBuf {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, text).unwrap();
    testing::set_mode(path, 0o755).unwrap();
    path.to_path_buf()
}

/// A stand-in indexer, to be written at `at` (with the system's extension for a program):
/// it says `version` when asked its version; asked to index, it copies the index the
/// tree's `.fake-index.pyi` names from `tools`, as the fake indexer does, when the tree has
/// that file; else, when the tree has the recipe's sample (the tree `setup` proves a copy
/// on), it copies `tools/setup-sample.scip`, a real index holding the sample, which this
/// writes; otherwise it writes a file that is not empty and is not an index at the path
/// after `--output`.
pub fn stand_in_indexer(version: &str, tools: &Path, at: &Path) -> StandIn {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let sample = &sorcerer_leyline_deps::setup_of(python).unwrap().sample;
    let sample_index = tools.join("setup-sample.scip");
    std::fs::write(
        &sample_index,
        sorcerer_leyline_deps::testing::FakeIndex::new(python, &[(&sample.path, &sample.text)])
            .scip(),
    )
    .unwrap();
    let name = at
        .file_name()
        .and_then(|n| n.to_str())
        .expect("a file name");
    let mut indexer = StandIn::new(at.parent().unwrap_or(Path::new("")), name);
    indexer
        .version(version)
        .if_exists(Path::new(".fake-index.pyi"), |then| {
            then.copy_index_plain(tools).exit(0);
        })
        .if_exists(Path::new(&sample.path), |then| {
            then.copy_file(&sample_index).exit(0);
        })
        .write_output(b"index");
    indexer
}

/// The copy's folder of the registered recipe under `home`, and the place of its program
/// inside it, joined a component at a time as the engine joins it. A stand-in written at
/// that place gets the system's extension for a program; [`program_at`] finds it.
pub fn setup_copy(home: &Path) -> (PathBuf, PathBuf) {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = sorcerer_leyline_deps::config_of(python).expect("python has a deps.toml");
    let recipe = sorcerer_leyline_deps::setup_of(python).expect("python has a setup.toml");
    let folder =
        sorcerer_leyline_deps::copy_dir(home, python.name, &config.indexer, &recipe.version);
    let place = Path::new(&recipe.program)
        .components()
        .fold(folder.clone(), |path, c| path.join(c));
    (folder, place)
}

/// The program the system would run at `place`, as its folder holds it.
pub fn program_at(place: &Path) -> Option<PathBuf> {
    files::program_on(place.parent()?, place.file_name()?.to_str()?)
}

/// A stand-in installer at `dir/installer` (with the system's extension for a program),
/// named through `LEYLINE_NPM` in place of the real one: it adds a line to
/// `dir/installs.log` each time it runs, then writes the [`stand_in_indexer`] of `version`
/// and `tools` at the recipe's program, in the folder it runs in. It fetches nothing.
pub fn stand_in_installer(dir: &Path, version: &str, tools: &Path) -> PathBuf {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let program = Path::new(&sorcerer_leyline_deps::setup_of(python).unwrap().program);
    StandIn::new(dir, "installer")
        .log(&dir.join("installs.log"))
        .write_stand_in(program, &stand_in_indexer(version, tools, program))
        .write()
}

/// How many times the stand-in installer of `dir` has run.
pub fn installs(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("installs.log")).map_or(0, |t| t.lines().count())
}

/// `leyline setup` run from `cwd`, expecting `code`, with `LEYLINE_HOME` set to `home`,
/// `LEYLINE_SCIP_PYTHON` unset, `PATH` an empty folder, `LEYLINE_NODE` set to a helper
/// stand-in that does nothing, and `LEYLINE_NPM` to `installer`; then these variables,
/// which may replace them, and those of `remove` unset.
pub fn run_setup(
    home: &Path,
    installer: &Path,
    cwd: &Path,
    code: i32,
    env: &[(&str, OsString)],
    remove: &[&str],
) -> Out {
    let path = tempfile::tempdir().unwrap();
    let helpers = tempfile::tempdir().unwrap();
    let node = helper_program(helpers.path());
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env("LEYLINE_HOME", home)
        .env("PATH", path.path())
        .env("LEYLINE_NODE", &node)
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
