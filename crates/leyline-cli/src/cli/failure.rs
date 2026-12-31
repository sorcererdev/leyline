//! What a command reports besides its output: the words and exit code of a failure.

use std::ops::Range;
use std::path::Path;

use sorcerer_leyline_deps::{Unavailable, without_ordinals};
use sorcerer_leyline_dupes::error::GatherError;
use sorcerer_leyline_history::domain::options::MAX_FILE_BYTES;
use sorcerer_leyline_history::error::Error as HistoryError;

use crate::adapters::half_words::cannot_be_had_words;
use crate::domain::clean::clean;
use crate::domain::rename::check::{Check, CheckFailure, Piece, Spot};
use crate::domain::rename::edits::Refusal;
use crate::error::{Error, Unfollowed, Unwritten};
use crate::ports::installer::InstallFailure;
use crate::ports::working_folder::WriteFailure;

/// What a command reports besides its output.
pub(crate) struct Failure {
    pub(crate) code: u8,
    pub(crate) message: String,
}

impl Failure {
    /// Exit code 1 with `leyline: ` and the error's text, made safe by [`clean`].
    fn error(e: impl std::fmt::Display) -> Failure {
        Failure {
            code: 1,
            message: format!("leyline: {}", clean(&e.to_string())),
        }
    }
}

/// Each failure in the words and with the exit code the command line gives it.
impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        Failure::of(&e)
    }
}

/// The words of a failure, as the command line says it: what the live city puts on its
/// page and on stderr when an answer cannot be made.
pub(crate) fn words(e: &Error) -> String {
    Failure::of(e).message
}

impl Failure {
    /// Each failure in the words and with the exit code the command line gives it.
    fn of(e: &Error) -> Failure {
        match e {
            Error::History(e) => Failure::error(e),
            Error::Store(e) => Failure::error(e),
            Error::NoGrammar(e) => Failure::error(e),
            Error::NotOne { target, found } => not_one(target, found),
            Error::PathOutside { path } => Failure::error(path_outside(path)),
            Error::WorktreeRefused => Failure::error(WORKTREE_REFUSED),
            Error::DepsAtWorktree => Failure::error(DEPS_AT_WORKTREE),
            Error::UnknownLanguage => Failure::error(UNKNOWN_LANGUAGE),
            Error::DefinitionOutOfRange => Failure::error(DEFINITION_OUT_OF_RANGE),
            Error::NoEventRecorded { address } => Failure::error(no_event_recorded(address)),
            Error::Gather {
                failed,
                budget_seconds,
            } => not_gathered(failed, *budget_seconds),
            Error::NoIndexer { address } => no_indexer(address),
            Error::IsAModule { target } => is_a_module(target),
            Error::NoFileRead { at, path } => no_file_read(at, path),
            Error::NoFileReadAtEither { from, to, path } => no_file_read_at_either(from, to, path),
            Error::NoDefinitionOfEither { address } => {
                Failure::error(no_definition_of_either(address))
            }
            Error::FolderNotRead => Failure::error(FOLDER_NOT_READ),
            Error::FileNotRead { path } => Failure::error(file_not_read(path)),
            Error::NeverEven {
                language,
                revisions,
                not_covered,
                why,
            } => never_even(language, revisions, not_covered, why.as_deref()),
            Error::FolderNotOn => Failure::error(FOLDER_NOT_ON),
            Error::CodeOverLimit { size, limit } => Failure::error(code_over_limit(*size, *limit)),
            Error::PageNotWritten { what, path, why } => {
                Failure::error(page_not_written(*what, path, why))
            }
            Error::NotInTheTable { address } => Failure::error(not_in_the_table(address)),
            Error::RenameRefused { refusal } => rename_refused(refusal),
            Error::RenameChecksFailed { failures, lines } => {
                checks_failed(failures, &|path, byte| lines[&(path.to_string(), byte)])
            }
            Error::EditedTreeNotIndexed { why } => edited_tree_not_indexed(why),
            Error::BrokenFileNotRead { path, why } => Failure {
                code: 1,
                message: format!("leyline: cannot read {}: {why}", clean(path)),
            },
            Error::RenameNotWritten { failure } => Failure {
                code: 1,
                message: rename_not_written(failure),
            },
            Error::HalfCannotBeHad {
                language,
                revision,
                why,
                without,
            } => Failure {
                code: 1,
                message: cannot_be_had_words(language, revision, why, *without),
            },
            Error::CannotListen { port, why } => Failure::error(cannot_listen(*port, why.as_ref())),
            Error::OutputNotWritten { why } => Failure::error(output_not_written(why)),
            Error::NoToken { why } => Failure::error(format!("cannot make a token: {why}")),
            Error::InterruptNotCaught { why } => {
                Failure::error(format!("cannot catch the interrupt: {why}"))
            }
            Error::FolderNotWatched { why } => {
                Failure::error(format!("cannot watch the working folder: {why}"))
            }
            Error::StoppedAccepting { why } => {
                Failure::error(format!("stopped accepting connections: {why}"))
            }
            Error::NoLongerFollowing { why } => Failure::error(no_longer_following(why)),
            Error::AnswerPanicked { text } => answer_panicked(text),
            Error::AnswerNotSerialised { why } => Failure::error(why),
            Error::DescriptionNotSerialised { why } => Failure::error(why),
            Error::CannotInstall { indexer, why } => cannot_install(indexer, why),
            Error::NoHome => Failure {
                code: 1,
                message: NO_HOME.to_string(),
            },
        }
    }
}

/// Where `WORKTREE` may be given, to a command that does not read the folder.
const WORKTREE_REFUSED: &str =
    "WORKTREE can be read with --at, or as the second revision of changed and diff";

/// The dependency half asked of the folder.
const DEPS_AT_WORKTREE: &str = "--deps cannot be asked of WORKTREE";

/// A definition of a language that is not registered.
const UNKNOWN_LANGUAGE: &str = "unknown language";

/// A definition past the last one its file holds.
const DEFINITION_OUT_OF_RANGE: &str = "definition is out of range";

/// The working folder not held where a question asked of it needs it.
const FOLDER_NOT_READ: &str = "the working folder was not read";

/// Exit code 2 with the candidates, without `leyline: `: `no definition matches x`, or
/// `x matches 2 definitions:` and then each address on a line of its own, indented by
/// two spaces.
fn not_one(target: &str, found: &[String]) -> Failure {
    if found.is_empty() {
        return Failure {
            code: 2,
            message: format!("no definition matches {}", clean(target)),
        };
    }
    let mut message = format!("{} matches {} definitions:", clean(target), found.len());
    for address in found {
        message.push_str("\n  ");
        message.push_str(&clean(address));
    }
    Failure { code: 2, message }
}

/// A path, as typed, that is not inside the working tree.
fn path_outside(path: &str) -> String {
    format!("path is outside the repository: {path}")
}

/// A lineage with no event, by the definition's address.
fn no_event_recorded(address: &str) -> String {
    format!("no event is recorded for {address}")
}

/// Exit code 2: the definition a target names is in a language with no indexer.
fn no_indexer(address: &str) -> Failure {
    Failure {
        code: 2,
        message: format!(
            "leyline: {} is in a language with no indexer; this question needs the \
             dependency half",
            clean(address)
        ),
    }
}

/// Exit code 2: `users` of a module, named without its ordinals.
fn is_a_module(target: &str) -> Failure {
    Failure {
        code: 2,
        message: format!(
            "leyline: {} is a module; users answers for a definition, not for a module",
            clean(&without_ordinals(target))
        ),
    }
}

/// Exit code 2: no file read at the revision is under the path, both as typed.
fn no_file_read(at: &str, path: &str) -> Failure {
    Failure {
        code: 2,
        message: format!(
            "leyline: no file read at {} matches {}",
            clean(at),
            clean(path)
        ),
    }
}

