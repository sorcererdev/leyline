//! `leyline diff`.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use sorcerer_leyline_deps::{
    Affected, Cause, Through, TreeDeps, Unavailable, config_of, through_dependency,
};
use sorcerer_leyline_history::{ChangedDef, CommitId, SemanticDiff, semantic_diff};
use sorcerer_leyline_lang::{Language, Renames};
use sorcerer_leyline_store::{EventKind, SqliteStore};

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::DependencyHalf;
use crate::adapters::env::Env;
use crate::cli::deps_words::{half_json, human_line, note, ok_json, unavailable_json};
use crate::cli::failure::Failure;
use crate::cli::render::{
    AffectedJson, CauseJson, ChangedJson, DepLanguageJson, DepsHalfJson, DiffJson,
    FolderThroughJson, MovedJson, ReorderedJson, ThroughJson, ThroughKey, UnattributedJson,
    UpdatedJson, clean, json,
};
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::file_not_covered::FileNotCovered;
use crate::domain::reports::deps_half::skipped;
use crate::domain::reports::diff::AtFolder;
use crate::domain::through_folder::FolderThrough;
use crate::ports::notes::RunReason;
use crate::usecases::deps_half::{HalfAsked, cannot_be_had, language_half, languages_at, needed};
use crate::usecases::index_history::index_revs;
use crate::usecases::through_folder::{self, diff_at_folder};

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

/// Why the dependency half is skipped in a diff from another revision than HEAD to the
/// working folder, when `--no-deps` was not given.
const ONLY_FROM_HEAD: &str = "looked for in the working folder only from HEAD";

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

