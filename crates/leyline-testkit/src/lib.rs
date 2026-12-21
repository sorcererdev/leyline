//! Builds small git repositories for tests, isolated from the machine's git configuration,
//! and stand-ins for the programs the engine runs ([`stand_in`]).

pub mod stand_in;

pub use stand_in::{StandIn, helper_program};

use std::cell::Cell;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use tempfile::TempDir;

/// 2026-01-01T00:00:00Z in seconds since the epoch: the date of a first commit.
const START: u64 = 1_767_225_600;

/// A throwaway git repository with reproducible commit ids.
pub struct TestRepo {
    dir: TempDir,
    commits: Cell<u32>,
}

/// One commit of a history written by [`TestRepo::import`]: its parents, as positions
/// of earlier commits in the same call, and every file of its tree as (path, contents).
/// No parent makes a root commit; two or more make a merge, the first being the first
/// parent.
pub struct Snapshot {
    pub parents: Vec<usize>,
    pub files: Vec<(String, String)>,
}

impl Default for TestRepo {
    fn default() -> Self {
        Self::new()
    }
}

impl TestRepo {
    /// `git init` with the branch named `main`.
    pub fn new() -> TestRepo {
        let repo = TestRepo {
            dir: tempfile::tempdir().expect("create temp dir"),
            commits: Cell::new(0),
        };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        repo
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Writes a file, creating parent directories.
    pub fn write(&self, rel: &str, contents: impl AsRef<[u8]>) -> &Self {
        let full = self.path().join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("create parent directories");
        }
        std::fs::write(full, contents).expect("write file");
        self
    }

    pub fn remove(&self, rel: &str) -> &Self {
        std::fs::remove_file(self.path().join(rel)).expect("remove file");
        self
    }