/// Exit code 2: no file read at either revision of `changed` is under the path, the three
/// as typed.
fn no_file_read_at_either(from: &str, to: &str, path: &str) -> Failure {
    Failure {
        code: 2,
        message: format!(
            "leyline: no file read at {} or {} matches {}",
            clean(from),
            clean(to),
            clean(path)
        ),
    }
}

/// An address of the semantic diff that is no definition of either revision.
fn no_definition_of_either(address: &str) -> String {
    format!("the diff names {address}, which is no definition of either revision")
}

/// The two ends of a `diff` that cannot be brought to leave out the same files of
/// `language`: the revisions as written, the files not covered at either, then, when an
/// ask failed, why; and what to do. Each made safe.
fn never_even(
    language: &str,
    [a, b]: &[String; 2],
    not_covered: &[String],
    why: Option<&Unavailable>,
) -> Failure {
    let paths: Vec<String> = not_covered.iter().map(|p| clean(p)).collect();
    let reason = why.map_or(String::new(), |why| format!(": {}", clean(&why.reason())));
    Failure {
        code: 1,
        message: format!(
            "leyline: the dependency half cannot be had for {} at {} and {}: the two \
             revisions cannot be brought to leave out the same files ({}){reason}.\n\
             Add them to .leyline/ignore, or pass --no-deps to compare without it.",
            clean(language),
            clean(a),
            clean(b),
            paths.join(", "),
        ),
    }
}

/// `city --deps` asked of the working folder from another revision than HEAD.
const FOLDER_NOT_ON: &str = "--deps at the working folder is answered only from HEAD";

/// The code of a change over the limit, and the two ways out.
fn code_over_limit(size: u64, limit: u64) -> String {
    format!(
        "the code of this change is {size} bytes, over the limit of {limit}: --code-limit BYTES allows more, --no-code leaves the code out"
    )
}

/// What of a page could not be made, at `path` (made safe), and why.
fn page_not_written(what: Unwritten, path: &Path, why: &std::io::Error) -> String {
    let path = clean(&path.display().to_string());
    match what {
        Unwritten::Folder => format!("cannot create {path}: {why}"),
        Unwritten::File => format!("cannot write {path}: {why}"),
    }
}

/// A definition renamed that the table of names lacks, at its address as the graph has it.
fn not_in_the_table(address: &str) -> String {
    format!("the table of names has no definition {address}, a definition renamed")
}

/// A file of the working folder whose bytes the folder's reading did not keep.
fn file_not_read(path: &str) -> String {
    format!("{path} was not read")
}

/// `city --watch` cannot listen on the loopback address at `port`, for `why`.
fn cannot_listen(port: u16, why: &(dyn std::error::Error + Send + Sync)) -> String {
    format!("cannot listen on 127.0.0.1:{port}: {why}")
}

/// `setup` with no user's folder to install into.
const NO_HOME: &str = "leyline: cannot tell where to install, as HOME is unset or not absolute; \
                       set LEYLINE_HOME to a folder.";

/// `leyline: INDEXER could not be installed: REASON.`, and for a program not found, what
/// to install or set; for a variable that names what cannot be run, to correct or unset
/// it.
fn cannot_install(indexer: &str, why: &InstallFailure) -> Failure {
    let (reason, advice) = match why {
        InstallFailure::Missing {
            program,
            program_env,
        } => (
            format!("{program} was not found"),
            Some(format!("Install {program} or set {program_env}.")),
        ),
        InstallFailure::Unusable { program_env, .. } => (
            format!("{program_env} names a file that cannot be run"),
            Some(format!("Correct or unset {program_env}.")),
        ),
        InstallFailure::Installer { reason }
        | InstallFailure::NotProved { reason }
        | InstallFailure::Local { reason } => (reason.clone(), None),
    };
    let reason = reason.trim_end().trim_end_matches('.');
    let mut message = format!(
        "leyline: {}",
        clean(&format!("{indexer} could not be installed: {reason}."))
    );
    if let Some(advice) = advice {
        message.push('\n');
        message.push_str(&clean(&advice));
    }
    Failure { code: 1, message }
}

/// What a command could not write on stdout, and why.
fn output_not_written(why: &std::io::Error) -> String {
    format!("cannot write output: {why}")
}

/// Why `city --watch` no longer follows the working folder.
fn no_longer_following(why: &Unfollowed) -> String {
    match why {
        Unfollowed::WatchLimit { watching } => format!(
            "cannot watch the working folder: the system's limit on watches was reached \
             with {watching} directories watched"
        ),
        Unfollowed::WatchEnded => {
            "no longer following: the watch of the working folder ended".to_string()
        }
        Unfollowed::AnswersEnded => "no longer following: the answers ended".to_string(),
        Unfollowed::Panicked { text } => {
            format!("no longer following: the engine panicked: {text}")
        }
    }
}

/// Exit code 1: an answer of `city --watch` that panicked, with the panic's text as it
/// was raised, not made safe.
fn answer_panicked(text: &str) -> Failure {
    Failure {
        code: 1,
        message: format!("leyline: the engine panicked: {text}"),
    }
}

/// Why the definitions could not be gathered, after `leyline: `: the history's text, a
/// file over its budget as the index says it (with the budget's seconds), or a parse that
/// does not give what the store has.
fn not_gathered(failed: &GatherError, budget_seconds: f64) -> Failure {
    match failed {
        GatherError::History(e) => Failure::error(e),
        GatherError::OverBudget { path } => Failure::error(HistoryError::OverBudget {
            path: path.clone(),
            seconds: budget_seconds,
        }),
        failed @ (GatherError::Differs { .. } | GatherError::NoGrammar(_)) => {
            Failure::error(failed)
        }
    }
}

