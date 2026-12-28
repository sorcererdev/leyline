//! `leyline dupes`: families of copies at a revision, at four levels (design 6.7).

use sorcerer_leyline_dupes::{
    ALIKE_RUN, Def, Family, GatherError, Level, Member, Params, Section, definitions, report,
    whole_sizes,
};
use sorcerer_leyline_history::Error;
use sorcerer_leyline_history::params::DUPES_MIN_SIZE;
use sorcerer_leyline_lang::for_path;

use crate::adapters::env::Env;
use crate::adapters::typed_path::repo_path;
use crate::cli::failure::Failure;
use crate::cli::render::{
    DupeDefJson, DupeExactJson, DupeFamilyJson, DupeSectionJson, DupesJson, clean, json,
};
use crate::domain::paths::within;
use crate::ports::notes::Notes;
use crate::usecases::index_history::index_revs;

/// `--level`: the loosest level reported.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum LevelArg {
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

/// A level as the JSON names it.
fn key(level: Level) -> &'static str {
    match level {
        Level::Identical => "identical",
        Level::Names => "names",
        Level::Values => "values",
        Level::Alike => "alike",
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

/// `1 line` or `1,204 lines`.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

/// The failure of a gather, a budget said as the index says it.
fn gather_failure(e: GatherError, env: &Env) -> Failure {
    match e {
        GatherError::History(e) => e.into(),
        GatherError::OverBudget { path } => Error::OverBudget {
            path,
            seconds: env.options.file_budget_seconds,
        }
        .into(),
        e @ GatherError::Differs { .. } => e.into(),
    }
}

pub fn run(
    env: &mut Env,
    path: Option<&str>,
    at: &str,
    level: LevelArg,
    with_data: bool,
    as_json: bool,
) -> Result<String, Failure> {
    let wanted = path.map(|p| repo_path(env, p)).transpose()?;
    let commit = env.resolve(at)?;
    let env = &*env;
    let mut store = env.open_store()?;
    index_revs(&mut env.reading(&mut store), std::slice::from_ref(&commit))?;
    let mut defs = definitions(&env.repo, &store, &commit, &env.options, ALIKE_RUN)
        .map_err(|e| gather_failure(e, env))?;
    // The path of each file is the address of its module, its first definition.
    let mut paths: Vec<String> = Vec::new();
    for d in defs.iter().filter(|d| d.index == 0) {
        paths.resize(d.file as usize + 1, String::new());
        paths[d.file as usize] = d.address.clone();
    }
    let under = |p: &str| wanted.as_deref().is_none_or(|w| within(p, w));
    if let Some(path) = path
        && !paths.iter().any(|p| under(p))
    {
        env.notes.no_file_matches(path);
    }
    // Files of a data or prose language (`data` in its `language.toml`) are left out
    // whole, before any family is formed, unless `--data` asks for them.
    if !with_data {
        let is_data = |file: u32| for_path(&paths[file as usize]).is_some_and(|l| l.config.data);
        defs.retain(|d| !is_data(d.file));
    }
    let found = report(&defs, level.into(), &Params::new(u64::from(DUPES_MIN_SIZE)));
    // The families with a member under `PATH`, counted again.
    let kept = |s: Section| {
        Section::of(
            s.families
                .into_iter()
                .filter(|f| {
                    f.members
                        .iter()
                        .any(|m| under(&paths[defs[m.def].file as usize]))
                })
                .collect(),
        )
    };
    let (code, tests) = (kept(found.code), kept(found.tests));

    if as_json {
        let whole = whole_sizes(&defs);
        let section = |s: &Section| DupeSectionJson {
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
        };
        return Ok(json(&DupesJson {
            commit: env.shown(&commit),
            code: section(&code),
            tests: section(&tests),
            folder: env.folder_keys(),
        })?);
    }
    let mut out = String::new();
    write_section(&mut out, "Outside tests", &code, &defs);
    write_section(&mut out, "Tests", &tests, &defs);
    Ok(out)
}

/// A heading and its families.
fn write_section(out: &mut String, heading: &str, s: &Section, defs: &[Def]) {
    out.push_str(&format!(
        "{heading}: {}, {}, {} repeated\n",
        count(s.families.len() as u64, "family", "families"),
        count(s.definitions as u64, "definition", "definitions"),
        count(s.lines_repeated, "line", "lines"),
    ));
    for f in &s.families {
        write_family(out, f, defs);
    }
}

/// A family's line and its members: in an alike family, each exact set of two or more
/// first, under its level and one step further in, then the others.
fn write_family(out: &mut String, f: &Family, defs: &[Def]) {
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
