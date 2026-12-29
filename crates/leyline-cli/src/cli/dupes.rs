//! `leyline dupes`: families of copies at a revision, at four levels (design 6.7), as two
//! sections of text or as JSON.

use sorcerer_leyline_dupes::domain::def::Level;
use sorcerer_leyline_dupes::domain::report::{Family, Member, Section};

use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::typed_path::repo_path;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{
    DupeDefJson, DupeExactJson, DupeFamilyJson, DupeSectionJson, DupesJson, json,
};
use crate::domain::clean::clean;
use crate::domain::paths::PathAsked;
use crate::domain::reports::dupes::Dupes;
use crate::error::Error;
use crate::usecases::dupes::{DataLanguages, Request, WholeSizes, dupes};

/// `--level`: the loosest level reported.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub(crate) enum LevelArg {
    Identical,
    Names,
    Values,
    Alike,
}

impl From<LevelArg> for Level {
    fn from(l: LevelArg) -> Level {
        match l {
            LevelArg::Identical => Level::Identical,
            LevelArg::Names => Level::Names,
            LevelArg::Values => Level::Values,
            LevelArg::Alike => Level::Alike,
        }
    }
}

/// `--data`: whether the files of data and prose languages are reported.
pub(crate) fn data_languages(data: bool) -> DataLanguages {
    if data {
        DataLanguages::Reported
    } else {
        DataLanguages::LeftOut
    }
}

/// Opens the repository, makes `path` (as typed) a path from its root before anything
/// else (a PATH outside it fails first), resolves the revision `at` and opens the store,
/// asks the use case for the families at `level` and loosest, with the files of data
/// languages as `data` says, and gives them in `format`: two sections of text, or JSON
/// with each definition's whole size, which only the JSON asks for.
pub(crate) fn run(
    global: &GlobalOptions,
    path: Option<&str>,
    at: &str,
    level: LevelArg,
    data: DataLanguages,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let under = path.map(|typed| path_asked(&env, typed)).transpose()?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = Request {
        commit,
        under,
        level: level.into(),
        data,
        sizes: match format {
            Format::Text => WholeSizes::NotWanted,
            Format::Json => WholeSizes::Wanted,
        },
    };
    let report = dupes(&mut env.reading(&mut store), &request)?;
    match format {
        Format::Text => Ok(text(&report)),
        Format::Json => Ok(json_answer(&env, &report)?),
    }
}

/// `typed`, and the same made a path from the repository's root.
fn path_asked(env: &Env, typed: &str) -> Result<PathAsked, Failure> {
    Ok(PathAsked {
        typed: typed.to_string(),
        from_root: repo_path(env, typed)?,
    })
}

// ---- the answer's text ----

/// `Outside tests:` and its families, then `Tests:` and its families.
fn text(report: &Dupes) -> String {
    let mut out = String::new();
    write_section(&mut out, "Outside tests", &report.code, report);
    write_section(&mut out, "Tests", &report.tests, report);
    out
}

/// A heading and its families.
fn write_section(out: &mut String, heading: &str, s: &Section, report: &Dupes) {
    out.push_str(&format!(
        "{heading}: {}, {}, {} repeated\n",
        count(s.families.len() as u64, "family", "families"),
        count(s.definitions as u64, "definition", "definitions"),
        count(s.lines_repeated, "line", "lines"),
    ));
    for f in &s.families {
        write_family(out, f, report);
    }
}