/// The words of a rename's write that did not happen, or did not happen whole: one line,
/// `leyline: ` before it, each path and each error of the system made safe.
fn rename_not_written(failure: &WriteFailure) -> String {
    match failure {
        WriteFailure::Changed { path } => format!(
            "leyline: {} changed in the working folder after it was read; nothing written",
            clean(path)
        ),
        WriteFailure::Link { path, link } if path == link => format!(
            "leyline: {} is a symbolic link, and a rename never writes through a link; \
             nothing written",
            clean(path)
        ),
        WriteFailure::Link { path, link } => format!(
            "leyline: {} is reached through {}, a symbolic link, and a rename never \
             writes through a link; nothing written",
            clean(path),
            clean(link)
        ),
        WriteFailure::NotWritten { path, why } => format!(
            "leyline: cannot write {}: {}; nothing written",
            clean(path),
            clean(why)
        ),
        WriteFailure::Moved {
            path,
            why,
            put_back,
            not_put_back,
        } if put_back.is_empty() && not_put_back.is_empty() => format!(
            "leyline: cannot move the new content of {} into place: {}; nothing \
             written",
            clean(path),
            clean(why)
        ),
        WriteFailure::Moved {
            path,
            why,
            not_put_back,
            ..
        } if not_put_back.is_empty() => format!(
            "leyline: cannot move the new content of {} into place: {}; the files \
             already written were put back, and nothing is changed",
            clean(path),
            clean(why)
        ),
        WriteFailure::Moved {
            path,
            why,
            not_put_back,
            ..
        } => format!(
            "leyline: cannot move the new content of {} into place: {}; these files \
             hold the new content and could not be put back: {}",
            clean(path),
            clean(why),
            not_put_back
                .iter()
                .map(|(p, why)| format!("{} ({})", clean(p), clean(why)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Exit code 1: the words of a refused rename, `leyline: ` before each line.
fn rename_refused(refusal: &Refusal) -> Failure {
    let text = match refusal {
        Refusal::Module { address } => format!(
            "{} is a module; rename renames a function, a class, a constant or a method",
            clean(address)
        ),
        Refusal::Kind { address, kind } => format!(
            "{} is a {}; rename renames a function, a class, a constant or a method",
            clean(address),
            clean(kind)
        ),
        Refusal::NotIdentifier { new } => {
            format!("{} is not an identifier", clean(&format!("{new:?}")))
        }
        Refusal::SameName { address, new } => {
            format!("{} is already named {}", clean(address), clean(new))
        }
        Refusal::Called { name, old } => refusal_called(name, *old),
        Refusal::NoBases { address, language } => refusal_no_bases(address, language),
        Refusal::Outside { member, symbol } => format!(
            "{} implements {}, outside the repository: its family is not renamed",
            clean(member),
            clean(symbol)
        ),
        Refusal::Unplaced { member, at } => refusal_unplaced(member, at),
        Refusal::Unsettled {
            class,
            base,
            member,
        } => refusal_unsettled(class, base, member),
        Refusal::NoClass {
            class,
            base,
            on,
            member,
        } => refusal_no_class(class, base, on, member),
        Refusal::Stub { stub, path } => format!(
            "{} is a stub beside {}: the index resolves its names through the stub, \
                 which the engine does not read",
            clean(stub),
            clean(path)
        ),
        Refusal::NotCovered { path, why } => format!(
            "the indexer did not read {}, the target's file ({}): the index says \
                 nothing of it",
            clean(path),
            clean(why)
        ),
        Refusal::Folder {
            differ,
            missing,
            links,
        } => refusal_folder(differ, missing, links),
        Refusal::Taken { new, other, beside } => format!(
            "{} is already the own name of {}, in the container of {}",
            clean(new),
            clean(other),
            clean(beside)
        ),
        Refusal::Bound { new, path } => format!(
            "{} is already bound at the top of {}",
            clean(new),
            clean(path)
        ),
        Refusal::Imported { new, paths } => refusal_imported(new, paths),
        Refusal::Overlap {
            path,
            first,
            second,
        } => refusal_overlap(path, first, second),
        Refusal::PastTheLimit { path, length } => format!(
            "renaming makes {} {length} bytes long, over the size limit of \
             {MAX_FILE_BYTES} bytes on a file the engine reads: a commit of it would not \
             be read",
            clean(path)
        ),
    };
    // A refusal of several lines prefixes each, as every other message does.
    Failure {
        code: 1,
        message: text
            .lines()
            .map(|line| format!("leyline: {line}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The text of a refusal for a name the language itself calls, old or new.
fn refusal_called(name: &str, old: bool) -> String {
    if old {
        format!(
            "{} is a name the language itself calls: a definition of that name is not \
                 renamed",
            clean(name)
        )
    } else {
        format!(
            "{} is a name the language itself calls: no definition is renamed to it",
            clean(name)
        )
    }
}

/// The text of a refusal for a method whose language cannot read a class's bases.
fn refusal_no_bases(address: &str, language: &str) -> String {
    format!(
        "{} is a method, and the {} language data gives no way to read a class's \
             bases: its family cannot be worked out, and no method of the language is \
             renamed",
        clean(address),
        clean(language)
    )
}

/// The lines of a refusal for related symbols where the engine reads no definition.
fn refusal_unplaced(member: &str, at: &[(String, Option<u32>)]) -> String {
    if at.is_empty() {
        return format!(
            "the index relates {} to a symbol where the engine reads no definition: its \
                 family cannot be worked out",
            clean(member)
        );
    }
    let mut lines: Vec<String> = at
        .iter()
        .take(NAMED_PLACES)
        .map(|(path, line)| {
            let place = match line {
                Some(line) => format!("{}:{line}", clean(path)),
                None => clean(path),
            };
            format!(
                "the index relates {} to a symbol at {place}, where the engine \
                     reads no definition: its family cannot be worked out",
                clean(member)
            )
        })
        .collect();
    if at.len() > NAMED_PLACES {
        lines.push(format!("and {} more", at.len() - NAMED_PLACES));
    }
    lines.join("\n")
}

/// The text of a refusal for a base `class` names that is not settled.
fn refusal_unsettled(class: &str, base: &str, member: &str) -> String {
    format!(
        "{} names the base {}, which is not settled: what {} implements cannot be \
             worked out",
        clean(class),
        clean(base),
        clean(member)
    )
}

/// The text of a refusal for a base `class` names that is settled on no class.
fn refusal_no_class(class: &str, base: &str, on: &[String], member: &str) -> String {
    format!(
        "{} names the base {}, which is settled on {}, no class: what {} implements \
             cannot be worked out",
        clean(class),
        clean(base),
        if on.is_empty() {
            "nothing".to_string()
        } else {
            listed(on)
        },
        clean(member)
    )
}

/// The lines of a refusal for files to be edited that differ from HEAD in the folder.
fn refusal_folder(differ: &[String], missing: &[String], links: &[String]) -> String {
    let mut lines = Vec::new();
    if !differ.is_empty() {
        lines.push(format!(
            "these files to be edited differ from HEAD in the working folder: {}",
            listed(differ)
        ));
    }
    if !missing.is_empty() {
        lines.push(format!(
            "these files to be edited are missing from the working folder: {}",
            listed(missing)
        ));
    }
    if !links.is_empty() {
        lines.push(format!(
            "these files to be edited are symbolic links, or are reached \
                 through one, in the working folder: {}",
            listed(links)
        ));
    }
    lines.join("\n")
}

/// The lines of a refusal for files to be edited that import something under `new`.
fn refusal_imported(new: &str, paths: &[String]) -> String {
    paths
        .iter()
        .map(|path| format!("{} imports something under {}", clean(path), clean(new)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of a refusal for two edits of `path` that overlap.
fn refusal_overlap(path: &str, first: &Range<usize>, second: &Range<usize>) -> String {
    format!(
        "two edits overlap in {}, at bytes {}..{} and {}..{}: nothing is edited",
        clean(path),
        first.start,
        first.end,
        second.start,
        second.end
    )
}

/// `paths`, made safe, joined with `, `.
fn listed(paths: &[String]) -> String {
    paths
        .iter()
        .map(|p| clean(p))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How many places the words of a failed check of a rename name.
const NAMED_PLACES: usize = 10;

/// Exit code 1: the checks of a rename that failed, the words of each as
/// [`check_failed`] gives them, joined by a newline. `line_of(path, byte)` is the line,
/// from 1, of a byte of a file of the edited tree, given for each of
/// [`CheckFailure::bytes_named`].
pub(crate) fn checks_failed(
    failures: &[CheckFailure],
    line_of: &dyn Fn(&str, usize) -> u32,
) -> Failure {
    Failure {
        code: 1,
        message: failures
            .iter()
            .map(|f| check_failed(f, line_of))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The words of a failed check, `leyline: ` first: the check, why when there is a reason,
/// then up to [`NAMED_PLACES`] places as `path:line`, by path then line, each with what
/// was expected and what was found, then how many more there were.
fn check_failed(failure: &CheckFailure, line_of: &dyn Fn(&str, usize) -> u32) -> String {
    let said = |pieces: &[Piece]| -> String {
        pieces
            .iter()
            .map(|p| match p {
                Piece::Text(text) => clean(text),
                Piece::At(path, byte) => {
                    format!("{}:{}", clean(path), line_of(path, *byte))
                }
            })
            .collect()
    };
    let mut lines: Vec<(String, u32, String, String)> = failure
        .places
        .iter()
        .map(|m| {
            let line = match m.spot {
                Spot::Line(line) => line,
                Spot::Byte(byte) => line_of(&m.path, byte),
            };
            (m.path.clone(), line, said(&m.expected), said(&m.found))
        })
        .collect();
    lines.sort();
    lines.dedup();
    let mut out = format!(
        "leyline: the rename fails the check {}",
        check_name(failure.check)
    );
    if let Some(reason) = &failure.reason {
        out.push_str(&format!(": {}", clean(reason)));
    }
    out.push_str("; nothing written");
    for (path, line, expected, found) in lines.iter().take(NAMED_PLACES) {
        out.push_str(&format!(
            "\n  {}:{line}  expected {expected}, found {found}",
            clean(path)
        ));
    }
    if lines.len() > NAMED_PLACES {
        out.push_str(&format!("\n  and {} more", lines.len() - NAMED_PLACES));
    }
    out
}

/// Exit code 1: the check "indexed again" of a rename failed, the indexer's run on the
/// edited tree not had for `why`, as a check failed for a reason says it.
fn edited_tree_not_indexed(why: &Unavailable) -> Failure {
    let failure = CheckFailure::because(
        Check::IndexedAgain,
        format!(
            "the indexer's run on the edited tree failed: {}",
            why.reason()
        ),
    );
    checks_failed(&[failure], &|_, _| 1)
}

/// The name of a check of a rename, as its failure says it.
fn check_name(check: Check) -> &'static str {
    match check {
        Check::ReadBack => "read back",
        Check::IndexedAgain => "indexed again",
        Check::ResolvedAgain => "resolved again",
    }
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::domain::unavailable::Unavailable;
    use sorcerer_leyline_store::error::StoreError;

    use super::*;
    use crate::domain::deps_request::Without;
    use crate::domain::rename::check::{Mismatch, said as said_text};

    /// The message and code a failure is given.
    fn said(e: Error) -> (String, u8) {
        let failure = Failure::from(e);
        (failure.message, failure.code)
    }

    /// A grammar that cannot be had, as the port says why.
    fn no_grammar() -> sorcerer_leyline_lang::NoGrammar {
        sorcerer_leyline_lang::NoGrammar {
            language: "synthetic",
            why: "it could not be fetched".to_string(),
        }
    }

    /// The words every arm that carries a grammar that cannot be had says, with code 1.
    fn no_grammar_said() -> (String, u8) {
        (
            "leyline: the synthetic grammar could not be had: it could not be fetched".to_string(),
            1,
        )
    }

    /// The command line's own: a file of the language was to be parsed.
    #[test]
    fn a_grammar_that_cannot_be_had_says_which_and_why_with_code_1() {
        assert_eq!(said(Error::NoGrammar(no_grammar())), no_grammar_said());
    }

    /// The history's: a commit or the folder was being indexed.
    #[test]
    fn a_grammar_the_history_cannot_have_is_said_the_same_with_code_1() {
        let e = Error::History(HistoryError::NoGrammar(no_grammar()));
        assert_eq!(said(e), no_grammar_said());
    }

    /// `dupes`': a revision's definitions were being gathered. The file budget is not
    /// named.
    #[test]
    fn a_grammar_dupes_cannot_have_is_said_the_same_with_code_1() {
        let e = Error::Gather {
            failed: GatherError::NoGrammar(no_grammar()),
            budget_seconds: 2.0,
        };
        assert_eq!(said(e), no_grammar_said());
    }

    /// The same words as a store that cannot be opened: `leyline: ` and the reason.
    #[test]
    fn a_grammar_that_cannot_be_had_is_said_as_a_store_that_cannot_be_opened() {
        let store = said(Error::Store(StoreError::Foreign("s.db".to_string())));
        assert_eq!(store.1, no_grammar_said().1);
        assert!(store.0.starts_with("leyline: "), "{}", store.0);
    }

    /// `show::not_one` built this before: no `leyline: `, code 2.
    #[test]
    fn a_target_that_names_nothing_says_so_with_code_2() {
        let e = Error::NotOne {
            target: "nope\u{1b}".to_string(),
            found: Vec::new(),
        };
        assert_eq!(
            said(e),
            ("no definition matches nope\\u{1b}".to_string(), 2)
        );
    }

    /// `show::not_one` built this before: each address on a line, indented by two.
    #[test]
    fn a_target_that_names_several_lists_them_with_code_2() {
        let e = Error::NotOne {
            target: "run".to_string(),
            found: vec!["a.py:run".to_string(), "b.py:K.run\n".to_string()],
        };
        let expected = "run matches 2 definitions:\n  a.py:run\n  b.py:K.run\\n";
        assert_eq!(said(e), (expected.to_string(), 2));
    }

    /// `defs::repo_path` built this before: `Failure::error` of the path as typed.
    #[test]
    fn a_path_outside_the_repository_is_named_as_typed_with_code_1() {
        let e = Error::PathOutside {
            path: "/elsewhere/x\u{202e}.py".to_string(),
        };
        let expected = "leyline: path is outside the repository: /elsewhere/x\\u{202e}.py";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// The refusal of `WORKTREE` (`Env::refuse_worktree` then, the domain's
    /// `refuse_worktree` now) built this before: `Failure::error` of its sentence.
    #[test]
    fn worktree_where_the_folder_is_not_read_is_refused_with_code_1() {
        let expected = "leyline: WORKTREE can be read with --at, or as the second revision \
                        of changed and diff";
        assert_eq!(said(Error::WorktreeRefused), (expected.to_string(), 1));
    }

    /// The refusal of the half at `WORKTREE` (`Env::refuse_deps_at_worktree` then, the
    /// domain's `refuse_deps_at_worktree` now) built this before.
    #[test]
    fn the_dependency_half_of_worktree_is_refused_with_code_1() {
        let expected = "leyline: --deps cannot be asked of WORKTREE";
        assert_eq!(said(Error::DepsAtWorktree), (expected.to_string(), 1));
    }

    /// `show::run` built these two before: `Failure::error` of its words.
    #[test]
    fn a_definition_that_cannot_be_read_back_says_why_with_code_1() {
        assert_eq!(
            said(Error::UnknownLanguage),
            ("leyline: unknown language".to_string(), 1)
        );
        assert_eq!(
            said(Error::DefinitionOutOfRange),
            ("leyline: definition is out of range".to_string(), 1)
        );
    }

    /// `history_questions::origin` built this before: `Failure::error` of its words, the
    /// address made safe with them.
    #[test]
    fn a_lineage_with_no_event_says_so_with_code_1() {
        let e = Error::NoEventRecorded {
            address: "a.x:f\u{1b}".to_string(),
        };
        let expected = "leyline: no event is recorded for a.x:f\\u{1b}";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// `question.rs` built these three before, code 2, each name made safe: a
    /// definition in a language with no indexer, `users` of a module (without its
    /// ordinals), and a path under which no file is read at the revision.
    #[test]
    fn what_a_question_cannot_answer_says_why_with_code_2() {
        let e = Error::NoIndexer {
            address: "q.x:qq\u{1b}".to_string(),
        };
        let expected = "leyline: q.x:qq\\u{1b} is in a language with no indexer; this \
                        question needs the dependency half";
        assert_eq!(said(e), (expected.to_string(), 2));
        let e = Error::IsAModule {
            target: "a\u{1b}.x".to_string(),
        };
        let expected =
            "leyline: a\\u{1b}.x is a module; users answers for a definition, not for a module";
        assert_eq!(said(e), (expected.to_string(), 2));
        let e = Error::IsAModule {
            target: "d/a.x#2".to_string(),
        };
        let expected =
            "leyline: d/a.x is a module; users answers for a definition, not for a module";
        assert_eq!(said(e), (expected.to_string(), 2));
        let e = Error::NoFileRead {
            at: "WORKTREE".to_string(),
            path: "no/such\u{1b}".to_string(),
        };
        let expected = "leyline: no file read at WORKTREE matches no/such\\u{1b}";
        assert_eq!(said(e), (expected.to_string(), 2));
    }

    /// `history_questions::changed` built these two before: a path under which no file
    /// is read at either revision, code 2, each name made safe; and an address of the
    /// diff in neither revision, `Failure::error` of its words, on one line.
    #[test]
    fn what_changed_cannot_answer_says_why() {
        let e = Error::NoFileReadAtEither {
            from: "v1\u{1b}".to_string(),
            to: "WORKTREE".to_string(),
            path: "no/such\u{202e}".to_string(),
        };
        let expected = "leyline: no file read at v1\\u{1b} or WORKTREE matches no/such\\u{202e}";
        assert_eq!(said(e), (expected.to_string(), 2));
        let e = Error::NoDefinitionOfEither {
            address: "a.x:gone".to_string(),
        };
        let (message, code) = said(e);
        assert_eq!(
            (message.as_str(), code),
            (
                "leyline: the diff names a.x:gone, which is no definition of either revision",
                1
            )
        );
        assert!(!message.contains('\n'));
    }

    /// `city.rs` built these three before: `Failure::error` of its words, a path made
    /// safe in them before the whole was.
    #[test]
    fn what_city_cannot_do_says_why_with_code_1() {
        assert_eq!(
            said(Error::FolderNotOn),
            (
                "leyline: --deps at the working folder is answered only from HEAD".to_string(),
                1
            )
        );
        let e = Error::CodeOverLimit { size: 54, limit: 1 };
        let expected = "leyline: the code of this change is 54 bytes, over the limit of 1: \
                        --code-limit BYTES allows more, --no-code leaves the code out";
        assert_eq!(said(e), (expected.to_string(), 1));
        let why = || std::io::Error::from_raw_os_error(17);
        let shown = why().to_string();
        let e = Error::PageNotWritten {
            what: Unwritten::Folder,
            path: "out\u{1b}/x".into(),
            why: why(),
        };
        let expected = format!("leyline: cannot create out\\u{{1b}}/x: {shown}");
        assert_eq!(said(e), (expected, 1));
        let e = Error::PageNotWritten {
            what: Unwritten::File,
            path: "out/city.html".into(),
            why: why(),
        };
        let expected = format!("leyline: cannot write out/city.html: {shown}");
        assert_eq!(said(e), (expected, 1));
    }

    /// `live.rs`, `live/serve.rs` and `live/source.rs` built these before: `Failure::error`
    /// of their words, made safe as a whole; and what `run.rs::main` built for stdout.
    #[test]
    fn what_the_live_city_cannot_do_says_why_with_code_1() {
        let io = || std::io::Error::from_raw_os_error(48);
        let shown = io().to_string();
        let e = Error::CannotListen {
            port: 8080,
            why: Box::new(io()),
        };
        let expected = format!("leyline: cannot listen on 127.0.0.1:8080: {shown}");
        assert_eq!(said(e), (expected, 1));
        let e = Error::CannotListen {
            port: 0,
            why: "in use\u{1b}".into(),
        };
        let expected = "leyline: cannot listen on 127.0.0.1:0: in use\\u{1b}";
        assert_eq!(said(e), (expected.to_string(), 1));
        let e = Error::OutputNotWritten { why: io() };
        let expected = format!("leyline: cannot write output: {shown}");
        assert_eq!(said(e), (expected, 1));
        let random = getrandom::Error::UNSUPPORTED;
        let e = Error::NoToken { why: random };
        let expected = format!("leyline: cannot make a token: {random}");
        assert_eq!(said(e), (expected, 1));
        let e = Error::InterruptNotCaught {
            why: ctrlc::Error::MultipleHandlers,
        };
        let expected = "leyline: cannot catch the interrupt: Ctrl-C error: Ctrl-C signal \
                        handler already registered";
        assert_eq!(said(e), (expected.to_string(), 1));
        let watcher = || notify::Error::generic("no backend");
        let e = Error::FolderNotWatched { why: watcher() };
        let expected = format!("leyline: cannot watch the working folder: {}", watcher());
        assert_eq!(said(e), (expected, 1));
        let e = Error::StoppedAccepting { why: io() };
        let expected = format!("leyline: stopped accepting connections: {shown}");
        assert_eq!(said(e), (expected, 1));
        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let e = Error::DescriptionNotSerialised { why: json() };
        assert_eq!(said(e), (format!("leyline: {}", json()), 1));
    }

    /// `live.rs::why_ended` and `live/source.rs` built these before, without `leyline: `,
    /// and `live.rs::run` gave them `Failure::error`, made safe as a whole.
    #[test]
    fn why_the_live_city_no_longer_follows_is_said_with_code_1() {
        let ended = |why| said(Error::NoLongerFollowing { why });
        let limit = "leyline: cannot watch the working folder: the system's limit on watches \
                     was reached with 12 directories watched";
        assert_eq!(
            ended(Unfollowed::WatchLimit { watching: 12 }),
            (limit.to_string(), 1)
        );
        assert_eq!(
            ended(Unfollowed::WatchEnded),
            (
                "leyline: no longer following: the watch of the working folder ended".to_string(),
                1
            )
        );
        assert_eq!(
            ended(Unfollowed::AnswersEnded),
            (
                "leyline: no longer following: the answers ended".to_string(),
                1
            )
        );
        let panicked = Unfollowed::Panicked {
            text: "in a wait\u{1b}".to_string(),
        };
        assert_eq!(
            ended(panicked),
            (
                "leyline: no longer following: the engine panicked: in a wait\\u{1b}".to_string(),
                1
            )
        );
    }

    /// `live/follow.rs::attempt` built this before for an answer that panicked: the text
    /// as raised, not made safe; and `follow.rs` put `failure.message` on the page.
    #[test]
    fn an_answer_that_panicked_is_said_as_raised_with_code_1() {
        let e = Error::AnswerPanicked {
            text: "read 2\u{1b}".to_string(),
        };
        assert_eq!(
            said(e),
            ("leyline: the engine panicked: read 2\u{1b}".to_string(), 1)
        );
        let e = Error::FolderNotOn;
        assert_eq!(words(&e), Failure::from(Error::FolderNotOn).message);
    }

    /// `question/folder.rs` built these two before: `Failure::error` of its words, a
    /// path made safe with them.
    #[test]
    fn a_folder_or_a_file_of_it_not_read_says_so_with_code_1() {
        assert_eq!(
            said(Error::FolderNotRead),
            ("leyline: the working folder was not read".to_string(), 1)
        );
        let e = Error::FileNotRead {
            path: "a\u{1b}.x".to_string(),
        };
        assert_eq!(said(e), ("leyline: a\\u{1b}.x was not read".to_string(), 1));
    }

    /// `deps::cannot_be_had` built this before: code 1, what and why, then what to do
    /// and the way to go without, each made safe.
    #[test]
    fn a_half_that_cannot_be_had_says_what_to_do_with_code_1() {
        let e = Error::HalfCannotBeHad {
            language: "toy".to_string(),
            revision: "v1\u{1b}".to_string(),
            why: Box::new(Unavailable::NotFound {
                program: "idx".to_string(),
                program_env: "LEYLINE_IDX".to_string(),
                helper: false,
                recipe: true,
            }),
            without: Without::NoDeps,
        };
        let expected = "leyline: the dependency half cannot be had for toy at v1\\u{1b}: idx is \
                        not installed.\nRun `leyline setup`, or pass --no-deps to compare \
                        without it.";
        assert_eq!(said(e), (expected.to_string(), 1));
        let e = Error::HalfCannotBeHad {
            language: "toy".to_string(),
            revision: "HEAD".to_string(),
            why: Box::new(Unavailable::Store {
                reason: "locked".to_string(),
            }),
            without: Without::NoWay,
        };
        let expected = "leyline: the dependency half cannot be had for toy at HEAD: the \
                        dependency file cannot be used: locked.";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// `diff::never_even` built this before: code 1, the revisions as written, the files
    /// not covered at either end, the reason of the ask that failed when one did, then
    /// what to do, each made safe.
    #[test]
    fn ends_that_cannot_be_brought_even_say_which_files_with_code_1() {
        let e = |why: Option<Unavailable>| Error::NeverEven {
            language: "toy".to_string(),
            revisions: ["v1\u{1b}".to_string(), "HEAD".to_string()],
            not_covered: vec!["a.x".to_string(), "b\u{1b}.x".to_string()],
            why: why.map(Box::new),
        };
        let expected = "leyline: the dependency half cannot be had for toy at v1\\u{1b} and \
                        HEAD: the two revisions cannot be brought to leave out the same files \
                        (a.x, b\\u{1b}.x).\nAdd them to .leyline/ignore, or pass --no-deps to \
                        compare without it.";
        assert_eq!(said(e(None)), (expected.to_string(), 1));
        let why = Unavailable::Failed {
            indexer: "idx".to_string(),
            reason: "cannot read\u{1b}".to_string(),
        };
        let expected = "leyline: the dependency half cannot be had for toy at v1\\u{1b} and \
                        HEAD: the two revisions cannot be brought to leave out the same files \
                        (a.x, b\\u{1b}.x): idx failed: cannot read\\u{1b}.\nAdd them to \
                        .leyline/ignore, or pass --no-deps to compare without it.";
        assert_eq!(said(e(Some(why))), (expected.to_string(), 1));
    }

    /// The history library's error went through the blanket `From` before:
    /// `Failure::error` of its text, made safe. The last two places that relied on it,
    /// `question.rs::asked` and `rename.rs::run` resolving a revision, now give
    /// `Error::History` of the same error.
    #[test]
    fn a_history_error_is_its_text_after_leyline_with_code_1() {
        let e = HistoryError::IgnoreFile("x\n".to_string(), "it is not UTF-8".to_string());
        let expected = "leyline: cannot read the ignore file x\\n: it is not UTF-8";
        assert_eq!(said(e.into()), (expected.to_string(), 1));
        let e = HistoryError::UnknownRevision("nope".to_string());
        assert_eq!(
            said(e.into()),
            ("leyline: unknown revision: nope".to_string(), 1)
        );
    }

    /// An answer that could not be made JSON went through the blanket `From` before, at
    /// each command's `json(..)?`: `Failure::error` of serde's text, made safe.
    #[test]
    fn an_answer_not_made_json_is_serdes_text_after_leyline_with_code_1() {
        let why = <serde_json::Error as serde::ser::Error>::custom("key must be a string\u{1b}");
        let e = Error::AnswerNotSerialised { why };
        let expected = "leyline: key must be a string\\u{1b}";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// The store's error went through the blanket `From` before, as the history's did.
    #[test]
    fn a_store_error_is_its_text_after_leyline_with_code_1() {
        let e = StoreError::Foreign("s.db".to_string());
        let expected = "leyline: s.db is a database but not a Leyline store; refusing to touch it";
        assert_eq!(said(e.into()), (expected.to_string(), 1));
    }

    /// `dupes::gather_failure` built these before: a file over its budget in the words
    /// of the index with the budget's seconds, the history's text, and the gather's own
    /// text, each after `leyline: `, made safe, with code 1.
    #[test]
    fn definitions_that_cannot_be_gathered_say_why_with_code_1() {
        let gather = |failed: GatherError| Error::Gather {
            failed,
            budget_seconds: 2.5,
        };
        let e = gather(GatherError::OverBudget {
            path: "src/x\u{1b}.py".to_string(),
        });
        let expected = "leyline: src/x\\u{1b}.py took longer than 2.5 s to analyse; add it to \
                        .leyline/ignore, or raise --file-budget";
        assert_eq!(said(e), (expected.to_string(), 1));
        let e = gather(GatherError::History(HistoryError::UnknownRevision(
            "nope".to_string(),
        )));
        assert_eq!(said(e), ("leyline: unknown revision: nope".to_string(), 1));
        let e = gather(GatherError::Differs {
            path: "a.x".to_string(),
        });
        let expected = "leyline: a.x: the parse does not give the definitions the store has for it";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// Each refusal's words, as said, with code 1.
    fn says_each(refusals: Vec<(Refusal, &str)>) {
        for (refusal, words) in refusals {
            let e = Error::RenameRefused { refusal };
            assert_eq!(said(e), (words.to_string(), 1));
        }
    }

    /// `Refusal::message`, through `rename::refused`, gave each of these before, with
    /// code 1: the refusals of the target, the names and the family.
    #[test]
    fn each_refusal_of_the_target_or_its_family_says_what_it_said_with_code_1() {
        let s = |t: &str| t.to_string();
        says_each(vec![
            (
                Refusal::Module {
                    address: s("a.x\u{1b}"),
                },
                "leyline: a.x\\u{1b} is a module; rename renames a function, a class, a constant or a method",
            ),
            (
                Refusal::Kind {
                    address: s("a.x:T"),
                    kind: s("struct"),
                },
                "leyline: a.x:T is a struct; rename renames a function, a class, a constant or a method",
            ),
            (
                Refusal::NotIdentifier { new: s("a-b") },
                "leyline: \"a-b\" is not an identifier",
            ),
            (
                Refusal::SameName {
                    address: s("a.x:f"),
                    new: s("f"),
                },
                "leyline: a.x:f is already named f",
            ),
            (
                Refusal::Called {
                    name: s("print"),
                    old: true,
                },
                "leyline: print is a name the language itself calls: a definition of that name is not renamed",
            ),
            (
                Refusal::Called {
                    name: s("print"),
                    old: false,
                },
                "leyline: print is a name the language itself calls: no definition is renamed to it",
            ),
            (
                Refusal::NoBases {
                    address: s("a.x:C.f"),
                    language: s("lang"),
                },
                "leyline: a.x:C.f is a method, and the lang language data gives no way to read a class's bases: its family cannot be worked out, and no method of the language is renamed",
            ),
            (
                Refusal::Outside {
                    member: s("a.x:C.f"),
                    symbol: s("lib Base#f()."),
                },
                "leyline: a.x:C.f implements lib Base#f()., outside the repository: its family is not renamed",
            ),
            (
                Refusal::Unplaced {
                    member: s("a.x:C.f"),
                    at: Vec::new(),
                },
                "leyline: the index relates a.x:C.f to a symbol where the engine reads no definition: its family cannot be worked out",
            ),
            (
                Refusal::Unplaced {
                    member: s("a.x:C.f"),
                    at: vec![(s("b.x"), Some(3)), (s("b.y"), None)],
                },
                "leyline: the index relates a.x:C.f to a symbol at b.x:3, where the engine reads no definition: its family cannot be worked out\nleyline: the index relates a.x:C.f to a symbol at b.y, where the engine reads no definition: its family cannot be worked out",
            ),
            (
                Refusal::Unsettled {
                    class: s("a.x:C"),
                    base: s("B"),
                    member: s("a.x:C.f"),
                },
                "leyline: a.x:C names the base B, which is not settled: what a.x:C.f implements cannot be worked out",
            ),
            (
                Refusal::NoClass {
                    class: s("a.x:C"),
                    base: s("B"),
                    on: vec![s("b.x:B"), s("c.x:B")],
                    member: s("a.x:C.f"),
                },
                "leyline: a.x:C names the base B, which is settled on b.x:B, c.x:B, no class: what a.x:C.f implements cannot be worked out",
            ),
            (
                Refusal::NoClass {
                    class: s("a.x:C"),
                    base: s("B"),
                    on: Vec::new(),
                    member: s("a.x:C.f"),
                },
                "leyline: a.x:C names the base B, which is settled on nothing, no class: what a.x:C.f implements cannot be worked out",
            ),
        ]);
    }

    /// `Refusal::message`, through `rename::refused`, gave each of these before, with
    /// code 1: the refusals of the files and the edits; renaming past the size limit was
    /// `within_the_limit`'s own failure, the same words with code 1.
    #[test]
    fn each_refusal_of_the_files_or_the_edits_says_what_it_said_with_code_1() {
        let s = |t: &str| t.to_string();
        says_each(vec![
            (
                Refusal::Stub {
                    stub: s("a.xi"),
                    path: s("a.x"),
                },
                "leyline: a.xi is a stub beside a.x: the index resolves its names through the stub, which the engine does not read",
            ),
            (
                Refusal::NotCovered {
                    path: s("a.x"),
                    why: s("too big"),
                },
                "leyline: the indexer did not read a.x, the target's file (too big): the index says nothing of it",
            ),
            (
                Refusal::Folder {
                    differ: vec![s("a.x"), s("b.x")],
                    missing: vec![s("c.x")],
                    links: vec![s("d.x")],
                },
                "leyline: these files to be edited differ from HEAD in the working folder: a.x, b.x\nleyline: these files to be edited are missing from the working folder: c.x\nleyline: these files to be edited are symbolic links, or are reached through one, in the working folder: d.x",
            ),
            (
                Refusal::Folder {
                    differ: Vec::new(),
                    missing: Vec::new(),
                    links: vec![s("d.x")],
                },
                "leyline: these files to be edited are symbolic links, or are reached through one, in the working folder: d.x",
            ),
            (
                Refusal::Taken {
                    new: s("g"),
                    other: s("a.x:C.g"),
                    beside: s("a.x:C.f"),
                },
                "leyline: g is already the own name of a.x:C.g, in the container of a.x:C.f",
            ),
            (
                Refusal::Bound {
                    new: s("g"),
                    path: s("a.x"),
                },
                "leyline: g is already bound at the top of a.x",
            ),
            (
                Refusal::Imported {
                    new: s("g"),
                    paths: vec![s("a.x"), s("b.x")],
                },
                "leyline: a.x imports something under g\nleyline: b.x imports something under g",
            ),
            (
                Refusal::Overlap {
                    path: s("a.x"),
                    first: 0..2,
                    second: 1..3,
                },
                "leyline: two edits overlap in a.x, at bytes 0..2 and 1..3: nothing is edited",
            ),
            (
                Refusal::PastTheLimit {
                    path: s("a.x"),
                    length: 1_048_577,
                },
                "leyline: renaming makes a.x 1048577 bytes long, over the size limit of \
                 1048576 bytes on a file the engine reads: a commit of it would not be read",
            ),
        ]);
    }

    /// A symbol the index relates to a member with no place (no command reaches it:
    /// `positions` keeps no such relation) leaves the message as it was; at most
    /// [`NAMED_PLACES`] places are named, then how many more.
    #[test]
    fn a_symbol_related_with_no_place_is_named_nowhere_and_places_are_counted_past_ten() {
        let nowhere = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: Vec::new(),
        };
        assert_eq!(
            rename_refused(&nowhere).message,
            "leyline: the index relates a.x:C.f to a symbol where the engine reads no \
             definition: its family cannot be worked out"
        );
        let many = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: (1..=12).map(|n| ("b.x".to_string(), Some(n))).collect(),
        };
        let message = rename_refused(&many).message;
        let lines: Vec<&str> = message.lines().collect();
        assert_eq!(lines.len(), 11, "{message}");
        assert_eq!(
            lines[9],
            "leyline: the index relates a.x:C.f to a symbol at b.x:10, where the engine \
             reads no definition: its family cannot be worked out"
        );
        assert_eq!(lines[10], "leyline: and 2 more");
        // A place in a file the engine does not read is named by its path alone.
        let unread = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: vec![("b.y".to_string(), None)],
        };
        assert!(
            rename_refused(&unread).message.contains(" at b.y, where"),
            "{}",
            rename_refused(&unread).message
        );
    }

    #[test]
    fn a_refusal_that_names_several_files_prefixes_each_line() {
        let refusal = Refusal::Imported {
            new: "g".to_string(),
            paths: vec!["a.x".to_string(), "b.x".to_string()],
        };
        assert_eq!(
            rename_refused(&refusal).message,
            "leyline: a.x imports something under g\nleyline: b.x imports something under g"
        );
    }

    /// `rename::lists::not_settled` built this before: `Failure::error` of the sentence,
    /// the address made safe, code 1.
    #[test]
    fn a_definition_renamed_the_table_lacks_is_named_with_code_1() {
        let e = Error::NotInTheTable {
            address: "a.x:f\u{1b}".to_string(),
        };
        let expected = "leyline: the table of names has no definition a.x:f\\u{1b}, a definition \
                        renamed";
        assert_eq!(said(e), (expected.to_string(), 1));
    }

    /// `CheckFailure::message` gave these before: the check, then the place by its line
    /// (here the byte), what was expected and what was found; or the check and its reason
    /// at no place; two failures one after the other. Each with code 1, as rename gave it.
    #[test]
    fn a_failed_check_says_which_why_and_where_with_code_1() {
        let mut found = said_text("implements ");
        found.extend(said_text("the symbol defined at "));
        found.push(Piece::At("a.x".to_string(), 10));
        let at = CheckFailure {
            check: Check::IndexedAgain,
            reason: None,
            places: vec![Mismatch {
                path: "a.x".to_string(),
                spot: Spot::Byte(10),
                expected: said_text("no such relation"),
                found,
            }],
        };
        let by_byte = |_: &str, byte: usize| byte as u32;
        let failure = checks_failed(std::slice::from_ref(&at), &by_byte);
        let at_words = "leyline: the rename fails the check indexed again; nothing written\n  \
                        a.x:10  expected no such relation, found implements the symbol defined \
                        at a.x:10";
        assert_eq!((failure.message.as_str(), failure.code), (at_words, 1));
        let counted = CheckFailure::because(
            Check::IndexedAgain,
            "relations from no place of the tree differ: 1".to_string(),
        );
        let failure = checks_failed(std::slice::from_ref(&counted), &by_byte);
        let counted_words = "leyline: the rename fails the check indexed again: relations from no \
                             place of the tree differ: 1; nothing written";
        assert_eq!((failure.message.as_str(), failure.code), (counted_words, 1));
        let both = checks_failed(&[at, counted], &by_byte);
        assert_eq!(both.message, format!("{at_words}\n{counted_words}"));
    }

    /// The failures of a rename's checks, as `checked` built them before with
    /// [`checks_failed`] and the lines it had read: each place at its line.
    #[test]
    fn a_rename_whose_checks_failed_says_each_at_its_line_with_code_1() {
        let mut found = said_text("implements ");
        found.extend(said_text("the symbol defined at "));
        found.push(Piece::At("a.x".to_string(), 10));
        let at = CheckFailure {
            check: Check::IndexedAgain,
            reason: None,
            places: vec![Mismatch {
                path: "a.x".to_string(),
                spot: Spot::Byte(10),
                expected: said_text("no such relation"),
                found,
            }],
        };
        let read_back = CheckFailure {
            check: Check::ResolvedAgain,
            reason: None,
            places: vec![Mismatch {
                path: "b\n.x".to_string(),
                spot: Spot::Byte(4),
                expected: said_text("a.x:f"),
                found: said_text("nothing"),
            }],
        };
        let lines = [(("a.x".to_string(), 10), 3), (("b\n.x".to_string(), 4), 2)];
        let e = Error::RenameChecksFailed {
            failures: vec![at, read_back],
            lines: lines.into_iter().collect(),
        };
        let words = "leyline: the rename fails the check indexed again; nothing written\n  \
                     a.x:3  expected no such relation, found implements the symbol defined at \
                     a.x:3\nleyline: the rename fails the check resolved again; nothing written\n  \
                     b\\n.x:2  expected a.x:f, found nothing";
        let failure = Failure::from(e);
        assert_eq!((failure.message.as_str(), failure.code), (words, 1));
    }

    /// A run of the indexer on the edited tree that could not be had, as `second_check`
    /// built its failure before: the check "indexed again" failed for its reason, made
    /// safe.
    #[test]
    fn an_edited_tree_not_indexed_fails_the_check_indexed_again_with_code_1() {
        let why = Unavailable::Local {
            reason: "the indexer could not analyse \u{1b}b.py".to_string(),
        };
        let failure = Failure::from(Error::EditedTreeNotIndexed { why: Box::new(why) });
        let words = "leyline: the rename fails the check indexed again: the indexer's run on the \
                     edited tree failed: the indexer could not analyse \\u{1b}b.py; nothing \
                     written";
        assert_eq!((failure.message.as_str(), failure.code), (words, 1));
    }

    /// A broken file the lists read again and cannot, as `uncommitted` built its failure
    /// before: the path made safe, the system's words as they are.
    #[test]
    fn a_broken_file_that_cannot_be_read_again_says_why_with_code_1() {
        let e = Error::BrokenFileNotRead {
            path: "pkg/bad\n.py".to_string(),
            why: std::io::Error::new(std::io::ErrorKind::NotFound, "gone\there"),
        };
        let failure = Failure::from(e);
        let words = "leyline: cannot read pkg/bad\\n.py: gone\there";
        assert_eq!((failure.message.as_str(), failure.code), (words, 1));
    }

    #[test]
    fn a_message_names_ten_places_by_path_then_line() {
        let places = (0..12)
            .rev()
            .map(|i| Mismatch {
                path: if i % 2 == 0 { "b.x" } else { "a.x" }.to_string(),
                spot: Spot::Line(i + 1),
                expected: said_text("this"),
                found: said_text("that"),
            })
            .collect();
        let failure = CheckFailure {
            check: Check::ResolvedAgain,
            reason: None,
            places,
        };
        let message = checks_failed(&[failure], &|_, _| 0).message;
        let lines: Vec<&str> = message.lines().collect();
        assert_eq!(
            lines[0],
            "leyline: the rename fails the check resolved again; nothing written"
        );
        assert_eq!(lines[1], "  a.x:2  expected this, found that");
        assert_eq!(lines[6], "  a.x:12  expected this, found that");
        assert_eq!(lines[7], "  b.x:1  expected this, found that");
        assert_eq!(lines[10], "  b.x:7  expected this, found that");
        assert_eq!(lines[11], "  and 2 more");
        assert_eq!(lines.len(), 12);
    }

    /// Moved whole from the write of a rename, where `message` gave these words.
    #[test]
    fn a_failure_that_could_not_put_back_names_each_file() {
        let failure = WriteFailure::Moved {
            path: "b.py".to_string(),
            why: "denied".to_string(),
            put_back: Vec::new(),
            not_put_back: vec![("a.py".to_string(), "gone".to_string())],
        };
        assert_eq!(
            rename_not_written(&failure),
            "leyline: cannot move the new content of b.py into place: denied; these files \
             hold the new content and could not be put back: a.py (gone)"
        );
    }

    /// `WriteFailure::message` gave these before, and rename made each a failure of code 1:
    /// a file changed since it was read; a link at the file or on the way to it; a file
    /// that cannot be read again or whose new content cannot be written beside it; a move
    /// into place that failed first, after files were moved and put back, and with files
    /// that could not be put back. Paths and the system's words made safe.
    #[test]
    fn each_write_of_a_rename_that_did_not_happen_says_why_with_code_1() {
        let moved = |put_back: &[&str], not_put_back: &[(&str, &str)]| WriteFailure::Moved {
            path: "b.py".to_string(),
            why: "denied".to_string(),
            put_back: put_back.iter().map(|p| p.to_string()).collect(),
            not_put_back: not_put_back
                .iter()
                .map(|(p, why)| (p.to_string(), why.to_string()))
                .collect(),
        };
        let link = |path: &str, link: &str| WriteFailure::Link {
            path: path.to_string(),
            link: link.to_string(),
        };
        let cases = [
            (
                WriteFailure::Changed {
                    path: "b.py".to_string(),
                },
                "leyline: b.py changed in the working folder after it was read; nothing written",
            ),
            (
                link("b.py", "b.py"),
                "leyline: b.py is a symbolic link, and a rename never writes through a link; \
                 nothing written",
            ),
            (
                link("pkg/c.py", "pkg"),
                "leyline: pkg/c.py is reached through pkg, a symbolic link, and a rename never \
                 writes through a link; nothing written",
            ),
            (
                WriteFailure::NotWritten {
                    path: "locked/b.py".to_string(),
                    why: "Permission denied (os error 13)".to_string(),
                },
                "leyline: cannot write locked/b.py: Permission denied (os error 13); nothing \
                 written",
            ),
            (
                moved(&[], &[]),
                "leyline: cannot move the new content of b.py into place: denied; nothing \
                 written",
            ),
            (
                moved(&["a.py"], &[]),
                "leyline: cannot move the new content of b.py into place: denied; the files \
                 already written were put back, and nothing is changed",
            ),
            (
                moved(&[], &[("a.py", "gone")]),
                "leyline: cannot move the new content of b.py into place: denied; these files \
                 hold the new content and could not be put back: a.py (gone)",
            ),
            (
                moved(&["a.py"], &[("c.py", "gone"), ("d.py", "lost")]),
                "leyline: cannot move the new content of b.py into place: denied; these files \
                 hold the new content and could not be put back: c.py (gone), d.py (lost)",
            ),
            (
                WriteFailure::NotWritten {
                    path: "a\u{1b}.py".to_string(),
                    why: "no\nway".to_string(),
                },
                "leyline: cannot write a\\u{1b}.py: no\\nway; nothing written",
            ),
        ];
        for (failure, words) in cases {
            let e = Error::RenameNotWritten { failure };
            assert_eq!(said(e), (words.to_string(), 1));
        }
    }

    /// `setup::cannot_install` built these before, code 1: the reason without its last
    /// full stop and blanks, then a full stop; for a program not found or a variable that
    /// names what cannot be run, the advice on a line of its own; each part cleaned.
    #[test]
    fn an_indexer_that_cannot_be_installed_says_why_and_what_to_do_with_code_1() {
        let reason = |reason: &str| reason.to_string();
        let cases = [
            (
                InstallFailure::Missing {
                    program: "node\u{1b}".to_string(),
                    program_env: "LEYLINE_NODE".to_string(),
                },
                "leyline: idx\\u{7} could not be installed: node\\u{1b} was not found.\n\
                 Install node\\u{1b} or set LEYLINE_NODE.",
            ),
            (
                InstallFailure::Unusable {
                    program: "npm".to_string(),
                    program_env: "LEYLINE_NPM\n".to_string(),
                },
                "leyline: idx\\u{7} could not be installed: LEYLINE_NPM\\n names a file that \
                 cannot be run.\nCorrect or unset LEYLINE_NPM\\n.",
            ),
            (
                InstallFailure::Installer {
                    reason: reason("npm ERR! the registry cannot be reached.. \n"),
                },
                "leyline: idx\\u{7} could not be installed: npm ERR! the registry cannot be \
                 reached.",
            ),
            (
                InstallFailure::NotProved {
                    reason: reason("the copy says 0.6.7\u{1b}"),
                },
                "leyline: idx\\u{7} could not be installed: the copy says 0.6.7\\u{1b}.",
            ),
            (
                InstallFailure::Local {
                    reason: reason("cannot make /h/x: denied"),
                },
                "leyline: idx\\u{7} could not be installed: cannot make /h/x: denied.",
            ),
        ];
        for (why, words) in cases {
            let e = Error::CannotInstall {
                indexer: "idx\u{7}".to_string(),
                why,
            };
            assert_eq!(said(e), (words.to_string(), 1));
        }
    }

    /// `setup::run` built this before, code 1, as it is.
    #[test]
    fn no_user_folder_to_install_into_says_to_set_leyline_home_with_code_1() {
        let expected = "leyline: cannot tell where to install, as HOME is unset or not \
                        absolute; set LEYLINE_HOME to a folder.";
        assert_eq!(said(Error::NoHome), (expected.to_string(), 1));
    }
}
