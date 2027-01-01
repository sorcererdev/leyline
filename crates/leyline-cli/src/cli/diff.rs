//! `leyline diff A [B]`: the definitions added, removed, changed, reordered and moved
//! between two revisions, and what changed through a dependency, as text or as JSON.

use sorcerer_leyline_deps::{Affected, Cause, Through};
use sorcerer_leyline_history::{ChangedDef, SemanticDiff};
use sorcerer_leyline_store::EventKind;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::{Env, GlobalOptions};
use crate::cli::deps_words::{half_json, human_line, note};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{
    AffectedJson, CauseJson, ChangedJson, DepLanguageJson, DepsHalfJson, DiffJson,
    FolderThroughJson, MovedJson, ReorderedJson, ThroughJson, ThroughKey, UnattributedJson,
    UpdatedJson, json,
};
use crate::domain::clean::clean;
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::file_not_covered::FileNotCovered;
use crate::domain::folder_keys::refuse_worktree;
use crate::domain::reports::diff::{Diffed, Ends, Half, NotAsked};
use crate::domain::revision::Revision;
use crate::domain::through_folder::FolderThrough;
use crate::error::Error;
use crate::usecases::diff::{self, Strict, diff};

/// `leyline diff A [B]`: opens the repository, refuses `WORKTREE` as `a`, resolves `a`
/// then `b` (at `WORKTREE` the folder read and said), opens the store, asks the use case
/// with the dependency half (none under `--no-deps`) and the working folder on the disk,
/// and gives the diff in `format`; with `all` (`--all`), the text lists every definition
/// it counts. A half that is needed and cannot be had fails, and nothing is written.
pub(crate) fn run(
    global: &GlobalOptions,
    a: &str,
    b: &str,
    all: bool,
    format: Format,
    deps: Option<&DepsArgs>,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let request = asked(&mut env, a, b, deps)?;
    let mut store = env.open_store()?;
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options, env.grammars);
    let diffed = diff(
        &mut env.reading(&mut store),
        &mut half.asking(),
        &folder,
        &request,
    )?;
    match format {
        Format::Text => Ok(text(&diffed, a, b, all)),
        Format::Json => json_answer(&env, diffed),
    }
}

/// What `diff A B` is asked: `WORKTREE` as `a` refused, then `a` resolved, then `b` (at
/// `WORKTREE`, the folder read and said); a half that cannot be had fails pointing at
/// `--no-deps`, and HEAD's at the folder lets the answer go on without it.
fn asked<'a>(
    env: &mut Env,
    a: &str,
    b: &str,
    deps: Option<&'a DepsArgs>,
) -> Result<diff::Request<'a>, Error> {
    refuse_worktree(a)?;
    let from = Revision {
        commit: env.resolve(a)?,
        typed: a.to_string(),
    };
    let to = Revision {
        commit: env.resolve(b)?,
        typed: b.to_string(),
    };
    Ok(diff::Request {
        from,
        to,
        deps,
        without: Without::NoDeps,
        strict: Strict::GoOn,
    })
}

/// The JSON entry of each language of a diff's dependency half, in name order: between
/// two commits, when both ends have the half, the second end's with the first end's
/// files not covered besides.
pub(crate) fn language_entries(half: &Half) -> Vec<DepLanguageJson> {
    half.languages()
        .into_iter()
        .map(|entry| {
            let json = half_json(entry.language, &entry.half);
            match entry.from {
                Some(at_from) => DepLanguageJson {
                    files_not_covered_from: Some(
                        at_from
                            .not_covered
                            .iter()
                            .map(FileNotCovered::from)
                            .collect(),
                    ),
                    ..json
                },
                None => json,
            }
        })
        .collect()
}

/// The diff in text, begun by its first line: [`WITHOUT_LINE`] under `--no-deps`, one of
/// the lines of the working folder when it is the second end, else the notes of the
/// files not covered at `a` and `b` (as typed), if any.
fn text(diffed: &Diffed, a: &str, b: &str, all: bool) -> String {
    let languages = language_entries(&diffed.half);
    let (first, overlay) = match &diffed.half {
        Half::NotAsked { why, .. } => {
            let first = match why {
                NotAsked::NoDeps => WITHOUT_LINE,
                NotAsked::NoDepsAtTheFolder => FOLDER_LINE,
                NotAsked::OnlyFromHead => ONLY_FROM_HEAD_LINE,
            };
            (first.to_string(), Overlay::Commit(None))
        }
        Half::Commits { ends, through } => (notes(ends, a, b), Overlay::Commit(through.as_ref())),
        Half::Folder(at) => {
            let first = match at.through {
                Some(_) => FOLLOWED_LINE,
                None => FOLDER_LINE,
            };
            let overlay = Overlay::Folder(at.through.as_ref(), &at.inputs_changed);
            (first.to_string(), overlay)
        }
    };
    human(&diffed.diff, all, &first, &languages, overlay)
}

