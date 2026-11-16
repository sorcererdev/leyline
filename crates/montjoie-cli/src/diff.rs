//! `montjoie diff`.

use montjoie_history::{ChangedDef, SemanticDiff, semantic_diff};
use montjoie_store::EventKind;

use crate::index::index_revs;
use crate::render::{ChangedJson, DiffJson, MovedJson, clean, json};
use crate::{Env, Failure};

/// `  (guess 0.74)` for a guess, else nothing.
fn guess_suffix(guess: Option<f64>) -> String {
    guess.map_or(String::new(), |g| format!("  (guess {g:.2})"))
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
    if let Some(from) = &c.from {
        text.push_str(&format!(", was {from}"));
    }
    text.push_str(&guess_suffix(c.guess));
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
        .map(|a| (a.clone(), Some("members reordered".to_string())))
        .collect();
    section(&mut out, "Reordered", &reordered);
    let moved: Vec<_> = d
        .moved
        .iter()
        .map(|m| {
            let line = format!("{} -> {}{}", m.from, m.to, guess_suffix(m.guess));
            (line, None)
        })
        .collect();
    section(&mut out, "Moved or renamed, content identical", &moved);
    out.push_str(&format!(
        "References updated only: {}\n",
        d.references_updated.len()
    ));
    if all {
        for a in &d.references_updated {
            out.push_str(&format!("  {}\n", clean(a)));
        }
    }
    out.push_str(&format!(
        "Formatting, comments and docs only: {} files\n",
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
        reordered: d.reordered,
        moved: d
            .moved
            .into_iter()
            .map(|m| MovedJson {
                from: m.from,
                to: m.to,
                guess: m.guess,
            })
            .collect(),
        references_updated: d.references_updated,
        formatting_only_files: d.formatting_only_files,
        dependency_half: false,
    })?)
}
