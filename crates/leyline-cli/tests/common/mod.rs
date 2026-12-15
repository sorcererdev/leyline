//! Helpers shared by the test files that run the binary on scripted histories.
//!
//! Each test file uses some of these and not others.
#![allow(dead_code)]

pub mod corpora;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use sorcerer_leyline_store::{LineageId, LineageStore, Oid, SqliteStore};
use sorcerer_leyline_testkit::TestRepo;

pub struct Out {
    pub stdout: String,
    pub stderr: String,
}

/// A path where no indexer is: what `LEYLINE_SCIP_PYTHON` names for every run unless a
/// test names another, so that no test runs an indexer installed on the machine.
pub const NO_INDEXER: &str = "/nonexistent/leyline-tests/scip-python";

/// The binary, with `LEYLINE_SCIP_PYTHON` set to [`NO_INDEXER`] and `LEYLINE_HOME` set
/// to `home`, so that no copy of an indexer installed on the machine is ever found.
fn leyline(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home);
    cmd
}

/// `leyline -C <repo> --store <store> <args>`, expecting `code`.
pub fn run_in(store: &Path, r: &TestRepo, args: &[&str], code: i32) -> Out {
    run_in_env(store, r, args, code, &[])
}

/// [`run_in`] with these variables set in the child's environment, after
/// `LEYLINE_SCIP_PYTHON` set to [`NO_INDEXER`] and `LEYLINE_HOME` to an empty folder of
/// this run's own, which they may replace.
pub fn run_in_env(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    code: i32,
    env: &[(&str, OsString)],
) -> Out {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    finish(cmd, store, r, args, code)
}

