//! One answer: what `leyline city HEAD WORKTREE --json` prints for the folder as it
//! stands, worked out on a fresh reading of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use sorcerer_leyline_city::domain::describe::Description;
use sorcerer_leyline_history::{Change, CommitId, Unread};

use super::source::Source;
use crate::adapters::city_description::{self, described};
use crate::adapters::env::{Env, GlobalOptions, NotesInForce};
use crate::adapters::json_text::json_text;
use crate::adapters::watch_notes::WatchNotes;
use crate::domain::deps_request::DepsArgs;
use crate::domain::folder_keys::WORKTREE;
use crate::error::Error;
use crate::usecases::city::CodeLimit;

/// What every answer of a run is asked, owned by the thread that makes them.
#[derive(Clone)]
pub(crate) struct Asked {
    /// The options the command runs with: `-C DIR`, `--store`, `--ignore-file` and
    /// `--file-budget`.
    pub(crate) global: GlobalOptions,
    /// Only definitions whose file is this file or under this directory.
    pub(crate) path: Option<String>,
    /// What uses what changed: `--deps`.
    pub(crate) deps: Option<DepsArgs>,
    /// Whether the code is carried, and up to how many bytes of line text.
    pub(crate) code_limit: CodeLimit,
    /// The engine's ignore file, whose bytes each answer's mark holds; `None` for none.
    pub(crate) ignore_file: Option<PathBuf>,
}

/// What an answer without the reach is a function of, the path asked aside, which does
/// not change during a run: HEAD, the folder's changes, what is held and broken, the
/// files it did not read with why and those it cleared, and the bytes of the engine's
/// ignore file. Two readings with the same mark give the same
/// answer.
#[derive(PartialEq, Eq)]
pub(crate) struct Mark {
    head: CommitId,
    changes: Vec<Change>,
    held: Vec<String>,
    broken: Vec<String>,
    unread: BTreeMap<String, Unread>,
    cleared: BTreeSet<String>,
    /// `None` when there is no such file, or it cannot be read.
    ignore: Option<Vec<u8>>,
}

/// An answer, the commit the folder stood on when it was made, whether the reach was
/// asked, and its mark.
pub(crate) struct Answer {
    pub(crate) head: CommitId,
    /// The description, as `city --json` prints it.
    pub(crate) text: String,
    pub(crate) with_reach: bool,
    pub(crate) mark: Mark,
}

/// The answer for the folder as `source` has it now. Each answer reads the repository
/// and the folder afresh, and says nothing on stderr; the reach is asked only when
/// `with_reach` is true of the commit HEAD names, which it is given once, as soon as it
/// is read. `Ok(None)` when no answer is made: without the reach, the folder's mark is
/// `last`, that of the last answer made, which is the current one. `held` is set when
/// the reading of the folder failed on a file another program held.
pub(crate) fn make(
    asked: &Asked,
    with_reach: &dyn Fn(&CommitId) -> bool,
    source: &mut dyn Source,
    last: Option<&Mark>,
    held: &mut bool,
) -> Result<Option<Answer>, Error> {
    // Read before the options are: an edit in between is heard, and asks again.
    let ignore = asked
        .ignore_file
        .as_ref()
        .and_then(|path| std::fs::read(path).ok());
    let mut env = Env::new(&asked.global)?;
    env.notes = NotesInForce::Watch(WatchNotes::default());
    let head = env.repo.resolve("HEAD")?;
    let with_reach = asked.deps.is_some() && with_reach(&head);
    let folder = source
        .read(&env.repo, &head, &env.options)
        .inspect_err(|e| *held = e.held_by_another())?;
    let mark = Mark {
        head: head.clone(),
        changes: folder.changes(),
        held: folder.held.clone(),
        broken: folder.broken.clone(),
        unread: folder.unread().clone(),
        cleared: folder.cleared().clone(),
        ignore,
    };
    if !with_reach && last == Some(&mark) {
        return Ok(None);
    }
    env.attach(folder);
    let wanted = city_description::Asked {
        path: asked.path.as_deref(),
        deps: if with_reach {
            asked.deps.as_ref()
        } else {
            None
        },
        code_limit: asked.code_limit,
    };
    let description = described(&mut env, "HEAD", WORKTREE, &wanted)?;
    Ok(Some(Answer {
        head,
        text: description_text(&description)?,
        with_reach,
        mark,
    }))
}

/// The description as `city --json` prints it: JSON indented by two spaces, then a
/// newline.
fn description_text(description: &Description) -> Result<String, Error> {
    json_text(description).map_err(|why| Error::DescriptionNotSerialised { why })
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use sorcerer_leyline_history::Folder;
    use sorcerer_leyline_testkit::TestRepo;

    use crate::adapters::env::{Env, NotesInForce};
    use crate::adapters::watch_notes::WatchNotes;
    use crate::cli::args::Cli;

    /// One reading of HEAD decides the answer: once the folder read on it is attached,
    /// `HEAD` names that commit, though a commit is made meanwhile.
    #[test]
    fn head_is_the_commit_the_attached_folder_was_read_on() {
        let r = TestRepo::new();
        r.write("a.txt", "a\n");
        r.commit("one");
        let store = tempfile::tempdir().unwrap();
        let store = store.path().join("s.db");
        let (dir, store) = (r.path().to_str().unwrap(), store.to_str().unwrap());
        let cli = Cli::try_parse_from(["leyline", "-C", dir, "--store", store, "city"]).unwrap();
        let Ok(mut env) = Env::new(&cli.global_options()) else {
            panic!("no environment")
        };
        env.notes = NotesInForce::Watch(WatchNotes::default());
        let head = env.repo.resolve("HEAD").unwrap();
        let folder = Folder::read(
            &env.repo,
            &sorcerer_leyline_lang::CompiledIn,
            &head,
            &env.options,
        )
        .unwrap();
        env.attach(folder);
        r.write("a.txt", "b\n");
        r.commit("two");
        assert_ne!(env.repo.resolve("HEAD").unwrap(), head);
        assert!(env.resolve("HEAD").is_ok_and(|id| id == head));
    }
}
