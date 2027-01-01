//! A scripted history: a repository, its commits and one store, and the lines of its
//! events as the tests compare them.

use std::cell::OnceCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sorcerer_leyline_platform::testing;
use sorcerer_leyline_store::{LineageId, LineageStore, Oid, SqliteStore};
use sorcerer_leyline_testkit::{Made, TestRepo, helper_program};

use super::diff_json::{checked_guess, mark_guesses};
use super::run::{Out, run_in, run_in_env};

/// The ways `test` makes a commit that holds `paths`: in git's index, on every system;
/// then from files on disk, where the file system holds every name of every path. Where
/// it does not, says so through `cannot_here`: the on-disk half of `test` does not run.
pub fn ways_to_make(test: &str, paths: &[&str]) -> Vec<Made> {
    let dir = tempfile::tempdir().unwrap();
    // So that only a refusal of these names, and not a folder that takes no file at all,
    // makes the on-disk half return early.
    assert!(
        testing::can_hold_name(dir.path(), "plain.py"),
        "the temporary folder {} takes no file at all, not even plain.py",
        dir.path().display()
    );
    let held = paths.iter().all(|path| {
        path.split('/')
            .all(|name| testing::can_hold_name(dir.path(), name))
    });
    if held {
        vec![Made::InIndex, Made::OnDisk]
    } else {
        testing::cannot_here(
            test,
            &format!(
                "the file system cannot hold a name of {paths:?}, so the commit is made in git's index alone"
            ),
        );
        vec![Made::InIndex]
    }
}

pub fn lineage_id(commit: &str, path: &str, name: &str) -> LineageId {
    LineageId::derive(&Oid::from_hex(commit).unwrap(), path, name)
}

/// A scripted history: a repository, its commits in the order made, and one store that
/// every run of the binary on it shares.
pub struct History {
    pub r: TestRepo,
    pub c: Vec<String>,
    store_dir: tempfile::TempDir,
    /// The fake indexer, its indexes and its log of runs.
    tools: tempfile::TempDir,
    /// The helper the indexer is found with, written in `tools` when first asked.
    node: OnceCell<PathBuf>,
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
            node: OnceCell::new(),
        }
    }

    /// The directory of the fake indexer, its indexes and its log of runs.
    pub fn tools(&self) -> &Path {
        self.tools.path()
    }

    /// Gives the fake indexer `index` under `key`, and writes `.fake-index.pyi` naming it,
    /// so that the tree of the next commit is indexed with it.
    pub fn fake(&self, key: &str, index: Vec<u8>) -> &Self {
        sorcerer_leyline_testkit::fake_indexer(self.tools(), &[(key, index)]);
        self.write(".fake-index.pyi", format!("{key}\n"))
    }

    /// Gives the fake indexer `index` under `key` for the tree of a commit with edits
    /// laid over it, and writes `.fake-index-edited.pyi` naming it, so that the next
    /// commit's tree, edited, is indexed with it; the commit's own run still gives what
    /// [`History::fake`] named.
    pub fn fake_edited(&self, key: &str, index: Vec<u8>) -> &Self {
        sorcerer_leyline_testkit::fake_indexer(self.tools(), &[(key, index)]);
        self.write(
            sorcerer_leyline_testkit::EDITED_INDEX_FILE,
            format!("{key}\n"),
        )
    }

    /// Where [`History::fake`] writes the fake indexer: `fake-indexer` in [`History::tools`],
    /// with the system's extension for a program.
    pub fn fake_program(&self) -> PathBuf {
        self.tools()
            .join(format!("fake-indexer{}", std::env::consts::EXE_SUFFIX))
    }

    /// The helper program the indexer is found with (`LEYLINE_NODE`): a stand-in in
    /// [`History::tools`] that does nothing, which the stand-in indexers never run.
    pub fn node(&self) -> &Path {
        self.node.get_or_init(|| helper_program(self.tools()))
    }

    /// The child's variables that make the fake indexer the one found.
    pub fn fake_env(&self) -> Vec<(&'static str, OsString)> {
        vec![
            ("LEYLINE_SCIP_PYTHON", self.fake_program().into_os_string()),
            ("LEYLINE_NODE", self.node().as_os_str().to_owned()),
        ]
    }

    /// Runs the binary on the shared store with the fake indexer, expecting `code`.
    pub fn run_fake(&self, args: &[&str], code: i32) -> Out {
        run_in_env(&self.store(), &self.r, args, code, &self.fake_env())
    }

    /// Writes the picky stand-in beside the fake indexer and returns its path: it
    /// copies the indexes [`History::fake`] gives, and fails naming the files a tree's
    /// `.fake-fails.pyi` lists ([`sorcerer_leyline_testkit::picky_indexer`]).
    pub fn picky(&self) -> PathBuf {
        sorcerer_leyline_testkit::picky_indexer(self.tools(), &[])
    }

    /// Writes the stand-in that always fails, `last_line` ending its error output, beside
    /// the fake indexer, and returns its path.
    pub fn failing(&self, last_line: &str) -> PathBuf {
        sorcerer_leyline_testkit::failing_indexer(self.tools(), last_line)
    }

    /// Runs the binary on the shared store with `program` the indexer found, expecting
    /// `code`. Its runs count in [`History::fake_runs`] when it logs them as the fake
    /// does.
    pub fn run_with(&self, program: &Path, args: &[&str], code: i32) -> Out {
        let env = [
            ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
            ("LEYLINE_NODE", self.node().as_os_str().to_owned()),
        ];
        run_in_env(&self.store(), &self.r, args, code, &env)
    }

    /// How many times the fake indexer has run.
    pub fn fake_runs(&self) -> usize {
        std::fs::read_to_string(self.tools().join("runs.log"))
            .map(|log| log.lines().count())
            .unwrap_or(0)
    }

    /// How many times the fake indexer has been asked its version: the times it was
    /// started, less the times it ran in a tree.
    pub fn fake_version_asks(&self) -> usize {
        let lines = |name: &str| {
            std::fs::read_to_string(self.tools().join(name))
                .map(|log| log.lines().count())
                .unwrap_or(0)
        };
        lines(sorcerer_leyline_testkit::STARTS_LOG) - lines("runs.log")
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
