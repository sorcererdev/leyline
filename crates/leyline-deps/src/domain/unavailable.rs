//! Why there is no dependency half, and the plain data around a run of the indexer.

use std::path::{Path, PathBuf, is_separator};

use super::tree::MAX_NOT_COVERED;

/// Why there is no dependency half for a commit.
#[derive(Debug, Clone, PartialEq)]
pub enum Unavailable {
    /// The language has no `deps.toml`.
    NoIndexer,
    /// `--no-deps` was given.
    Skipped,
    /// Asked not to run the indexer, and nothing is cached.
    NotStored,
    /// The variable of the program or of a helper is set, and what it names cannot be
    /// run. Nothing else is tried: an explicit override never falls through.
    Unusable {
        program: String,
        program_env: String,
    },
    /// The program or a helper was not found: not by its variable (unset), not installed
    /// by `setup`, not on `PATH`. `helper`: it is a helper, not the indexer. `recipe`:
    /// `setup` could install it.
    NotFound {
        program: String,
        program_env: String,
        helper: bool,
        recipe: bool,
    },
    /// The indexer ran and failed; `reason` is one line.
    Failed { indexer: String, reason: String },
    /// The indexer ran longer than its budget and was killed.
    OverBudget { indexer: String, seconds: u64 },
    /// The indexer named a file it could not analyse, and that file could not be left
    /// out (indexer-failures design, 6.1). `outside` false: it named a sixth file, and
    /// `files` are all six in the order named. `outside` true: what it named is not a
    /// file of the export, and `files` is that one name, from the export's root when it
    /// was under it, without control characters.
    CannotAnalyse {
        indexer: String,
        files: Vec<String>,
        outside: bool,
    },
    /// The indexer failed when it last ran on this tree, and was not run again (design
    /// 6.6). `detail` is what that failure said after the indexer's name; `over_budget`,
    /// the budget in seconds of a run that took longer; `files`, those of a run that named
    /// files it could not analyse which could not be left out
    /// ([`Unavailable::CannotAnalyse`]), else empty.
    Remembered {
        indexer: String,
        detail: String,
        over_budget: Option<u64>,
        files: Vec<String>,
    },
    /// Analysing a file of the tree took longer than the file budget: the file, when it
    /// is known which one.
    OverFileBudget { path: Option<String>, seconds: f64 },
    /// The dependency file could not be opened, read or written; `reason` is the
    /// store's error, which names the file without its directory.
    Store { reason: String },
    /// Something the engine itself does around the indexer failed: the tree could not
    /// be exported, or the dependency directory could not be used (its lock, removing
    /// what a run leaves). `reason` is the whole sentence, and names a file by its name
    /// in the dependency directory, never by an absolute path.
    Local { reason: String },
}

impl Unavailable {
    /// `none` when the language has no indexer, `skipped` when asked not to run one,
    /// else `unavailable`.
    pub fn status(&self) -> &'static str {
        match self {
            Unavailable::NoIndexer => "none",
            Unavailable::Skipped => "skipped",
            _ => "unavailable",
        }
    }

    /// One line saying why.
    pub fn reason(&self) -> String {
        match self {
            Unavailable::NoIndexer => "no indexer for this language".to_string(),
            Unavailable::Skipped => "--no-deps was given".to_string(),
            Unavailable::NotStored => "not stored for this commit".to_string(),
            Unavailable::Unusable { program_env, .. } => {
                format!("{program_env} names a file that cannot be run")
            }
            Unavailable::NotFound {
                program,
                recipe: true,
                ..
            } => format!("{program} is not installed"),
            Unavailable::NotFound { program, .. } => format!("{program} was not found"),
            Unavailable::Failed { indexer, reason } => format!("{indexer} failed: {reason}"),
            Unavailable::OverBudget { indexer, seconds } => {
                format!("{indexer} took longer than {seconds} s (--indexer-budget)")
            }
            Unavailable::CannotAnalyse {
                indexer,
                files,
                outside: false,
            } => format!(
                "{indexer} could not analyse more than {MAX_NOT_COVERED} files ({})",
                files.join(", ")
            ),
            Unavailable::CannotAnalyse { indexer, files, .. } => format!(
                "{indexer} could not analyse {}, which is not a file of the export",
                files.join(", ")
            ),
            Unavailable::Remembered {
                indexer,
                over_budget: Some(seconds),
                ..
            } => format!(
                "{indexer} took longer than {seconds} s when it last ran on this tree \
                 (--indexer-budget)"
            ),
            Unavailable::Remembered {
                indexer, detail, ..
            } => format!("{indexer} failed when it last ran on this tree: {detail}"),
            Unavailable::OverFileBudget {
                path: Some(path),
                seconds,
            } => format!(
                "{path} took longer than {seconds} s to analyse; add it to .leyline/ignore, \
                 or raise --file-budget"
            ),
            Unavailable::OverFileBudget {
                path: None,
                seconds,
            } => format!(
                "the definitions took longer than {seconds} s to analyse; raise --file-budget"
            ),
            Unavailable::Store { reason } => {
                format!("the dependency file cannot be used: {reason}")
            }
            Unavailable::Local { reason } => reason.clone(),
        }
    }
}