/// The diff in JSON: the revisions as an answer names them, the lists, each language's
/// half, what changed through a dependency, and at the folder its keys and the files
/// shown to the indexer that differ from HEAD.
fn json_answer(env: &Env, diffed: Diffed) -> Result<String, Failure> {
    let languages = language_entries(&diffed.half);
    let (through, inputs_changed) = match diffed.half {
        Half::NotAsked { .. } => (None, None),
        Half::Commits { through, .. } => (through.map(through_json).map(ThroughKey::Commit), None),
        Half::Folder(at) => (
            at.through.map(folder_through_json).map(ThroughKey::Folder),
            Some(at.inputs_changed),
        ),
    };
    let d = diffed.diff;
    Ok(json(&DiffJson {
        from: env.shown(&diffed.from),
        to: env.shown(&diffed.to),
        added: d.added,
        removed: d.removed,
        changed: d
            .changed
            .into_iter()
            .map(|c| ChangedJson {
                address: c.address,
                from: c.from,
                kind: c.kind.as_str().to_string(),
                renaming: c.renaming.into_iter().map(|(x, y)| [x, y]).collect(),
                guess: c.guess,
            })
            .collect(),
        reordered: d
            .reordered
            .into_iter()
            .map(|r| ReorderedJson {
                address: r.address,
                from: r.from,
                guess: r.guess,
            })
            .collect(),
        moved: d
            .moved
            .into_iter()
            .map(|m| MovedJson {
                from: m.from,
                to: m.to,
                references_updated: m.references_updated,
                guess: m.guess,
            })
            .collect(),
        references_updated: d
            .references_updated
            .into_iter()
            .map(|u| UpdatedJson {
                address: u.address,
                guess: u.guess,
            })
            .collect(),
        formatting_only_files: d.formatting_only_files,
        dependency_half: DepsHalfJson { languages },
        through_dependency: through,
        folder: env.folder_keys(),
        inputs_changed,
    })?)
}

// ---- the text ----

/// `  (guess 0.74)` for a guess, else nothing.
fn guess_suffix(guess: Option<f64>) -> String {
    guess.map_or(String::new(), |g| format!("  (guess {g:.2})"))
}

/// `, was ADDRESS` when the definition was somewhere else, then the guess.
fn was(from: Option<&str>, guess: Option<f64>) -> String {
    let mut text = from.map_or(String::new(), |f| format!(", was {f}"));
    text.push_str(&guess_suffix(guess));
    text
}

/// What changed in a definition, as the second column of its line.
fn describe(c: &ChangedDef) -> String {
    let mut text = match c.kind {
        EventKind::IdentifiersChanged if !c.renaming.is_empty() => {
            let pairs: Vec<String> = c
                .renaming
                .iter()
                .map(|(old, new)| format!("{old} -> {new}"))
                .collect();
            format!("identifiers changed: {}", pairs.join(", "))
        }
        EventKind::IdentifiersChanged => "identifiers changed".to_string(),
        _ => "body changed".to_string(),
    };
    text.push_str(&was(c.from.as_deref(), c.guess));
    text
}

/// A section: its title and count, then one line per row, indented two spaces. A row's
/// second column, when it has one, starts two spaces after the section's widest
/// address. Nothing when there are no rows.
fn section(out: &mut String, title: &str, rows: &[(String, Option<String>)]) {
    if rows.is_empty() {
        return;
    }
    out.push_str(&format!("{title} ({})\n", rows.len()));
    let rows: Vec<(String, Option<String>)> = rows
        .iter()
        .map(|(a, second)| (clean(a), second.as_deref().map(clean)))
        .collect();
    let width = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
    for (address, second) in &rows {
        match second {
            Some(second) => out.push_str(&format!("  {address:<width$}  {second}\n")),
            None => out.push_str(&format!("  {address}\n")),
        }
    }
}