    /// `git add -A` then commit; returns the full commit id. Dates start at
    /// 2026-01-01T00:00:00Z and advance one hour per commit.
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.commit_index(message)
    }

    /// Commits the index as it stands, without `git add`: entries made with
    /// `git update-index --cacheinfo` that have no file in the working tree (a
    /// submodule, a symlink, a path the filesystem refuses) are kept. Returns the full
    /// commit id; dates as for [`TestRepo::commit`].
    pub fn commit_index(&self, message: &str) -> String {
        let date = self.next_date();
        let out = self
            .command(&["commit", "--quiet", "--allow-empty", "-m", message])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("run git commit");
        assert!(
            out.status.success(),
            "git commit failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        self.git(&["rev-parse", "HEAD"])
    }

    /// `git mv`, creating the destination's directories first.
    pub fn mv(&self, from: &str, to: &str) -> &Self {
        if let Some(parent) = self.path().join(to).parent() {
            std::fs::create_dir_all(parent).expect("create parent directories");
        }
        self.git(&["mv", from, to]);
        self
    }

    /// Creates a branch at HEAD and switches to it.
    pub fn branch(&self, name: &str) -> &Self {
        self.git(&["switch", "--quiet", "--create", name]);
        self
    }

    /// Switches to an existing branch.
    pub fn switch(&self, name: &str) -> &Self {
        self.git(&["switch", "--quiet", name]);
        self
    }

    /// Switches to a new orphan branch with an empty index and no files, for histories
    /// that share no commit with the rest. The next commit is a root commit.
    pub fn orphan(&self, name: &str) -> &Self {
        self.git(&["switch", "--quiet", "--orphan", name]);
        self.git(&["rm", "-rf", "--quiet", "--ignore-unmatch", "."]);
        self
    }

    /// Merges `other` into the current branch with `--no-ff`, so a merge commit always
    /// exists; returns its full id. A conflict is a panic here: use
    /// [`TestRepo::merge_resolved`] to write the resolution.
    pub fn merge(&self, other: &str, message: &str) -> String {
        self.merge_resolved(&[other], message, |r| {
            let unmerged = r.git(&["diff", "--name-only", "--diff-filter=U"]);
            assert!(unmerged.is_empty(), "merge conflicts in: {unmerged}");
        })
    }

    /// Starts a `--no-ff` merge of `others` without committing (a conflict is
    /// tolerated), calls `resolve` so the caller can write the final contents of any
    /// files, stages everything and commits. Two or more `others` make an octopus
    /// merge. Dates and identity are fixed as for [`TestRepo::commit`]; returns the
    /// merge commit's full id.
    pub fn merge_resolved(
        &self,
        others: &[&str],
        message: &str,
        resolve: impl FnOnce(&TestRepo),
    ) -> String {
        self.merge_with(&[], others, message, resolve)
    }

    /// As [`TestRepo::merge`], for a branch that shares no commit with the current one
    /// (`--allow-unrelated-histories`).
    pub fn merge_unrelated(&self, other: &str, message: &str) -> String {
        self.merge_with(&["--allow-unrelated-histories"], &[other], message, |r| {
            let unmerged = r.git(&["diff", "--name-only", "--diff-filter=U"]);
            assert!(unmerged.is_empty(), "merge conflicts in: {unmerged}");
        })
    }

    /// [`TestRepo::merge_resolved`] with extra flags for `git merge`.
    fn merge_with(
        &self,
        flags: &[&str],
        others: &[&str],
        message: &str,
        resolve: impl FnOnce(&TestRepo),
    ) -> String {
        let date = self.next_date();
        let mut args = vec!["merge", "--no-ff", "--no-commit", "--quiet"];
        args.extend_from_slice(flags);
        args.extend_from_slice(others);
        let out = self
            .command(&args)
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("run git merge");
        // Exit status 1 is a conflict, which the caller resolves.
        assert!(
            out.status.success() || out.status.code() == Some(1),
            "git merge failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        // A mistyped branch also exits 1, and a branch already merged exits 0 with
        // nothing to do: either way no merge started, and committing would make an
        // ordinary commit that a test would take for a merge.
        assert!(
            self.try_git(&[
                "rev-parse".as_ref(),
                "-q".as_ref(),
                "--verify".as_ref(),
                "MERGE_HEAD".as_ref()
            ])
            .is_ok(),
            "no merge in progress after merging {others:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        resolve(self);
        self.git(&["add", "-A"]);
        let out = self
            .command(&["commit", "--quiet", "--allow-empty", "-m", message])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("run git commit");
        assert!(
            out.status.success(),
            "git commit failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let id = self.git(&["rev-parse", "HEAD"]);
        let parents = self.git(&["rev-list", "--parents", "-n1", &id]);
        assert_eq!(
            parents.split(' ').count(),
            1 + 1 + others.len(),
            "the merge commit should have {} parents: {parents}",
            1 + others.len()
        );
        id
    }

    /// Writes a whole history in one `git fast-import` run, which is far faster than a
    /// commit at a time: each commit has exactly the given tree and parents, so a merge
    /// is whatever resolution the caller chose. Returns the full commit ids, index for
    /// index.
    ///
    /// Commit `n` is dated 2026-01-01T00:00:00Z plus `n` hours whatever the repository
    /// already holds, so the ids depend on the history alone. No branch is checked out
    /// and the working tree is left alone; the branch `imported` is the last commit.
    /// Paths must be plain (no newline, no leading double quote).
    pub fn import(&self, commits: &[Snapshot]) -> Vec<String> {
        self.import_all(&[commits]).remove(0)
    }

    /// [`TestRepo::import`] for several histories in one run: each has the ids it would
    /// have alone, and its parents are positions within it.
    pub fn import_all(&self, histories: &[&[Snapshot]]) -> Vec<Vec<String>> {
        const BRANCH: &str = "refs/heads/imported";
        let mut stream: Vec<u8> = Vec::new();
        // A commit's mark is its position over all the histories, from 1.
        let mut firsts = Vec::with_capacity(histories.len());
        let mut mark = 0;
        for commits in histories {
            let first = mark + 1;
            firsts.push(first);
            for (n, c) in commits.iter().enumerate() {
                mark += 1;
                let who = format!(
                    "Test <test@example.invalid> {} +0000",
                    START + n as u64 * 3600
                );
                let message = format!("c{n}");
                if c.parents.is_empty() {
                    // Without this the commit would follow the branch's last one.
                    writeln!(stream, "reset {BRANCH}").unwrap();
                }
                writeln!(stream, "commit {BRANCH}").unwrap();
                writeln!(stream, "mark :{mark}").unwrap();
                writeln!(stream, "author {who}").unwrap();
                writeln!(stream, "committer {who}").unwrap();
                writeln!(stream, "data {}\n{message}", message.len()).unwrap();
                for (k, p) in c.parents.iter().enumerate() {
                    assert!(*p < n, "commit {n} names parent {p}, which is not earlier");
                    let word = if k == 0 { "from" } else { "merge" };
                    writeln!(stream, "{word} :{}", first + p).unwrap();
                }
                writeln!(stream, "deleteall").unwrap();
                for (path, contents) in &c.files {
                    assert!(
                        !path.contains('\n') && !path.starts_with('"'),
                        "path {path:?} needs quoting"
                    );
                    writeln!(stream, "M 100644 inline {path}").unwrap();
                    writeln!(stream, "data {}", contents.len()).unwrap();
                    stream.extend_from_slice(contents.as_bytes());
                    stream.push(b'\n');
                }
                stream.push(b'\n');
            }
        }
        let marks = self.path().join(".git").join("import-marks");
        // `--force`: a second import moves the branch to an unrelated commit.
        let mut child = self
            .command(&["fast-import", "--quiet", "--force"])
            .arg(format!("--export-marks={}", marks.display()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run git fast-import");
        // With `--quiet` git prints nothing while it reads, so no pipe fills up.
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(&stream)
            .expect("write the fast-import stream");
        let out = child.wait_with_output().expect("wait for git fast-import");
        assert!(
            out.status.success(),
            "git fast-import failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut by_mark = vec![String::new(); mark];
        for line in std::fs::read_to_string(&marks)
            .expect("read the marks file")
            .lines()
        {
            let (m, id) = line.split_once(' ').expect("a mark and an id");
            let m: usize = m[1..].parse().expect("a numbered mark");
            by_mark[m - 1] = id.to_string();
        }
        assert!(
            by_mark.iter().all(|id| !id.is_empty()),
            "a commit has no mark"
        );
        histories
            .iter()
            .zip(firsts)
            .map(|(commits, first)| by_mark[first - 1..first - 1 + commits.len()].to_vec())
            .collect()
    }

    /// The next fixed date: 2026-01-01T00:00:00Z, then one hour later each time.
    fn next_date(&self) -> String {
        let n = self.commits.get();
        self.commits.set(n + 1);
        // Raw epoch seconds (2026-01-01T00:00:00Z plus n hours), so long histories
        // never produce an invalid calendar date.
        format!("@{} +0000", START + u64::from(n) * 3600)
    }

    /// Runs git in the repository and returns trimmed stdout; panics on failure.
    pub fn git(&self, args: &[&str]) -> String {
        let out = self.command(args).output().expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Runs git with arguments that need not be UTF-8; trimmed stdout, or the error
    /// text when git fails, so that a test can skip what this git or filesystem refuses.
    pub fn try_git(&self, args: &[&std::ffi::OsStr]) -> Result<String, String> {
        let out = self.command(&[]).args(args).output().expect("run git");
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new("git");
        cmd.current_dir(self.path());
        for var in [
            "GIT_DIR",
            "GIT_INDEX_FILE",
            "GIT_WORK_TREE",
            "GIT_OBJECT_DIRECTORY",
            "GIT_AUTHOR_DATE",
            "GIT_COMMITTER_DATE",
        ] {
            cmd.env_remove(var);
        }
        cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .args([
                "-c",
                "core.symlinks=true",
                "-c",
                "protocol.file.allow=always",
            ])
            .args(args);
        cmd
    }
}

/// Writes an executable script that stands in for an indexer and returns its path. Asked
/// for its version (any argument is `--version`) it prints `fake 1.0`. Run in a tree,
/// it appends a line to `DIR/runs.log` and copies `DIR/<key>.scip` to the path after
/// `--output`, where `<key>` is the first line of the tree's file `.fake-index.pyi`,
/// trimmed; but when the tree's file `.fake-index-when.pyi` has a line `PATH KEY` and the
/// tree holds the file `PATH`, `<key>` is the `KEY` of the first such line, so that what
/// the index says can depend on whether a file was exported. Run in an edited tree (one
/// the engine exports into a directory whose name has `export-edited-` in it, the tree
/// of a commit with edits laid over it) it gives instead the index named by the first
/// line of the tree's file `.fake-index-edited.pyi`, when the tree has that file
/// ([`EDITED_INDEX_FILE`]); a commit's own run, in a directory named `export-<tree>`,
/// never reads it, and nothing is added to the tree for the real indexer to see.
/// `indexes` are written as those `<key>.scip` files. The script runs only programs by absolute path: the child's
/// `PATH` holds only the indexer's helpers.
#[cfg(unix)]
pub fn fake_indexer(dir: &Path, indexes: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    stand_in(dir, "fake-indexer", indexes, "copy_index \"$@\"")
}

/// Writes, beside [`fake_indexer`], a stand-in at `DIR/waiting-indexer` that behaves as
/// the fake indexer, except that, run in a tree, it first writes its process id to
/// `DIR/pid` and waits, asking every 50 milliseconds, until `DIR/go` exists: a run that
/// lasts until the test lets it end. So that a test that fails leaves nothing running,
/// it gives up and fails instead when `DIR` is gone, when the process that started it
/// is gone, or after 600 asks (30 seconds).
#[cfg(unix)]
pub fn waiting_indexer(dir: &Path, indexes: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    let shown = dir.to_str().expect("a UTF-8 directory");
    stand_in(
        dir,
        "waiting-indexer",
        indexes,
        &format!(
            "echo $$ > '{shown}/pid.part'\n\
             /bin/mv '{shown}/pid.part' '{shown}/pid'\n\
             asks=0\n\
             while [ ! -e '{shown}/go' ]; do\n\
             \x20 if [ ! -d '{shown}' ] || ! kill -0 \"$PPID\" 2>/dev/null || [ \"$asks\" -ge 600 ]; then exit 1; fi\n\
             \x20 /bin/sleep 0.05\n\
             \x20 asks=$((asks + 1))\n\
             done\n\
             copy_index \"$@\""
        ),
    )
}

/// The file of a tree that names the index the stand-ins give when run on an edited tree.
pub const EDITED_INDEX_FILE: &str = ".fake-index-edited.pyi";

/// The line of why with which [`picky_indexer`] names a file it could not analyse.
pub const PICKY_WHY: &str = "Error: Debug Failure. False expression.";

/// Writes, beside [`fake_indexer`], a stand-in at `DIR/picky-indexer` that behaves as
/// the fake indexer, except that, run in a tree whose file `.fake-fails.pyi` lists a
/// path (one a line) that the tree still holds, it fails naming the first such path, as
/// the indexer names a file it could not analyse: `currentFilepath: '<its absolute
/// path>',`, then `  error: ` and [`PICKY_WHY`], on its error output. Taking each file
/// it names out of the tree, the engine is named each listed file in turn, in order.
#[cfg(unix)]
pub fn picky_indexer(dir: &Path, indexes: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
    stand_in(
        dir,
        "picky-indexer",
        indexes,
        &format!(
            "if [ -f .fake-fails.pyi ]; then\n\
             \x20 while read -r f; do\n\
             \x20   if [ -n \"$f\" ] && [ -e \"$f\" ]; then\n\
             \x20     echo \"  currentFilepath: '$PWD/$f',\" >&2\n\
             \x20     echo '  error: {PICKY_WHY}' >&2\n\
             \x20     exit 1\n\
             \x20   fi\n\
             \x20 done < .fake-fails.pyi\n\
             fi\n\
             copy_index \"$@\""
        ),
    )
}

/// Writes, beside [`fake_indexer`], a stand-in at `DIR/failing-indexer` that answers its
/// version as the fake does and, run in a tree, appends a line to `DIR/runs.log`, writes
/// `last_line` as the last line of its error output and fails.
#[cfg(unix)]
pub fn failing_indexer(dir: &Path, last_line: &str) -> std::path::PathBuf {
    assert!(!last_line.contains('\''), "{last_line} holds a quote");
    stand_in(
        dir,
        "failing-indexer",
        &[],
        &format!("echo 'starting' >&2\necho '{last_line}' >&2\nexit 1"),
    )
}

/// Writes the stand-in `DIR/name` and returns its path: it says `fake 1.0` when asked
/// its version; run in a tree, it appends a line to `DIR/runs.log`, then runs `body`, in
/// which `copy_index "$@"` copies the index the tree's `.fake-index.pyi` (or
/// `.fake-index-when.pyi`) names, as [`fake_indexer`] says. `indexes` are written as the
/// `<key>.scip` files.
#[cfg(unix)]
fn stand_in(dir: &Path, name: &str, indexes: &[(&str, Vec<u8>)], body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let shown = dir.to_str().expect("a UTF-8 directory");
    assert!(!shown.contains('\''), "{shown} holds a quote");
    for (key, bytes) in indexes {
        std::fs::write(dir.join(format!("{key}.scip")), bytes).expect("write an index");
    }
    let script = format!(
        "#!/bin/sh\n\
         for a in \"$@\"; do\n\
         \x20 if [ \"$a\" = --version ]; then echo 'fake 1.0'; exit 0; fi\n\
         done\n\
         echo run >> '{shown}/runs.log'\n\
         copy_index() {{\n\
         \x20 out=\n\
         \x20 prev=\n\
         \x20 for a in \"$@\"; do\n\
         \x20   if [ \"$prev\" = --output ]; then out=$a; fi\n\
         \x20   prev=$a\n\
         \x20 done\n\
         \x20 read -r key < .fake-index.pyi\n\
         \x20 if [ -f .fake-index-when.pyi ]; then\n\
         \x20   while read -r path other; do\n\
         \x20     if [ -n \"$other\" ] && [ -e \"$path\" ]; then key=$other; break; fi\n\
         \x20   done < .fake-index-when.pyi\n\
         \x20 fi\n\
         \x20 case \"$PWD\" in\n\
         \x20   */export-edited-*)\n\
         \x20     if [ -f {EDITED_INDEX_FILE} ]; then read -r key < {EDITED_INDEX_FILE}; fi;;\n\
         \x20 esac\n\
         \x20 exec /bin/cp \"{shown}/$key.scip\" \"$out\"\n\
         }}\n\
         {body}\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, script).expect("write a stand-in indexer");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("make a stand-in indexer executable");
    path
}
