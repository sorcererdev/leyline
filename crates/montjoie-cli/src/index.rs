//! `montjoie index`.

use montjoie_history::{HistorySummary, index_history};
use montjoie_store::SqliteStore;

use crate::render::{IndexJson, json};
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

pub fn run(env: &Env, revs: &[String], as_json: bool) -> Result<String, Failure> {
    let revs = if revs.is_empty() {
        vec!["HEAD".to_string()]
    } else {
        revs.to_vec()
    };
    let mut store = env.open_store()?;
    let s = index_revs(env, &mut store, &revs)?;
    if !as_json {
        return Ok(String::new());
    }
    Ok(json(&IndexJson {
        commits: s.commits,
        processed: s.processed,
        already_done: s.already_done,
        events: s.events,
        shallow: s.shallow,
    })?)
}