/// `leyline -C <repo> --store <store> <args>` as on a machine where no indexer is
/// installed, expecting `code`: `LEYLINE_SCIP_PYTHON` and `LEYLINE_NODE` unset,
/// `LEYLINE_HOME` an empty folder of this run's own, and `PATH` an empty folder; then
/// these variables, which may replace them.
pub fn run_not_installed(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    code: i32,
    env: &[(&str, OsString)],
) -> Out {
    let home = tempfile::tempdir().unwrap();
    let path = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_NODE")
        .env("PATH", path.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    finish(cmd, store, r, args, code)
}

/// Runs `cmd -C <repo> --store <store> <args>`, expecting `code`.
fn finish(mut cmd: Command, store: &Path, r: &TestRepo, args: &[&str], code: i32) -> Out {
    cmd.arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(store)
        .args(args);
    let out = cmd.assert().code(code).get_output().clone();
    Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

/// [`run_in_env`] expecting no particular code: the output, and the code the binary
/// exited with.
pub fn run_in_env_any(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    env: &[(&str, OsString)],
) -> (Out, i32) {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(store)
        .args(args);
    let out = cmd.output().unwrap();
    let code = out.status.code().expect("the binary exits with a code");
    let out = Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    };
    (out, code)
}

/// `leyline -C <repo> <args>` with the store where it goes by default, in the
/// repository's git directory, and these variables after `LEYLINE_SCIP_PYTHON` set to
/// [`NO_INDEXER`] and `LEYLINE_HOME` to an empty folder of this run's own, expecting
/// success: stdout.
pub fn run_default_store(r: &TestRepo, args: &[&str], env: &[(&str, OsString)]) -> String {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.arg("-C").arg(r.path()).args(args);
    String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap()
}

/// An empty folder for `LEYLINE_HOME`, for a test that runs the binary itself.
pub fn empty_home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// [`run_in`] with a fresh store, expecting success.
pub fn run(r: &TestRepo, args: &[&str]) -> Out {
    let dir = tempfile::tempdir().unwrap();
    run_in(&dir.path().join("s.db"), r, args, 0)
}

pub fn lineage_id(commit: &str, path: &str, name: &str) -> LineageId {
    LineageId::derive(&Oid::from_hex(commit).unwrap(), path, name)
}

/// The lines `out` wrote on stderr after those that say what is being done (`indexed
/// ...`, `running ...`), which are checked to come first.
pub fn after_progress(out: &Out) -> String {
    let progress = |line: &str| line.starts_with("indexed ") || line.starts_with("running ");
    let lines: Vec<&str> = out.stderr.lines().collect();
    let first = lines
        .iter()
        .position(|l| !progress(l))
        .unwrap_or(lines.len());
    assert!(
        lines[first..].iter().all(|l| !progress(l)),
        "progress after the failure: {}",
        out.stderr
    );
    lines[first..].iter().map(|l| format!("{l}\n")).collect()
}

/// Checks that a `guess` is a number in (0, 1] and returns it.
fn checked_guess(v: &Value, context: &str) -> f64 {
    let g = v
        .as_f64()
        .unwrap_or_else(|| panic!("guess is not a number: {v} in {context}"));
    assert!(g > 0.0 && g <= 1.0, "guess {g} out of (0, 1] in {context}");
    g
}

/// A scripted history: a repository, its commits in the order made, and one store that
/// every run of the binary on it shares.
pub struct History {
    pub r: TestRepo,
    pub c: Vec<String>,
    store_dir: tempfile::TempDir,
    /// The fake indexer, its indexes and its log of runs.
    tools: tempfile::TempDir,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub fn new() -> History {
        History {
            r: TestRepo::new(),
            c: Vec::new(),
            store_dir: tempfile::tempdir().unwrap(),
            tools: tempfile::tempdir().unwrap(),
        }
    }

    /// The directory of the fake indexer, its indexes and its log of runs.
    pub fn tools(&self) -> &Path {
        self.tools.path()
    }

    /// Gives the fake indexer `index` under `key`, and writes `.fake-index.pyi` naming it,
    /// so that the tree of the next commit is indexed with it.
    #[cfg(unix)]
    pub fn fake(&self, key: &str, index: Vec<u8>) -> &Self {
        sorcerer_leyline_testkit::fake_indexer(self.tools(), &[(key, index)]);
        self.write(".fake-index.pyi", format!("{key}\n"))
    }

    /// Gives the fake indexer `index` under `key` for the tree of a commit with edits
    /// laid over it, and writes `.fake-index-edited.pyi` naming it, so that the next
    /// commit's tree, edited, is indexed with it; the commit's own run still gives what
    /// [`History::fake`] named.
    #[cfg(unix)]
    pub fn fake_edited(&self, key: &str, index: Vec<u8>) -> &Self {
        sorcerer_leyline_testkit::fake_indexer(self.tools(), &[(key, index)]);
        self.write(
            sorcerer_leyline_testkit::EDITED_INDEX_FILE,
            format!("{key}\n"),
        )
    }

    /// The child's variables that make the fake indexer the one found.
    pub fn fake_env(&self) -> Vec<(&'static str, OsString)> {
        vec![
            (
                "LEYLINE_SCIP_PYTHON",
                self.tools().join("fake-indexer").into_os_string(),
            ),
            ("LEYLINE_NODE", OsString::from("/bin/sh")),
        ]
    }

    /// Runs the binary on the shared store with the fake indexer, expecting `code`.
    pub fn run_fake(&self, args: &[&str], code: i32) -> Out {
        run_in_env(&self.store(), &self.r, args, code, &self.fake_env())
    }

    /// Writes the picky stand-in beside the fake indexer and returns its path: it
    /// copies the indexes [`History::fake`] gives, and fails naming the files a tree's
    /// `.fake-fails.pyi` lists ([`sorcerer_leyline_testkit::picky_indexer`]).
    #[cfg(unix)]
    pub fn picky(&self) -> PathBuf {
        sorcerer_leyline_testkit::picky_indexer(self.tools(), &[])
    }

    /// Writes the stand-in that always fails, `last_line` ending its error output, beside
    /// the fake indexer, and returns its path.
    #[cfg(unix)]
    pub fn failing(&self, last_line: &str) -> PathBuf {
        sorcerer_leyline_testkit::failing_indexer(self.tools(), last_line)
    }

    /// Runs the binary on the shared store with `program` the indexer found, expecting
    /// `code`. Its runs count in [`History::fake_runs`] when it logs them as the fake
    /// does.
    pub fn run_with(&self, program: &Path, args: &[&str], code: i32) -> Out {
        let env = [
            ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
            ("LEYLINE_NODE", OsString::from("/bin/sh")),
        ];
        run_in_env(&self.store(), &self.r, args, code, &env)
    }

    /// How many times the fake indexer has run.
    pub fn fake_runs(&self) -> usize {
        std::fs::read_to_string(self.tools().join("runs.log"))
            .map(|log| log.lines().count())
            .unwrap_or(0)
    }

    pub fn write(&self, rel: &str, contents: impl AsRef<[u8]>) -> &Self {
        self.r.write(rel, contents);
        self
    }

    pub fn remove(&self, rel: &str) -> &Self {
        self.r.remove(rel);
        self
    }

    /// Commits everything and records the commit; returns its index in `c`.
    pub fn commit(&mut self, message: &str) -> usize {
        let id = self.r.commit(message);
        self.c.push(id);
        self.c.len() - 1
    }

    /// Records a commit made directly on `r` (a merge, say); returns its index.
    pub fn record(&mut self, id: String) -> usize {
        self.c.push(id);
        self.c.len() - 1
    }

    pub fn store(&self) -> PathBuf {
        self.store_dir.path().join("s.db")
    }

    /// Runs the binary on the shared store, expecting success.
    pub fn run(&self, args: &[&str]) -> Out {
        run_in(&self.store(), &self.r, args, 0)
    }

    /// `cN` for a commit recorded here, else the full id.
    pub fn name(&self, id: &str) -> String {
        match self.c.iter().position(|c| c == id) {
            Some(n) => format!("c{n}"),
            None => id.to_string(),
        }
    }

    /// `lineage TARGET --at AT --json`, parsed.
    pub fn lineage_json(&self, target: &str, at: &str) -> Value {
        let out = self.run(&["lineage", target, "--at", at, "--json"]);
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
    }

    /// The events of `target`'s lineage at `at`, one line each:
    /// `cN kind address [from X] [renaming a->b, ...] [copied_from <hex>] [guess]`.
    /// A guess is checked to be in (0, 1]; [`History::guesses`] gives the values.
    pub fn events(&self, target: &str, at: &str) -> Vec<String> {
        let v = self.lineage_json(target, at);
        v["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| self.event_line(e))
            .collect()
    }

    fn event_line(&self, e: &Value) -> String {
        let mut s = format!(
            "{} {} {}",
            self.name(e["commit"].as_str().unwrap()),
            e["kind"].as_str().unwrap(),
            e["address"].as_str().unwrap()
        );
        if let Some(from) = e["from"].as_str() {
            s.push_str(&format!(" from {from}"));
        }
        let renaming = e["renaming"].as_array().unwrap();
        if !renaming.is_empty() {
            let pairs: Vec<String> = renaming
                .iter()
                .map(|p| format!("{}->{}", p[0].as_str().unwrap(), p[1].as_str().unwrap()))
                .collect();
            s.push_str(&format!(" renaming {}", pairs.join(",")));
        }
        if let Some(src) = e["copied_from"].as_str() {
            s.push_str(&format!(" copied_from {src}"));
        }
        if !e["guess"].is_null() {
            checked_guess(&e["guess"], &s);
            s.push_str(" guess");
        }
        s
    }

    /// The guess scores of `target`'s events at `at`, `None` where there is none.
    pub fn guesses(&self, target: &str, at: &str) -> Vec<Option<f64>> {
        let v = self.lineage_json(target, at);
        v["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["guess"].as_f64())
            .collect()
    }

    /// The events the store holds for a lineage, in the same form as
    /// [`History::events`]: the way to see a lineage that no longer exists at any
    /// revision `lineage` can name (one that was deleted). Run after indexing.
    pub fn stored_events(&self, lineage: LineageId) -> Vec<String> {
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = SqliteStore::open(&self.store(), &languages).unwrap();
        store
            .events(lineage)
            .unwrap()
            .iter()
            .map(|e| {
                let address = |p: &str, n: &str| {
                    if n.is_empty() {
                        p.to_string()
                    } else {
                        format!("{p}:{n}")
                    }
                };
                let mut s = format!(
                    "{} {} {}",
                    self.name(&e.commit.to_hex()),
                    e.kind.as_str(),
                    address(&e.path, &e.name)
                );
                if let Some((p, n)) = &e.from {
                    s.push_str(&format!(" from {}", address(p, n)));
                }
                if !e.renaming.is_empty() {
                    let pairs: Vec<String> = e
                        .renaming
                        .iter()
                        .map(|(a, b)| format!("{a}->{b}"))
                        .collect();
                    s.push_str(&format!(" renaming {}", pairs.join(",")));
                }
                if let Some(src) = e.copied_from {
                    s.push_str(&format!(" copied_from {}", src.to_hex()));
                }
                if let Some(g) = e.guess {
                    checked_guess(&Value::from(g), &s);
                    s.push_str(" guess");
                }
                s
            })
            .collect()
    }

    /// `diff A B --json --no-deps`, parsed, with `from` and `to` checked against the two commits
    /// and removed, and every `guess` that is a number checked to be in (0, 1] and
    /// replaced by the string `"guess"`.
    pub fn diff(&self, a: &str, b: &str) -> Value {
        let out = self.run(&["diff", a, b, "--json", "--no-deps"]);
        let mut v: Value =
            serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout));
        let resolve = |rev: &str| self.r.git(&["rev-parse", &format!("{rev}^{{commit}}")]);
        assert_eq!(v["from"], resolve(a).as_str());
        assert_eq!(v["to"], resolve(b).as_str());
        let o = v.as_object_mut().unwrap();
        o.remove("from");
        o.remove("to");
        mark_guesses(&mut v);
        v
    }
}

/// Replaces each numeric `guess` with `"guess"`, after checking its range.
pub fn mark_guesses(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                if k == "guess" && x.is_number() {
                    checked_guess(x, "diff");
                    *x = Value::from("guess");
                } else {
                    mark_guesses(x);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(mark_guesses),
        _ => {}
    }
}

/// The `dependency_half` entry of a diff run with `--no-deps`, for a language with a
/// file at either end: Python's indexer is skipped, and Haskell has none.
pub fn no_indexer(language: &str) -> Value {
    let (status, reason) = match language {
        "python" => ("skipped", "--no-deps was given"),
        _ => ("none", "no indexer for this language"),
    };
    serde_json::json!({
        "language": language, "status": status, "reason": reason,
        "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
        "distrusted": null, "recovered": null
    })
}

/// The diff JSON (as [`History::diff`] gives it) of a diff that reports nothing, with
/// `formatting_only_files` files changed only in formatting, between commits with files
/// of `languages` (in name order), run with `--no-deps`.
pub fn empty_diff(formatting_only_files: u64, languages: &[&str]) -> Value {
    serde_json::json!({
        "added": [],
        "removed": [],
        "changed": [],
        "reordered": [],
        "moved": [],
        "references_updated": [],
        "formatting_only_files": formatting_only_files,
        "dependency_half": {
            "languages": languages.iter().map(|l| no_indexer(l)).collect::<Vec<_>>()
        },
        "through_dependency": null
    })
}

/// The `references_updated` list of a diff (as [`History::diff`] gives it) for these
/// addresses, none of them paired by a guess.
pub fn updated(addresses: &[&str]) -> Value {
    addresses
        .iter()
        .map(|a| serde_json::json!({ "address": a, "guess": null }))
        .collect()
}

/// The trait impl whose method's address has a path in the trait and spaces.
const RUST_DISPLAY_FOO: &str = "\
impl fmt::Display for Foo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, \"{}x{}\", self.width, self.height)
    }
}
";