/// One affected definition's line under `--all`: its address, where it was, its guess,
/// and, when unattributed, whether a name of it resolved differently.
fn affected_line(out: &mut String, d: &Affected) {
    let mut line = format!("{}{}", d.address, was(d.from.as_deref(), d.guess));
    if d.resolves_differently {
        line.push_str("  (a name resolved differently)");
    }
    out.push_str(&format!("    {}\n", clean(&line)));
}

/// A line per cause; with `all`, each one's definitions under it.
fn cause_lines(out: &mut String, causes: &[Cause], all: bool) {
    for c in causes {
        let noun = match c.affected {
            1 => "definition",
            _ => "definitions",
        };
        out.push_str(&format!(
            "  because {} changed: {} {noun}, {} of them direct\n",
            clean(&c.cause),
            c.affected,
            c.direct
        ));
        if all {
            c.definitions.iter().for_each(|d| affected_line(out, d));
        }
    }
}

/// `Changed through a dependency (N)`, a line per cause and one for the definitions
/// with none; with `all`, each one's definitions under it. Nothing when N is 0.
fn through_section(out: &mut String, t: &Through, all: bool) {
    if t.total == 0 {
        return;
    }
    out.push_str(&format!("Changed through a dependency ({})\n", t.total));
    cause_lines(out, &t.causes, all);
    if !t.unattributed.is_empty() {
        let differently = t
            .unattributed
            .iter()
            .filter(|d| d.resolves_differently)
            .count();
        let of_them = match differently {
            0 => String::new(),
            n => format!(" ({n} of them have a name resolved differently at the two ends)"),
        };
        out.push_str(&format!(
            "  no changed definition found: {}{of_them}\n",
            t.unattributed.len()
        ));
        if all {
            t.unattributed.iter().for_each(|d| affected_line(out, d));
        }
    }
}

/// What the folder's edits reach, in the place of a commit's section: `Changed through a
/// dependency (N)`, a line per cause and one for what is reached only through the
/// definitions the answer cannot speak for, unless N is 0; then `Definitions this
/// answer cannot speak for: N`, unless there are none. With `all`, each line's
/// definitions under it.
fn folder_section(out: &mut String, t: &FolderThrough, all: bool) {
    if t.total > 0 {
        out.push_str(&format!("Changed through a dependency ({})\n", t.total));
        cause_lines(out, &t.causes, all);
        if !t.unattributed.is_empty() {
            out.push_str(&format!(
                "  through a definition this answer cannot speak for: {}\n",
                t.unattributed.len()
            ));
            if all {
                t.unattributed.iter().for_each(|d| affected_line(out, d));
            }
        }
    }
    if !t.cannot_speak_for.is_empty() {
        out.push_str(&format!(
            "Definitions this answer cannot speak for: {}\n",
            t.cannot_speak_for.len()
        ));
        if all {
            for address in &t.cannot_speak_for {
                out.push_str(&format!("  {}\n", clean(address)));
            }
        }
    }
}

/// `1 file shown to the indexer differs from HEAD: PATH`, or `N files ... differ ...`,
/// when some do.
fn inputs_line(out: &mut String, inputs_changed: &[String]) {
    let paths: Vec<String> = inputs_changed.iter().map(|p| clean(p)).collect();
    match paths.len() {
        0 => {}
        1 => out.push_str(&format!(
            "1 file shown to the indexer differs from HEAD: {}\n",
            paths[0]
        )),
        n => out.push_str(&format!(
            "{n} files shown to the indexer differ from HEAD: {}\n",
            paths.join(", ")
        )),
    }
}

/// What changed through a dependency, as the text of a diff gives it.
enum Overlay<'a> {
    /// Between two commits, or when the dependency half is not asked.
    Commit(Option<&'a Through>),
    /// From HEAD to the working folder, along HEAD's uses: what was found, when a table
    /// was had, and the files shown to the indexer that differ from HEAD.
    Folder(Option<&'a FolderThrough>, &'a [String]),
}

/// The first line of a diff without the dependency half (`--no-deps`).
const WITHOUT_LINE: &str =
    "Without the dependency half (--no-deps): changes through a dependency are not looked for.\n";

/// How the answer from HEAD to the working folder was made.
const USES_AT_HEAD: &str = "uses_at_head";

/// The first line of a diff that has the working folder as its second end, under
/// `--no-deps`, or from HEAD when no language's table at HEAD was had.
const FOLDER_LINE: &str =
    "Changes through a dependency are not looked for in the working folder.\n";

/// The first line of a diff from HEAD to the working folder when the uses of HEAD were
/// followed.
const FOLLOWED_LINE: &str = "Changes through a dependency are followed along the uses of HEAD: \
                             the working folder is not indexed.\n";

