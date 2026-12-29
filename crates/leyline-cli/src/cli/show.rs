//! `leyline show`: the definition a target names at a revision, its fields, what it uses
//! and what uses it from the dependency half of its language, and its normalised text,
//! as text or as JSON.

use sorcerer_leyline_deps::Unavailable;
use sorcerer_leyline_store::LineageId;

use crate::adapters::env::{Env, GlobalOptions};
use crate::cli::deps_words::{half_json, human_line, note};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{DefJson, DepLanguageJson, ShowJson, json, show_human};
use crate::domain::deps_request::DepsArgs;
use crate::domain::folder_keys::FolderKeys;
use crate::domain::reports::deps_half::HalfOf;
use crate::domain::reports::show::{ForDef, Shown};
use crate::error::Error;
use crate::usecases::show::{Request, show};

/// Opens the repository at the revision `at` (as typed) and the store, asks the use case
/// for the definition `target` names with the dependency half asked as `deps` says, and
/// gives it in `format`. The text begins with the note of the files the half does not
/// cover, when there are any, and ends with the language's `Dependencies:` line, as
/// `diff` writes it.
pub(crate) fn run(
    global: &GlobalOptions,
    target: &str,
    at: &str,
    deps: &DepsArgs,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = Request {
        commit,
        target: target.to_string(),
        deps: deps.clone(),
        revision: at.to_string(),
    };
    let shown = show(
        &mut env.reading(&mut store),
        &mut env.dependency_half().asking(),
        &request,
    )?;
    match format {
        Format::Text => Ok(text(at, &shown)),
        Format::Json => Ok(json_answer(env.folder_keys(), &shown)?),
    }
}

// ---- the answer's text ----

/// The reason given for [`ForDef::NotAsked`].
const NOT_ASKED: &str = "not asked for the working folder: ask users and uses";

/// The reason given for [`ForDef::NotHeld`].
const NOT_HELD: &str = "the definition is not in the dependency half of its commit";

/// The note of the files not covered, the fields, what the definition uses and what uses
/// it (or the line said instead), the normalised text, and the `Dependencies:` line.
fn text(revision: &str, shown: &Shown) -> String {
    let def = DefJson::new(&shown.definition);
    let lineage = shown.lineage.as_ref().map(LineageId::to_hex);
    let line = line(&shown.for_def);
    let mut out = match &shown.for_def {
        ForDef::Has { half, .. } => note(revision, half).unwrap_or_default(),
        _ => String::new(),
    };
    out += &show_human(
        &def,
        &shown.normalized,
        lineage.as_deref(),
        shown.for_def.refs().ok_or(line.as_str()),
    );
    out.push_str(&human_line(&entry(shown.language, &shown.for_def)));
    out
}

/// The definition's fields, its normalised text, its lineage, what the half says of it
/// (null when the half does not have it), the language's entry, and `folder`, the keys
/// of the working folder at `WORKTREE` (`None` at a commit).
fn json_answer(folder: Option<FolderKeys>, shown: &Shown) -> Result<String, Error> {
    let refs = shown.for_def.refs();
    json(&ShowJson {
        def: DefJson::new(&shown.definition),
        normalized: shown.normalized.clone(),
        lineage: shown.lineage.as_ref().map(LineageId::to_hex),
        covered: refs.map(|r| r.covered),
        meaning: refs.map(|r| r.meaning.clone()),
        uses: refs.map(|r| r.uses.clone()),
        uses_outside: refs.map(|r| r.uses_outside.clone()),
        used_by: refs.map(|r| r.used_by.clone()),
        names: refs.map(|r| r.names),
        unresolved: refs.map(|r| r.unresolved),
        distrusted: refs.map(|r| r.distrusted),
        recovered: refs.map(|r| r.recovered),
        dependency_half: entry(shown.language, &shown.for_def),
        folder,
    })
}

/// The language's JSON entry: `unavailable` with [`NOT_HELD`] when the half does not hold
/// the definition, and with [`NOT_ASKED`] at the working folder.
fn entry(language: &str, for_def: &ForDef) -> DepLanguageJson {
    let half = match for_def {
        ForDef::Has { half, .. } => HalfOf::Had(half),
        ForDef::Without(why) => HalfOf::NotHad(why),
        ForDef::NotHeld => HalfOf::NotHadFor(NOT_HELD),
        ForDef::NotAsked => HalfOf::NotHadFor(NOT_ASKED),
    };
    half_json(language, &half)
}

/// The line said instead of what the definition uses, when it is not had.
fn line(for_def: &ForDef) -> String {
    match for_def {
        ForDef::Has { .. } => String::new(),
        ForDef::Without(why @ Unavailable::NotStored) => format!(
            "{}; run leyline show --deps, or leyline index --deps REV",
            why.reason()
        ),
        ForDef::Without(why) => why.reason(),
        ForDef::NotHeld => NOT_HELD.to_string(),
        ForDef::NotAsked => NOT_ASKED.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::{IndexerId, TreeDeps};

    use crate::domain::deps_request::Without;
    use crate::usecases::deps_half::needed;

    /// A half that was had and holds no definition: from the binary this cannot be
    /// reached (the half holds every definition of its language's files), so the
    /// classification is checked here.
    #[test]
    fn show_deps_for_a_definition_outside_the_half_succeeds() {
        let indexer = IndexerId {
            name: "scip-x".to_string(),
            version: "1.0".to_string(),
            mode: "isolated".to_string(),
        };
        let had = Ok(TreeDeps::empty("lang", indexer));
        // Needed (`--deps`), a half that was had is never a failure.
        let half = match needed("lang", "HEAD", Without::LeaveOutDeps, had) {
            Ok(half) => half,
            Err(e) => panic!("a failure: {e:?}"),
        };
        let for_def = ForDef::of(half, "a.x:f", "a.x");
        assert!(matches!(for_def, ForDef::NotHeld));
        let entry = entry("lang", &for_def);
        assert_eq!(entry.status, "unavailable");
        assert_eq!(entry.reason.as_deref(), Some(NOT_HELD));
        assert_eq!(entry.indexer, None);
        assert_eq!(line(&for_def), NOT_HELD);
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang: the definition is not in the dependency half of its commit.\n"
        );
    }
}
