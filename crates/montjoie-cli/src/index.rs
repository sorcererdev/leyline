//! `montjoie index`, and with `--deps` the dependency half of the revisions named.

use std::collections::BTreeSet;

use montjoie_history::{HistorySummary, index_history};
use montjoie_store::SqliteStore;

use crate::deps::{DepsArgs, DepsFile, Without, half, human_line, language_json};
use crate::render::{DepLanguageJson, IndexDepsJson, IndexJson, clean, json};
use crate::{Env, Failure};

/// Indexes the history reachable from `revs`, and says what it did on stderr.
pub fn index_revs(
    env: &Env,
    store: &mut SqliteStore,
    revs: &[String],
) -> Result<HistorySummary, Failure> {
    let tips = revs
        .iter()
        .map(|r| env.repo.resolve(r))
        .collect::<Result<Vec<_>, _>>()?;
    let s = index_history(&env.repo, store, &tips, &env.options)?;
    if s.rebuilt {
        eprintln!(
            "montjoie: the history is deeper than when it was indexed (a shallow clone was \
             deepened); the stored lineages were cleared and computed again"
        );
    }
    eprintln!(
        "indexed history: {} commits ({} processed, {} already done), {} events{}",
        s.commits,
        s.processed,
        s.already_done,
        s.events,
        if s.shallow {
            "; the history is shallow"
        } else {
            ""
        },
    );
    Ok(s)
}

/// Indexes the history reachable from `revs` (`HEAD` when none); with `deps`
/// (`--deps`), then asks the dependency half of each revision itself, once each, in the
/// order given. The half is needed: the first that cannot be had fails the command,
/// and the history indexed stays.
pub fn run(
    env: &Env,
    revs: &[String],
    as_json: bool,
    deps: Option<&DepsArgs>,
) -> Result<String, Failure> {
    let revs = if revs.is_empty() {
        vec!["HEAD".to_string()]
    } else {
        revs.to_vec()
    };
    let mut store = env.open_store()?;
    let s = index_revs(env, &mut store, &revs)?;
    let halves = match deps {
        Some(args) => Some(halves(env, &revs, args)?),
        None => None,
    };
    if !as_json {
        let mut out = String::new();
        for (rev, _, languages) in halves.iter().flatten() {
            for entry in languages {
                out.push_str(&format!("{}: {}", clean(rev), human_line(entry)));
            }
        }
        return Ok(out);
    }
    Ok(json(&IndexJson {
        commits: s.commits,
        processed: s.processed,
        already_done: s.already_done,
        events: s.events,
        shallow: s.shallow,
        dependency_half: halves.map(|h| {
            h.into_iter()
                .map(|(_, commit, languages)| IndexDepsJson { commit, languages })
                .collect()
        }),
    })?)
}

/// A revision as given, its commit's full id, and one entry per language with a file at
/// it.
type RevHalf<'r> = (&'r str, String, Vec<DepLanguageJson>);

/// Each revision as given, its commit and its languages' entries, a commit named twice
/// once, under its first name.
fn halves<'r>(env: &Env, revs: &'r [String], args: &DepsArgs) -> Result<Vec<RevHalf<'r>>, Failure> {
    let mut deps = DepsFile::new(env);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for rev in revs {
        let commit = env.repo.resolve(rev)?;
        let hex = commit.0.to_hex();
        if !seen.insert(hex.clone()) {
            continue;
        }
        let languages = half(env, &mut deps, &commit, rev, args, Without::LeaveOutDeps)?
            .iter()
            .map(|(language, half)| language_json(language, half))
            .collect();
        out.push((rev.as_str(), hex, languages));
    }
    Ok(out)
}