/// A file the indexer's error output named as one it could not analyse, by the
/// language's [`FailurePattern`](crate::FailurePattern): its path as the output gives
/// it, and one line of why, which may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub path: String,
    pub why: String,
}

/// A run of the indexer that gave no index.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFailure {
    /// Why there is no index.
    pub why: Unavailable,
    /// The file the error output named, for a run that ended with a failure status and
    /// a language that gives a pattern.
    pub named: Option<Named>,
    /// The last `ERROR_TAIL` bytes of the program's error output; empty when there was
    /// none.
    pub tail: Vec<u8>,
    /// Whether the program was ended by a signal, other than the runner's own kill when
    /// the budget has passed: the runner's kill after [`stop_runs`](crate::stop_runs) counts.
    pub signalled: bool,
    /// Whether the failure is the engine's own around the run: the program could not be
    /// started or waited on, or the runner could not make what the run needs. Such a
    /// failure says nothing about the tree.
    pub engine: bool,
}

impl RunFailure {
    /// `why`, the engine's own failure.
    pub(crate) fn engine(why: Unavailable) -> RunFailure {
        RunFailure {
            engine: true,
            ..RunFailure::from(why)
        }
    }
}

impl From<Unavailable> for RunFailure {
    fn from(why: Unavailable) -> RunFailure {
        RunFailure {
            why,
            named: None,
            tail: Vec::new(),
            signalled: false,
            engine: false,
        }
    }
}

/// The indexer as found: its path, the version it gives, each helper's name and
/// absolute path, and which way the program was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub program: PathBuf,
    pub version: String,
    pub helpers: Vec<(String, PathBuf)>,
    pub by: FoundBy,
}

/// Which way the indexer was found (design 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundBy {
    /// The path its variable gives.
    Variable,
    /// The copy `leyline setup` installed in the user's folder.
    Setup,
    /// The first of its name on `PATH`.
    Path,
}

/// The longest reason taken from a program's error output, in characters.
pub(crate) const MAX_REASON: usize = 200;

/// `text` without its control characters.
pub(crate) fn without_control(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// `text` on one line.
pub(crate) fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A line of a program's output as a reason gives it: without its control characters,
/// each path that starts at the root given by its last part ([`without_root_paths`]),
/// trimmed and cut to [`MAX_REASON`] characters.
pub(crate) fn reason_line(line: &str) -> String {
    without_root_paths(&without_control(line))
        .trim()
        .chars()
        .take(MAX_REASON)
        .collect()
}

/// `text` with each path that starts at the root replaced by its last part, so that no
/// reason holds a path of the machine (indexer-failures design, 6.8). Such a path is a run
/// of characters other than white space that starts at the root ([`after_root`]), possibly
/// after one opening quote or bracket, and holds a separator after its root: all up to its
/// last separator is taken out, so `(/opt/x/a.ts:1:2)` gives `(a.ts:1:2)` and
/// `'/a/b/x.py'` gives `'x.py'` (and on Windows `'C:\a\x.py'` gives `'x.py'`).
fn without_root_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let word = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..word]);
        rest = &rest[word..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        rest = after;
        let open = word
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '`' | '(' | '[' | '{' | '<'))
            .map_or(0, char::len_utf8);
        let (opening, path) = word.split_at(open);
        match after_root(path).and_then(|rest| Some(&rest[rest.rfind(is_separator)? + 1..])) {
            Some(last_part) => {
                out.push_str(opening);
                out.push_str(last_part);
            }
            None => out.push_str(word),
        }
    }
    out
}

/// What follows the root of `path` when it starts at the root, read as a path of the
/// system the engine runs on: after its first character when that is a separator
/// ([`is_separator`]: `/` alone on Unix, `/` and `\` on Windows); after its first separator
/// when the system takes it for absolute otherwise (on Windows, a drive's `C:\`); else
/// none. On Unix only the first case can hold.
fn after_root(path: &str) -> Option<&str> {
    if let Some(rest) = path.strip_prefix(is_separator) {
        return Some(rest);
    }
    if Path::new(path).is_absolute() {
        return path.find(is_separator).map(|at| &path[at + 1..]);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path of this system that starts at the root, spelled with its own separator, is
    /// given by its last part; a relative one, or one with no part after its root, is
    /// left.
    #[test]
    fn a_path_from_the_root_spelled_with_the_systems_separator_is_given_by_its_last_part() {
        let root = std::env::temp_dir().join("opt").join("x");
        let path = root.join("a.ts").display().to_string();
        assert_eq!(
            without_root_paths(&format!("at ({path}:1:2)")),
            "at (a.ts:1:2)"
        );
        assert_eq!(without_root_paths(&format!("'{path}' gone")), "'a.ts' gone");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            without_root_paths(&format!("see {sep}usr{sep}lib{sep}y.so now")),
            "see y.so now"
        );
        assert_eq!(
            without_root_paths(&format!("one {sep}root")),
            format!("one {sep}root")
        );
        let relative = format!("a{sep}b{sep}c is relative");
        assert_eq!(without_root_paths(&relative), relative);
    }
}
