//! What the index says about a tree: stored, remembered as a failure, or from a run of
//! the indexer under the tree's lock.

use std::time::Duration;

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_store::domain::deps::DepsKey;
use sorcerer_leyline_store::error::StoreError;
use sorcerer_leyline_store::ports::deps_store::DepsStore;

use super::deps::Ask;
use super::indexed::indexed;
use super::key::Keyed;
use crate::domain::entry::{Entry, Remembered};
use crate::domain::unavailable::Unavailable;
use crate::ports::workplace::Workplace;

/// What the index says about the tree of `keyed`, as [`crate::deps_at`] has it: stored,
/// or from a run of the indexer when `ask` allows it.
pub(super) fn half<R: Repository, D: DepsStore, W: Workplace>(
    repo: &R,
    deps: &mut D,
    workplace: &W,
    commit: &CommitId,
    keyed: &Keyed,
    ask: &Ask,
) -> Result<Result<Entry, Unavailable>, Error> {
    let Keyed {
        config,
        found,
        by_request,
        key,
    } = keyed;
    let store_failed = |e: StoreError| Unavailable::Store {
        reason: e.to_string(),
    };
    let entry = match stored(deps, key) {
        Err(e) => return Ok(Err(store_failed(e))),
        Ok(Some(entry)) => entry,
        Ok(None) if !ask.run => return Ok(Err(Unavailable::NotStored)),
        Ok(None) => {
            match remembered(deps, key, ask.budget) {
                Err(e) => return Ok(Err(store_failed(e))),
                Ok(Some(why)) => return Ok(Err(why)),
                Ok(None) => {}
            }
            let _lock = match workplace.lock(&key.tree) {
                Ok(lock) => lock,
                Err(why) => return Ok(Err(why)),
            };
            match stored(deps, key) {
                Err(e) => return Ok(Err(store_failed(e))),
                Ok(Some(entry)) => entry,
                Ok(None) => {
                    match remembered(deps, key, ask.budget) {
                        Err(e) => return Ok(Err(store_failed(e))),
                        Ok(Some(why)) => return Ok(Err(why)),
                        Ok(None) => {}
                    }
                    (ask.on_run)();
                    match indexed(
                        repo, commit, config, found, workplace, &key.tree, by_request, ask,
                    )? {
                        Ok(entry) => match deps.put_positions(key, &entry.encode()) {
                            Ok(()) => entry,
                            Err(e) => return Ok(Err(store_failed(e))),
                        },
                        Err(Failure { why, remember }) => {
                            if let Some(failure) =
                                Remembered::of(&why, ask.budget).filter(|_| remember)
                                && let Err(e) = deps.put_failure(key, &failure.encode())
                            {
                                return Ok(Err(store_failed(e)));
                            }
                            return Ok(Err(why));
                        }
                    }
                }
            }
            // The lock is released here, when it is dropped.
        }
    };
    Ok(Ok(entry))
}

/// What `deps` has under `key`, decoded. An entry that does not decode is an error that
/// names the dependency file by its name, so that the right file is deleted.
fn stored<D: DepsStore>(deps: &D, key: &DepsKey) -> Result<Option<Entry>, StoreError> {
    let Some(bytes) = deps.positions(key)? else {
        return Ok(None);
    };
    Entry::decode(&bytes)
        .map(Some)
        .map_err(|e| StoreError::CorruptDeps {
            file: deps.file_name(),
            why: format!("the entry for the tree {}: {e}", key.tree.to_hex()),
        })
}

/// The half unavailable for the failure `deps` remembers under `key`, when there is one
/// and it stands for a call under `budget`. One that does not decode is an error, like
/// an entry.
fn remembered<D: DepsStore>(
    deps: &D,
    key: &DepsKey,
    budget: Duration,
) -> Result<Option<Unavailable>, StoreError> {
    let Some(bytes) = deps.failure(key)? else {
        return Ok(None);
    };
    let failure = Remembered::decode(&bytes).map_err(|e| StoreError::CorruptDeps {
        file: deps.file_name(),
        why: format!(
            "the failure remembered for the tree {}: {e}",
            key.tree.to_hex()
        ),
    })?;
    Ok(failure
        .applies(budget)
        .then(|| failure.unavailable(&key.indexer)))
}

/// A run of the indexer that gave no half, and whether it may be remembered: not when a
/// signal ended it, nor when the engine failed around it.
pub(super) struct Failure {
    pub(super) why: Unavailable,
    pub(super) remember: bool,
}

impl Failure {
    /// `why`, a failure of the indexer's own, to be remembered.
    pub(super) fn remembered(why: Unavailable) -> Failure {
        Failure {
            why,
            remember: true,
        }
    }
}

/// `why`, not remembered: a failure is one to remember only where [`indexed`] says so.
impl From<Unavailable> for Failure {
    fn from(why: Unavailable) -> Failure {
        Failure {
            why,
            remember: false,
        }
    }
}