/// A second `fmt`, so that the bare name matches two definitions.
const RUST_DISPLAY_BAR: &str = "\
impl fmt::Display for Bar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, \"bar of {}\", self.width + self.height)
    }
}
";

const RUST_AREA: &str = "    pub fn area(&self) -> u32 {
        let total = self.width * self.height;
        if total > 100 { total - 1 } else { total + 1 }
    }
";

const RUST_SCALE: &str = "\
pub fn scale(foo: &Foo, by: u32) -> Foo {
    let width = foo.width * by;
    let height = foo.height * by;
    Foo::new(width, height)
}
";

const RUST_CLAMP: &str = "\
pub fn clamp_value(value: u32, low: u32, high: u32) -> u32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}
";

const RUST_TWICE: &str = "pub fn twice(x: u32) -> u32 {\n    x * 2\n}\n";

/// `src/shapes.rs`: `area` in `impl Foo` or in `impl Bar`, `display` the Display impl
/// of `Foo`, `scale` the function `scale` under its name of the moment, and
/// `clamp_value` at the end when `clamp`.
fn rust_shapes(area_in_bar: bool, display: &str, scale: &str, clamp: bool) -> String {
    let (foo_area, bar_area) = if area_in_bar {
        (String::new(), format!("\n{RUST_AREA}"))
    } else {
        (format!("\n{RUST_AREA}"), String::new())
    };
    let mut s = format!(
        "use std::fmt;\n\n\
         pub struct Foo {{\n    pub width: u32,\n    pub height: u32,\n}}\n\n\
         impl Foo {{\n    pub fn new(width: u32, height: u32) -> Foo {{\n        \
         Foo {{ width, height }}\n    }}\n{foo_area}}}\n\n\
         pub struct Bar {{\n    pub width: u32,\n    pub height: u32,\n}}\n\n\
         impl Bar {{\n    pub fn label(&self) -> String {{\n        \
         format!(\"bar {{}}\", self.width + self.height)\n    }}\n{bar_area}}}\n\n\
         {display}\n{RUST_DISPLAY_BAR}\n{scale}"
    );
    if clamp {
        s.push_str(&format!("\n{RUST_CLAMP}"));
    }
    s
}

