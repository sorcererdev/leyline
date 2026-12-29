//! The lines `setup` writes as it goes, each out before the step it describes.

use crate::ports::installer::Installed;

/// Where `setup`'s lines go. A line that cannot be written is not retried, and nothing
/// after it is written: the first failure is kept, for [`Said::ended`] to tell.
pub(crate) trait Said {
    /// Writes `line`, a line the installer gives before the step it describes, and makes
    /// sure it is out before this returns.
    fn say(&self, line: &str);

    /// Writes what was done of the indexer `indexer` at `version`, and where: the line
    /// after each language, such as `idx 1.2: installed in /home/u/.cache/leyline/…`.
    fn installed(&self, indexer: &str, version: &str, installed: &Installed);

    /// None while every line was written; once one could not be, how the writing ended.
    fn ended(&self) -> Option<Ended>;
}

/// How the writing of the lines ended.
#[derive(Debug)]
pub(crate) enum Ended {
    /// The reader went away (`| head -1`): no failure, for any command.
    ReaderGone,
    /// A line could not be written, for this reason.
    NotWritten(std::io::Error),
}
