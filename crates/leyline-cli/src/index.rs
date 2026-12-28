//! `leyline index`, and with `--deps` the dependency half of the revisions named.

use std::collections::BTreeSet;

use sorcerer_leyline_history::{CommitId, HistorySummary, index_history};
use sorcerer_leyline_store::SqliteStore;

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::{DepLanguageJson, IndexDepsJson, IndexJson, clean, json};
use crate::deps::{
    DepsArgs, DepsFile, Without, forget_failures, half, human_line, language_json, note,
};

/// Indexes the history reachable from `tips`, and says what it did on stderr unless
/// `env.quiet`. When the working folder is among them, its step is run in memory after
/// HEAD's history.
pub fn index_revs(
    env: &Env,
    store: &mut SqliteStore,
    tips: &[CommitId],
) -> Result<HistorySummary, Failure> {
    let s = index_history(&env.repo, store, tips, &env.options)?;
    if env.quiet {
        return Ok(s);
    }
    if s.rebuilt {
        eprintln!(
            "leyline: the history is deeper than when it was indexed (a shallow clone was \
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
/// order given, after forgetting the failures remembered for its tree when `retry`
/// (`--retry`). The half is needed: the first that cannot be had fails the command,
/// and the history indexed stays. The text of each revision begins with the notes of
/// the files its halves do not cover.
pub fn run(
    env: &mut Env,
    revs: &[String],
    as_json: bool,
    deps: Option<&DepsArgs>,
    retry: bool,
) -> Result<String, Failure> {
    let revs = if revs.is_empty() {
        vec!["HEAD".to_string()]
    } else {
        revs.to_vec()
    };
    for rev in &revs {
        Env::refuse_worktree(rev)?;
    }
    let tips = revs
        .iter()
        .map(|r| env.resolve(r))
        .collect::<Result<Vec<_>, _>>()?;
    let mut store = env.open_store()?;
    let s = index_revs(env, &mut store, &tips)?;
    let halves = match deps {
        Some(args) => Some(halves(env, &revs, args, retry)?),
        None => None,
    };
    if !as_json {
        let mut out = String::new();
        for (rev, _, languages, notes) in halves.iter().flatten() {
            out.push_str(notes);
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
                .map(|(_, commit, languages, _)| IndexDepsJson { commit, languages })
                .collect()
        }),
    })?)
}

/// A revision as given, its commit's full id, one entry per language with a file at
/// it, and the notes of the files its halves do not cover.
type RevHalf<'r> = (&'r str, String, Vec<DepLanguageJson>, String);

/// Each revision as given, its commit, its languages' entries and its notes, a commit
/// named twice once, under its first name; with `retry`, the failures remembered for a
/// revision's tree forgotten just before its half is asked.
fn halves<'r>(
    env: &Env,
    revs: &'r [String],
    args: &DepsArgs,
    retry: bool,
) -> Result<Vec<RevHalf<'r>>, Failure> {
    let mut deps = DepsFile::new(env);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for rev in revs {
        let commit = env.repo.resolve(rev)?;
        let hex = commit.0.to_hex();
        if !seen.insert(hex.clone()) {
            continue;
        }
        if retry {
            forget_failures(env, &mut deps, &commit, rev)?;
        }
        let halves = half(env, &mut deps, &commit, rev, args, Without::LeaveOutDeps)?;
        let languages = halves
            .iter()
            .map(|(language, half)| language_json(language, half))
            .collect();
        let notes = halves
            .iter()
            .filter_map(|(_, half)| note(rev, half.as_ref().ok()?))
            .collect();
        out.push((rev.as_str(), hex, languages, notes));
    }
    Ok(out)
}