/// A Rust history of four commits: `c0` creates `src/shapes.rs` and `src/util.rs`;
/// `c1` renames `scale` to `resize` and edits the body of
/// `src/shapes.rs:impl fmt::Display for Foo.fmt`; `c2` moves `clamp_value` from
/// `src/util.rs` to `src/shapes.rs`; `c3` moves `area` from `impl Foo` to `impl Bar`
/// in the same file.
pub fn rust_history() -> History {
    let display_edited = RUST_DISPLAY_FOO.replace("{}x{}", "{} by {}");
    let resize = RUST_SCALE.replace("scale", "resize");
    let mut h = History::new();
    h.write(
        "src/shapes.rs",
        rust_shapes(false, RUST_DISPLAY_FOO, RUST_SCALE, false),
    )
    .write("src/util.rs", format!("{RUST_CLAMP}\n{RUST_TWICE}"));
    h.commit("create");
    h.write(
        "src/shapes.rs",
        rust_shapes(false, &display_edited, &resize, false),
    );
    h.commit("rename scale, edit fmt");
    h.write(
        "src/shapes.rs",
        rust_shapes(false, &display_edited, &resize, true),
    )
    .write("src/util.rs", RUST_TWICE);
    h.commit("move clamp_value to another file");
    h.write(
        "src/shapes.rs",
        rust_shapes(true, &display_edited, &resize, true),
    );
    h.commit("move area to another impl block");
    h
}

