//! Builds small git repositories for tests, isolated from the machine's git configuration.

use std::cell::Cell;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// A throwaway git repository with reproducible commit ids.
pub struct TestRepo {
    dir: TempDir,
    commits: Cell<u32>,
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

    /// The next fixed date: 2026-01-01T00:00:00Z, then one hour later each time.
    fn next_date(&self) -> String {
        let n = self.commits.get();
        self.commits.set(n + 1);
        // Raw epoch seconds (2026-01-01T00:00:00Z plus n hours), so long histories
        // never produce an invalid calendar date.
        format!("@{} +0000", 1_767_225_600u64 + u64::from(n) * 3600)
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
