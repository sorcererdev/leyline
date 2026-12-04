//! `montjoie diff`.

use std::cmp::Reverse;

use montjoie_deps::{Affected, Through, TreeDeps, Unavailable, through_dependency};
use montjoie_history::{ChangedDef, CommitId, SemanticDiff, semantic_diff};
use montjoie_store::EventKind;

use crate::deps::{
    DepsArgs, DepsFile, Without, human_line, language_half, languages_at, needed, ok_json, skipped,
    unavailable_json,
};
use crate::index::index_revs;
use crate::render::{
    AffectedJson, CauseJson, ChangedJson, DepLanguageJson, DepsHalfJson, DiffJson, MovedJson,
    ReorderedJson, ThroughJson, UnattributedJson, UpdatedJson, clean, json,
};
use crate::{Env, Failure};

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

/// `Changed through a dependency (N)`, a line per cause and one for the definitions
/// with none; with `all`, each one's definitions under it. Nothing when N is 0.
fn through_section(out: &mut String, t: &Through, all: bool) {
    if t.total == 0 {
        return;
    }
    out.push_str(&format!("Changed through a dependency ({})\n", t.total));
    for c in &t.causes {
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

/// The first line of a diff without the dependency half (`--no-deps`).
const WITHOUT_LINE: &str =
    "Without the dependency half (--no-deps): changes through a dependency are not looked for.\n";

/// The diff in text; `no_deps` begins it with [`WITHOUT_LINE`].
fn human(
    d: &SemanticDiff,
    all: bool,
    no_deps: bool,
    languages: &[DepLanguageJson],
    through: Option<&Through>,
) -> String {
    let bare = |list: &[String]| -> Vec<(String, Option<String>)> {
        list.iter().map(|a| (a.clone(), None)).collect()
    };
    let mut out = String::new();
    if no_deps {
        out.push_str(WITHOUT_LINE);
    }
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
    if let Some(t) = through {
        through_section(&mut out, t, all);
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
/// Without `args` (`--no-deps`), nothing is asked and the dependency file is not opened.
fn ends(
    env: &Env,
    (from, a): (&CommitId, &str),
    (to, b): (&CommitId, &str),
    d: &SemanticDiff,
    args: Option<&DepsArgs>,
) -> Result<Ends, Failure> {
    let at_from = languages_at(env, from)?;
    let at_to = languages_at(env, to)?;
    let mut languages = at_from.clone();
    languages.extend(&at_to);
    let Some(args) = args else {
        return Ok(languages
            .into_values()
            .map(|l| (l.name, Err(skipped(l))))
            .collect());
    };
    let mut deps = DepsFile::new(env);
    let renames = Some(&d.renames);
    let empty = |half: &TreeDeps| TreeDeps::empty(half.language, half.indexer.clone());
    languages
        .into_values()
        .map(|l| {
            let mut ask = |commit, revision| {
                let half = language_half(env, &mut deps, commit, l, args, renames, &[], None)?;
                needed(l.name, revision, Without::NoDeps, half)
            };
            let both = match (at_from.contains_key(l.name), at_to.contains_key(l.name)) {
                (true, true) => match ask(from, a)? {
                    Err(why) => Err(why),
                    Ok(at_from) => ask(to, b)?.map(|at_to| (at_from, at_to)),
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

/// The JSON entry of a language of the diff: `ok` with the second end's indexer and
/// totals when both ends have the half, else the status and reason of the first end
/// that has not.
fn diff_language_json(
    language: &str,
    both: &Result<(TreeDeps, TreeDeps), Unavailable>,
) -> DepLanguageJson {
    match both {
        Ok((_, at_to)) => ok_json(language, at_to),
        Err(why) => unavailable_json(language, why),
    }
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

fn through_json(t: Through) -> ThroughJson {
    ThroughJson {
        total: t.total,
        causes: t
            .causes
            .into_iter()
            .map(|c| CauseJson {
                cause: c.cause,
                affected: c.affected,
                direct: c.direct,
                definitions: c.definitions.into_iter().map(affected_json).collect(),
            })
            .collect(),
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

/// The diff from `a` to `b`: first the syntactic lists, then, unless `deps` is `None`
/// (`--no-deps`), the dependency half of both ends and what changed through a
/// dependency, an overlay that changes none of those lists. A half that is needed and
/// cannot be had fails the diff, which then writes nothing on stdout.
pub fn run(
    env: &Env,
    a: &str,
    b: &str,
    all: bool,
    as_json: bool,
    deps: Option<&DepsArgs>,
) -> Result<String, Failure> {
    let from = env.repo.resolve(a)?;
    let to = env.repo.resolve(b)?;
    let mut store = env.open_store()?;
    index_revs(env, &mut store, &[a.to_string(), b.to_string()])?;
    let d = semantic_diff(&env.repo, &mut store, &from, &to, &env.options)?;
    let ends = ends(env, (&from, a), (&to, b), &d, deps)?;
    let languages: Vec<DepLanguageJson> = ends
        .iter()
        .map(|(language, both)| diff_language_json(language, both))
        .collect();
    let through = through(&ends, &d);
    if !as_json {
        return Ok(human(&d, all, deps.is_none(), &languages, through.as_ref()));
    }
    Ok(json(&DiffJson {
        from: from.0.to_hex(),
        to: to.0.to_hex(),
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
        through_dependency: through.map(through_json),
    })?)
}