const ALPHA: &str = "\
class Alpha:
    def one(self, x):
        total = x * 2 + 1
        if total > 10:
            return total + helper(x)
        return total

    def two(self, y):
        value = y - 3
        while value > 0:
            value = value // 2
        return value

    def three(self, z):
        items = [z, z + 1, z + 2]
        for item in items:
            record(item)
        return len(items)

    def flag(self):
        return True

    def label(self):
        return fmt(self)
";

const FMT: &str = "\
def fmt(thing):
    text = str(thing)
    if len(text) > 20:
        text = text[:20] + \"...\"
    return text.strip()


def show(thing):
    return fmt(thing) + \"!\"
";

/// A history whose second commit renames a class, moves it to another file and edits
/// one of its methods, and renames a function that another of its methods and a
/// function beside it call. The class is linked by its members, as a guess, and so is
/// every member that link carries: `flag` only moved with its container, and `label`
/// had its reference updated as well. Returns the repository and the two commits.
pub fn guessed_class() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("pkg/a.py", ALPHA);
    r.write("pkg/util.py", FMT);
    let c1 = r.commit("first");
    r.mv("pkg/a.py", "lib/b.py");
    r.write(
        "lib/b.py",
        ALPHA
            .replace("Alpha", "Beta")
            .replace("x * 2 + 1", "x * 5 - 7")
            .replace("total + helper(x)", "total - other(x, x)")
            .replace("fmt", "format_thing"),
    );
    r.write("pkg/util.py", FMT.replace("fmt", "format_thing"));
    let c2 = r.commit("rename, move and edit the class; rename fmt");
    (r, c1, c2)
}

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
