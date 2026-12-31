//! A store opened for a test, and one indexed in a given order.

use sorcerer_leyline_history::{CommitId, Options, Repo, index_history};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::SqliteStore;

pub fn open_store(dir: &tempfile::TempDir, name: &str) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join(name), &langs).unwrap()
}

/// A fresh store for `repo`, indexed by one `index_history` call per entry of `runs`,
/// in order; and how many events those calls wrote. An error of the engine is returned
/// as text, so that a generated history that causes one is reported with its seed.
pub fn indexed(
    repo: &Repo,
    dir: &tempfile::TempDir,
    name: &str,
    runs: &[Vec<CommitId>],
) -> Result<(SqliteStore, u32), String> {
    let mut store = open_store(dir, name);
    let mut events = 0;
    for tips in runs {
        events += index_history(repo, &mut store, grammars(), tips, &Options::default())
            .map_err(|e| format!("index_history: {e}"))?
            .events;
    }
    Ok((store, events))
}
