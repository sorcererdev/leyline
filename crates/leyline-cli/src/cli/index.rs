//! `leyline index`: indexes the history of the revisions named, and with `--deps` asks the
//! dependency half of each; the text says the halves, the JSON the history and them.

use sorcerer_leyline_deps::{TreeDeps, Unavailable};

use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::typed_revision::EnvTypedRevisions;
use crate::cli::deps_words::{half_json, human_line, note};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{DepLanguageJson, IndexDepsJson, IndexJson, json};
use crate::domain::clean::clean;
use crate::domain::deps_request::DepsArgs;
use crate::domain::folder_keys::refuse_worktree;
use crate::domain::reports::deps_half::HalfOf;
use crate::domain::reports::index::{Indexed, RevisionHalves};
use crate::error::Error;
use crate::usecases::index::{Request, Retry, index};

/// Refuses `WORKTREE` among `revs` (`HEAD` when none), resolves each, opens the store,
/// asks the use case to index their history and, with `deps` (`--deps`), their halves,
/// forgetting the failures remembered first when `retry` (`--retry`), and gives what it
/// did in `format`.
pub(crate) fn run(
    global: &GlobalOptions,
    revs: &[String],
    deps: Option<&DepsArgs>,
    retry: bool,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let revisions = if revs.is_empty() {
        vec!["HEAD".to_string()]
    } else {
        revs.to_vec()
    };
    for revision in &revisions {
        refuse_worktree(revision)?;
    }
    let tips = revisions
        .iter()
        .map(|r| env.resolve(r))
        .collect::<Result<Vec<_>, _>>()?;
    let mut store = env.open_store()?;
    let request = Request {
        tips,
        revisions,
        deps: deps.cloned(),
        retry: if retry {
            Retry::ForgetFailures
        } else {
            Retry::KeepFailures
        },
    };
    let indexed = index(
        &mut env.reading(&mut store),
        &mut env.dependency_half().asking(),
        &EnvTypedRevisions::new(&env),
        &request,
    )?;
    match format {
        Format::Text => Ok(text(&indexed)),
        Format::Json => Ok(json_answer(&indexed)?),
    }
}

// ---- the answer's text ----

/// For each revision whose half was asked: the notes of the files its halves do not
/// cover, then one `Dependencies:` line a language, after the revision as typed. Nothing
/// without `--deps`.
fn text(indexed: &Indexed) -> String {
    let mut out = String::new();
    for revision in indexed.halves.iter().flatten() {
        out.push_str(&notes(revision));
        for (language, half) in &revision.languages {
            out.push_str(&format!(
                "{}: {}",
                clean(&revision.revision),
                human_line(&entry(language, half))
            ));
        }
    }
    out
}

/// The notes of the files the halves of `revision` do not cover, in language order.
fn notes(revision: &RevisionHalves) -> String {
    revision
        .languages
        .iter()
        .filter_map(|(_, half)| note(&revision.revision, half.as_ref().ok()?))
        .collect()
}

/// The history's counts and, with `--deps`, each revision's commit and its languages'
/// entries.
fn json_answer(indexed: &Indexed) -> Result<String, Error> {
    let history = &indexed.history;
    json(&IndexJson {
        commits: history.commits,
        processed: history.processed,
        already_done: history.already_done,
        events: history.events,
        shallow: history.shallow,
        dependency_half: indexed.halves.as_ref().map(|halves| {
            halves
                .iter()
                .map(|revision| IndexDepsJson {
                    commit: revision.commit.0.to_hex(),
                    languages: revision
                        .languages
                        .iter()
                        .map(|(language, half)| entry(language, half))
                        .collect(),
                })
                .collect()
        }),
    })
}

/// The JSON entry of one language's half, or of why it has none.
fn entry(language: &str, half: &Result<TreeDeps, Unavailable>) -> DepLanguageJson {
    let half = match half {
        Ok(deps) => HalfOf::Had(deps),
        Err(why) => HalfOf::NotHad(why),
    };
    half_json(language, &half)
}
