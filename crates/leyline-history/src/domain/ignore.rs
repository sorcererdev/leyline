//! Paths to leave out of indexing, in gitignore syntax.

use ::ignore::Match;
use ::ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::error::Error;

/// Compiled ignore patterns and their fingerprint. Built from text only: it never
/// reads the file system.
pub struct IgnoreSet {
    matcher: Gitignore,
    fingerprint: [u8; 32],
}

impl IgnoreSet {
    /// No patterns: nothing is ignored.
    pub fn empty() -> IgnoreSet {
        IgnoreSet::parse("").expect("no patterns cannot be invalid")
    }

    /// Patterns in gitignore syntax, one per line. Each line is trimmed of surrounding
    /// whitespace first; blank lines and lines starting with `#` are comments. A
    /// pattern that is not a valid glob is `Error::IgnoreFile` with an empty path,
    /// which a caller that read the text from a file fills in.
    pub fn parse(text: &str) -> Result<IgnoreSet, Error> {
        let mut builder = GitignoreBuilder::new(".");
        let mut hasher = blake3::Hasher::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            builder
                .add_line(None, line)
                .map_err(|e| Error::IgnoreFile(String::new(), format!("line {}: {e}", n + 1)))?;
            hasher.update(line.as_bytes());
            hasher.update(b"\n");
        }
        let matcher = builder
            .build()
            .map_err(|e| Error::IgnoreFile(String::new(), e.to_string()))?;
        Ok(IgnoreSet {
            matcher,
            fingerprint: hasher.finalize().into(),
        })
    }

    /// Whether `path`, a file's path from the root of the repository with `/`
    /// separators, or a directory above it, matches the patterns.
    pub fn is_ignored(&self, path: &str) -> bool {
        // The matcher requires a relative path; a tree never holds another.
        if path.starts_with('/') {
            return false;
        }
        matches!(
            self.matcher.matched_path_or_any_parents(path, false),
            Match::Ignore(_)
        )
    }

    /// BLAKE3 of the pattern lines after trimming, with blank lines and comments
    /// removed, each followed by a newline.
    pub fn fingerprint(&self) -> [u8; 32] {
        self.fingerprint
    }
}
