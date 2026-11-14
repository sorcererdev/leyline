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
        let n = self.commits.get();
        self.commits.set(n + 1);
        let date = format!("2026-01-{:02}T{:02}:00:00Z", 1 + n / 24, n % 24);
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