/// Per language, in name order: its dependency half at both ends of a diff, or why one
/// end has none.
type Ends = Vec<(&'static str, Result<(TreeDeps, TreeDeps), Unavailable>)>;

/// The dependency half of both ends, for each language with a file at either end: both
/// halves, or why one is missing, `from`'s first. Both ends are asked with the diff's
/// renames. When `from` has no half, `to` is not asked. An end with no file of the
/// language is not asked either: it is an empty half, with the other end's indexer.
/// The half is needed: the first end, in that order, whose half cannot be had fails the
/// command, naming its revision as written (`a` or `b`), and nothing more is asked.
/// When both ends have a file of the language, they are then brought to leave out the
/// same files ([`even`]). Without `args` (`--no-deps`), nothing is asked and the
/// dependency file is not opened.
fn ends(
    env: &Env,
    (from, a): (&CommitId, &str),
    (to, b): (&CommitId, &str),
    d: &SemanticDiff,
    args: Option<&DepsArgs>,
    without: Without,
) -> Result<Ends, Failure> {
    let at_from = languages_at(&env.view(), from)?;
    let at_to = languages_at(&env.view(), to)?;
    let mut languages = at_from.clone();
    languages.extend(&at_to);
    let Some(args) = args else {
        return Ok(languages
            .into_values()
            .map(|l| (l.name, Err(skipped(l))))
            .collect());
    };
    let mut deps = env.dependency_half();
    let renames = Some(&d.renames);
    let empty = |half: &TreeDeps| TreeDeps::empty(half.language, half.indexer.clone());
    languages
        .into_values()
        .map(|l| {
            let mut ask = |commit, revision| {
                let half = language_half(
                    &env.view(),
                    &mut deps.asking(),
                    HalfAsked {
                        commit,
                        language: l,
                        args,
                        renames,
                        leave_out: &[],
                        reason: RunReason::Asked,
                    },
                )?;
                needed(l.name, revision, without, half)
            };
            let both = match (at_from.contains_key(l.name), at_to.contains_key(l.name)) {
                (true, true) => match ask(from, a)? {
                    Err(why) => Err(why),
                    Ok(at_from) => match ask(to, b)? {
                        Err(why) => Err(why),
                        Ok(at_to) => {
                            let ends = [(from, a, at_from), (to, b, at_to)];
                            Ok(even(env, &mut deps, l, args, renames, ends, without)?)
                        }
                    },
                },
                (true, false) => ask(from, a)?.map(|at_from| {
                    let at_to = empty(&at_from);
                    (at_from, at_to)
                }),
                (false, _) => ask(to, b)?.map(|at_to| (empty(&at_to), at_to)),
            };
            Ok((l.name, both))
        })
        .collect()
}

/// The why of a file a `diff` leaves out of one end because it is not covered at the
/// other (indexer-failures design, 6.5).
const TO_MATCH: &str = "left out to match the other revision";

/// How many times `diff` asks an end again to leave out the files of [`uneven`].
const ASKED_AGAIN: usize = 2;

/// The files `covers` holds and covers that `other` lists as not covered: those to ask
/// `covers`'s end again to leave out. A file `covers` does not hold is never one.
fn uneven(covers: &TreeDeps, other: &TreeDeps) -> BTreeSet<String> {
    let held: BTreeSet<&str> = covers.files.iter().map(|(path, _)| path.as_str()).collect();
    let not_covered: BTreeSet<&str> = covers.not_covered.iter().map(|f| f.path.as_str()).collect();
    other
        .not_covered
        .iter()
        .map(|f| f.path.as_str())
        .filter(|path| held.contains(path) && !not_covered.contains(path))
        .map(str::to_string)
        .collect()
}

/// The two halves of `language`, `from`'s and `to`'s, each given with its commit and
/// its revision as written, brought to leave out the same files (indexer-failures
/// design, 6.5). While a file is [`uneven`], each end in turn that covers some, as the
/// halves are when its turn comes, is asked again with them left out too, besides those
/// it was last asked to leave out, each with the why [`TO_MATCH`], a line on stderr
/// saying so before the indexer runs. An end is asked again at most [`ASKED_AGAIN`]
/// times. When a file is still uneven and no end can be asked again, the command fails,
/// naming the files not covered at either end; when an ask fails for any reason but the
/// engine's own (the dependency file, the dependency directory, which fail as they would
/// for the first ask), likewise, with that ask's reason.
fn even(
    env: &Env,
    deps: &mut DependencyHalf,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
    ends: [(&CommitId, &str, TreeDeps); 2],
    without: Without,
) -> Result<(TreeDeps, TreeDeps), Failure> {
    if config_of(language).is_none() {
        let [(_, _, at_from), (_, _, at_to)] = ends;
        return Ok((at_from, at_to));
    }
    let revisions = [ends[0].1, ends[1].1];
    let mut halves = ends.map(|(commit, _, half)| (commit, half));
    let mut leave_out: [Vec<(String, String)>; 2] = [Vec::new(), Vec::new()];
    let mut asked = [0; 2];
    loop {
        let mut any_uneven = false;
        let mut asked_now = false;
        for end in 0..2 {
            // After the other end's ask of this round, if there was one.
            let uneven = uneven(&halves[end].1, &halves[1 - end].1);
            if uneven.is_empty() {
                continue;
            }
            any_uneven = true;
            if asked[end] == ASKED_AGAIN {
                continue;
            }
            asked[end] += 1;
            asked_now = true;
            leave_out[end].extend(
                uneven
                    .iter()
                    .map(|path| (path.clone(), TO_MATCH.to_string())),
            );
            let (commit, half) = &mut halves[end];
            let reason = RunReason::ToMatch {
                without: &uneven,
                other_end: revisions[1 - end],
            };
            let again = language_half(
                &env.view(),
                &mut deps.asking(),
                HalfAsked {
                    commit,
                    language,
                    args,
                    renames,
                    leave_out: &leave_out[end],
                    reason,
                },
            )?;
            match again {
                Ok(again) => *half = again,
                Err(why @ (Unavailable::Local { .. } | Unavailable::Store { .. })) => {
                    return Err(cannot_be_had(language.name, revisions[end], &why, without).into());
                }
                Err(why) => return Err(never_even(language, revisions, &halves, Some(&why))),
            }
        }
        if !any_uneven {
            let [(_, at_from), (_, at_to)] = halves;
            return Ok((at_from, at_to));
        }
        if !asked_now {
            return Err(never_even(language, revisions, &halves, None));
        }
    }
}

/// The failure of a `diff` whose two ends cannot be brought to leave out the same files
/// of `language`: the revisions as written, then the files not covered at either half,
/// then, when it was an ask that failed, `why` it did.
fn never_even(
    language: &Language,
    [a, b]: [&str; 2],
    halves: &[(&CommitId, TreeDeps); 2],
    why: Option<&Unavailable>,
) -> Failure {
    let paths: BTreeSet<&str> = halves
        .iter()
        .flat_map(|(_, half)| half.not_covered.iter().map(|f| f.path.as_str()))
        .collect();
    let paths: Vec<String> = paths.into_iter().map(clean).collect();
    let reason = why.map_or(String::new(), |why| format!(": {}", clean(&why.reason())));
    Failure {
        code: 1,
        message: format!(
            "leyline: the dependency half cannot be had for {} at {} and {}: the two \
             revisions cannot be brought to leave out the same files ({}){reason}.\n\
             Add them to .leyline/ignore, or pass --no-deps to compare without it.",
            clean(language.name),
            clean(a),
            clean(b),
            paths.join(", "),
        ),
    }
}

/// The JSON entry of a language of the diff: `ok` with the second end's indexer and
/// totals when both ends have the half, and the files not covered at the first end
/// besides, else the status and reason of the first end that has not.
fn diff_language_json(
    language: &str,
    both: &Result<(TreeDeps, TreeDeps), Unavailable>,
) -> DepLanguageJson {
    match both {
        Ok((at_from, at_to)) => DepLanguageJson {
            files_not_covered_from: Some(
                at_from
                    .not_covered
                    .iter()
                    .map(FileNotCovered::from)
                    .collect(),
            ),
            ..ok_json(language, at_to)
        },
        Err(why) => unavailable_json(language, why),
    }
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

/// What changed through a dependency in every language with the half at both ends,
/// as one list: causes by definitions affected, most first, then by address; the
/// definitions with no cause by address. `None` when no language has the half.
fn through(ends: &Ends, d: &SemanticDiff) -> Option<Through> {
    let mut merged: Option<Through> = None;
    for (_, both) in ends {
        let Ok((at_from, at_to)) = both else {
            continue;
        };
        let t = through_dependency(at_from, at_to, d);
        let m = merged.get_or_insert_with(|| Through {
            total: 0,
            causes: Vec::new(),
            unattributed: Vec::new(),
        });
        m.total += t.total;
        m.causes.extend(t.causes);
        m.unattributed.extend(t.unattributed);
    }
    if let Some(m) = &mut merged {
        m.causes
            .sort_by(|x, y| (Reverse(x.affected), &x.cause).cmp(&(Reverse(y.affected), &y.cause)));
        m.unattributed.sort_by(|x, y| x.address.cmp(&y.address));
    }
    merged
}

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

/// The JSON entry of each language of a diff from HEAD to the working folder.
pub(crate) fn folder_languages(at: &AtFolder) -> Vec<DepLanguageJson> {
    at.languages
        .iter()
        .map(|(language, at_head)| half_json(language, &at_head.half()))
        .collect()
}

/// What a diff found about the dependency half, before it is written.
pub(crate) enum Found {
    /// Between two commits; or to the folder when the half is not asked there.
    Commit {
        languages: Vec<DepLanguageJson>,
        through: Option<Through>,
        /// The first lines of the text.
        first: String,
    },
    /// From HEAD to the working folder, along HEAD's uses.
    Folder(AtFolder),
}

/// The dependency half of the diff from `a` to `b`, `d`, and what changed through a
/// dependency, unless `deps` is `None` (`--no-deps`). A half that is needed and cannot
/// be had fails, as `without` says. From HEAD to the working folder, what the folder's
/// edits reach is followed along HEAD's uses ([`diff_at_folder`]), and `strict` says what
/// happens when HEAD's half cannot be had: false, the answer goes on without it; true,
/// the command fails as it does between two commits. To the folder from another
/// revision, the half is not asked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn found(
    env: &Env,
    store: &SqliteStore,
    (from, a): (&CommitId, &str),
    (to, b): (&CommitId, &str),
    d: &SemanticDiff,
    deps: Option<&DepsArgs>,
    without: Without,
    strict: bool,
) -> Result<Found, Failure> {
    let base = env.repo.folder().map(|f| f.base.clone());
    let at_folder = base.is_some();
    // From HEAD to the working folder, HEAD's uses are followed.
    if let Some(args) = deps
        && base.as_ref() == Some(from)
    {
        let mut half = env.dependency_half();
        let disk = DiskFolder::new(&env.repo, &env.options);
        let asked = through_folder::Request {
            base: from,
            folder: to,
            diff: d,
            args,
            needed: strict.then_some(without),
        };
        return Ok(Found::Folder(diff_at_folder(
            &env.view(),
            &mut half.asking(),
            store,
            &disk,
            &asked,
        )?));
    }
    // Otherwise the dependency half is not asked of the folder, whose first revision is
    // not HEAD or which was given `--no-deps`: it answers as `--no-deps`, with its reason
    // unless `--no-deps` was given.
    let not_asked_here = at_folder && deps.is_some();
    let deps = if at_folder { None } else { deps };
    let ends = ends(env, (from, a), (to, b), d, deps, without)?;
    let mut languages: Vec<DepLanguageJson> = ends
        .iter()
        .map(|(language, both)| diff_language_json(language, both))
        .collect();
    if not_asked_here {
        for entry in languages.iter_mut().filter(|e| e.status == "skipped") {
            entry.reason = Some(ONLY_FROM_HEAD.to_string());
        }
    }
    let through = through(&ends, d);
    let first = match deps {
        None if not_asked_here => ONLY_FROM_HEAD_LINE.to_string(),
        None if at_folder => FOLDER_LINE.to_string(),
        None => WITHOUT_LINE.to_string(),
        Some(_) => notes(&ends, a, b),
    };
    Ok(Found::Commit {
        languages,
        through,
        first,
    })
}

/// The diff from `a` to `b`: first the syntactic lists, then, unless `deps` is `None`
/// (`--no-deps`), the dependency half of both ends and what changed through a
/// dependency ([`found`]), an overlay that changes none of those lists. A half that is
/// needed and cannot be had fails the diff, which then writes nothing on stdout.
pub fn run(
    env: &mut Env,
    a: &str,
    b: &str,
    all: bool,
    as_json: bool,
    deps: Option<&DepsArgs>,
) -> Result<String, Failure> {
    Env::refuse_worktree(a)?;
    let from = env.resolve(a)?;
    let to = env.resolve(b)?;
    let env = &*env;
    let mut store = env.open_store()?;
    index_revs(&mut env.reading(&mut store), &[from.clone(), to.clone()])?;
    let d = semantic_diff(&env.repo, &mut store, &from, &to, &env.options)?;
    let found = found(
        env,
        &store,
        (&from, a),
        (&to, b),
        &d,
        deps,
        Without::NoDeps,
        false,
    )?;
    let (languages, through, inputs_changed) = match found {
        Found::Folder(found) => {
            if !as_json {
                let first = match found.through {
                    Some(_) => FOLLOWED_LINE,
                    None => FOLDER_LINE,
                };
                let overlay = Overlay::Folder(found.through.as_ref(), &found.inputs_changed);
                return Ok(human(&d, all, first, &folder_languages(&found), overlay));
            }
            let languages = folder_languages(&found);
            let through = found.through.map(folder_through_json);
            let inputs = Some(found.inputs_changed);
            (languages, through.map(ThroughKey::Folder), inputs)
        }
        Found::Commit {
            languages,
            through,
            first,
        } => {
            if !as_json {
                let overlay = Overlay::Commit(through.as_ref());
                return Ok(human(&d, all, &first, &languages, overlay));
            }
            (
                languages,
                through.map(through_json).map(ThroughKey::Commit),
                None,
            )
        }
    };
    Ok(json(&DiffJson {
        from: env.shown(&from),
        to: env.shown(&to),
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