/// A family's line and its members: in an alike family, each exact set of two or more
/// first, under its level and one step further in, then the others.
fn write_family(out: &mut String, f: &Family, report: &Dupes) {
    let defs = &report.definitions;
    let level = match f.likeness {
        Some(likeness) if f.level == Level::Alike => alike_label(likeness),
        _ => label(f.level).to_string(),
    };
    let lines: Vec<u64> = f
        .members
        .iter()
        .map(|m| u64::from(defs[m.def].lines))
        .collect();
    let min = lines.iter().copied().min().unwrap_or(0);
    let max = lines.iter().copied().max().unwrap_or(0);
    let lines = if min == max {
        count(min, "line", "lines")
    } else {
        format!("{} to {} lines", thousands(min), thousands(max))
    };
    out.push_str(&format!(
        "{level}: {} copies, {lines}, {} repeated\n",
        thousands(f.members.len() as u64),
        thousands(f.lines_repeated),
    ));
    let address = |m: &Member| clean(&defs[m.def].address);
    // Sets are numbered in the order of their first members.
    let mut sets: Vec<(u32, Level)> = f.members.iter().filter_map(|m| m.exact).collect();
    sets.sort_unstable();
    sets.dedup();
    for set in sets {
        out.push_str(&format!("  {}:\n", label(set.1)));
        for m in f.members.iter().filter(|m| m.exact == Some(set)) {
            out.push_str(&format!("    {}\n", address(m)));
        }
    }
    for m in f.members.iter().filter(|m| m.exact.is_none()) {
        out.push_str(&format!("  {}\n", address(m)));
    }
}

/// An exact level as the report says it.
fn label(level: Level) -> &'static str {
    match level {
        Level::Identical => "identical",
        Level::Names => "same but for names",
        Level::Values | Level::Alike => "same but for names and values",
    }
}

/// An alike family's likeness as the report says it: rounded down, so that "or more"
/// holds, and exactly 100 without it (design 13, item 6).
fn alike_label(likeness: f64) -> String {
    if likeness >= 1.0 {
        return "alike, 100%".to_string();
    }
    format!("alike, {}% or more", (likeness * 100.0).floor() as u64)
}

/// `1 line` or `1,204 lines`.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// `n` with `,` between groups of three digits.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---- the answer's JSON ----

/// The commit as answers name it, the two sections with each member's address, lines,
/// whole size and exact set, and the keys of the working folder at `WORKTREE`.
fn json_answer(env: &Env, report: &Dupes) -> Result<String, Error> {
    let whole = report
        .whole_sizes
        .as_deref()
        .expect("the JSON asks for the whole sizes");
    json(&DupesJson {
        commit: env.shown(&report.commit),
        code: section_json(&report.code, report, whole),
        tests: section_json(&report.tests, report, whole),
        folder: env.folder_keys(),
    })
}

/// A section's families, its members and its lines repeated.
fn section_json(s: &Section, report: &Dupes, whole: &[u64]) -> DupeSectionJson {
    let defs = &report.definitions;
    DupeSectionJson {
        families: s
            .families
            .iter()
            .map(|f| DupeFamilyJson {
                level: key(f.level),
                likeness: f.likeness,
                lines_repeated: f.lines_repeated,
                definitions: f
                    .members
                    .iter()
                    .map(|m| DupeDefJson {
                        address: defs[m.def].address.clone(),
                        lines: defs[m.def].lines,
                        size: whole[m.def],
                        exact: m.exact.map(|(set, level)| DupeExactJson {
                            set,
                            level: key(level),
                        }),
                    })
                    .collect(),
            })
            .collect(),
        definitions: s.definitions,
        lines_repeated: s.lines_repeated,
    }
}

/// A level as the JSON names it.
fn key(level: Level) -> &'static str {
    match level {
        Level::Identical => "identical",
        Level::Names => "names",
        Level::Values => "values",
        Level::Alike => "alike",
    }
}

#[cfg(test)]
mod tests {
    use super::{alike_label, thousands};

    #[test]
    fn the_alike_label() {
        assert_eq!(alike_label(0.6), "alike, 60% or more");
        assert_eq!(alike_label(0.9375), "alike, 93% or more");
        assert_eq!(alike_label(0.999), "alike, 99% or more");
        // Exactly 1, and only then, without "or more".
        assert_eq!(alike_label(1.0), "alike, 100%");
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1_204), "1,204");
        assert_eq!(thousands(12_345_678), "12,345,678");
    }
}
