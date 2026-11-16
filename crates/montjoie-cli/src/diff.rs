//! `montjoie diff`.

use montjoie_history::{ChangedDef, SemanticDiff, semantic_diff};
use montjoie_store::EventKind;

use crate::index::index_revs;
use crate::render::{ChangedJson, DiffJson, MovedJson, ReorderedJson, UpdatedJson, clean, json};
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

fn human(d: &SemanticDiff, all: bool) -> String {
    let bare = |list: &[String]| -> Vec<(String, Option<String>)> {
        list.iter().map(|a| (a.clone(), None)).collect()
    };
    let mut out = String::new();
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
    out.push_str("Not reported yet: changes through a dependency (part 3).\n");
    out
}

pub fn run(env: &Env, a: &str, b: &str, all: bool, as_json: bool) -> Result<String, Failure> {
    let from = env.repo.resolve(a)?;
    let to = env.repo.resolve(b)?;
    let mut store = env.open_store()?;
    index_revs(env, &mut store, &[a.to_string(), b.to_string()])?;
    let d = semantic_diff(&env.repo, &mut store, &from, &to, &env.options)?;
    if !as_json {
        return Ok(human(&d, all));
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
        dependency_half: false,
    })?)
}