/// The first line of a diff from another revision than HEAD to the working folder, when
/// `--no-deps` was not given.
const ONLY_FROM_HEAD_LINE: &str =
    "Changes through a dependency are looked for in the working folder only from HEAD.\n";

/// The diff in text, begun by `first`: [`WITHOUT_LINE`] under `--no-deps`, one of the
/// lines of the working folder when it is the second end, else the notes of the files
/// not covered, if any.
fn human(
    d: &SemanticDiff,
    all: bool,
    first: &str,
    languages: &[DepLanguageJson],
    overlay: Overlay<'_>,
) -> String {
    let bare = |list: &[String]| -> Vec<(String, Option<String>)> {
        list.iter().map(|a| (a.clone(), None)).collect()
    };
    let mut out = first.to_string();
    section(&mut out, "Added", &bare(&d.added));
    section(&mut out, "Removed", &bare(&d.removed));
    let changed: Vec<_> = d
        .changed
        .iter()
        .map(|c| (c.address.clone(), Some(describe(c))))
        .collect();
    section(&mut out, "Changed", &changed);
    let reordered: Vec<_> = d
        .reordered
        .iter()
        .map(|r| {
            let text = format!("members reordered{}", was(r.from.as_deref(), r.guess));
            (r.address.clone(), Some(text))
        })
        .collect();
    section(&mut out, "Reordered", &reordered);
    match overlay {
        Overlay::Commit(Some(t)) => through_section(&mut out, t, all),
        Overlay::Folder(Some(t), _) => folder_section(&mut out, t, all),
        _ => {}
    }
    let moved: Vec<_> = d
        .moved
        .iter()
        .map(|m| {
            let flag = if m.references_updated {
                "  (references updated)"
            } else {
                ""
            };
            let line = format!("{} -> {}{flag}{}", m.from, m.to, guess_suffix(m.guess));
            (line, None)
        })
        .collect();
    section(&mut out, "Moved or renamed, content identical", &moved);
    out.push_str(&format!(
        "References updated only: {}\n",
        d.references_updated.len()
    ));
    // One that rests on a guess is always listed, with its score.
    for u in &d.references_updated {
        if all || u.guess.is_some() {
            let line = format!("{}{}", u.address, guess_suffix(u.guess));
            out.push_str(&format!("  {}\n", clean(&line)));
        }
    }
    let files = match d.formatting_only_files {
        1 => "file",
        _ => "files",
    };
    out.push_str(&format!(
        "Formatting, comments and docs only: {} {files}\n",
        d.formatting_only_files
    ));
    if let Overlay::Folder(_, inputs_changed) = overlay {
        inputs_line(&mut out, inputs_changed);
    }
    for entry in languages {
        out.push_str(&human_line(entry));
    }
    out
}

/// The notes that begin the text of a diff: for each language with the half at both
/// ends, one line for each end with files not covered, `a`'s first.
fn notes(ends: &Ends, a: &str, b: &str) -> String {
    ends.iter()
        .filter_map(|(_, both)| both.as_ref().ok())
        .flat_map(|(at_from, at_to)| [note(a, at_from), note(b, at_to)])
        .flatten()
        .collect()
}

// ---- the JSON ----

fn affected_json(a: Affected) -> AffectedJson {
    AffectedJson {
        address: a.address,
        from: a.from,
        direct: a.direct,
        guess: a.guess,
    }
}

fn cause_json(c: Cause) -> CauseJson {
    CauseJson {
        cause: c.cause,
        affected: c.affected,
        direct: c.direct,
        definitions: c.definitions.into_iter().map(affected_json).collect(),
    }
}

fn through_json(t: Through) -> ThroughJson {
    ThroughJson {
        total: t.total,
        causes: t.causes.into_iter().map(cause_json).collect(),
        unattributed: t
            .unattributed
            .into_iter()
            .map(|a| UnattributedJson {
                resolves_differently: a.resolves_differently,
                affected: affected_json(a),
            })
            .collect(),
    }
}

fn folder_through_json(t: FolderThrough) -> FolderThroughJson {
    FolderThroughJson {
        total: t.total,
        causes: t.causes.into_iter().map(cause_json).collect(),
        unattributed: t.unattributed.into_iter().map(affected_json).collect(),
        basis: USES_AT_HEAD,
        cannot_speak_for: t.cannot_speak_for,
    }
}
