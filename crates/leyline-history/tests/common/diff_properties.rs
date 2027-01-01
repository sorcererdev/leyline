//! The two properties of the semantic diff between two commits of an indexed history.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::{CommitId, Options, Repo, SemanticDiff, lineages_at, semantic_diff};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::{Definition, address, container, own_name, parse_address};
use sorcerer_leyline_store::{LineageId, LineageStore, Oid, SqliteStore};

/// A definition at one end of a diff, as the property below sees it.
struct Place {
    address: String,
    /// Its own name, as the engine has it.
    own: String,
    /// The address of its container, when it has one.
    container: Option<String>,
}

/// Each lineage held at `commit`, with where it is.
fn places(
    repo: &Repo,
    store: &SqliteStore,
    commit: &CommitId,
    options: &Options,
) -> Result<BTreeMap<LineageId, Place>, String> {
    let tracked = lineages_at(repo, store, commit, options)
        .map_err(|e| format!("lineages_at({}): {e}", commit.0.to_hex()))?;
    // The definitions of each file, index for index.
    let mut files: BTreeMap<&str, Vec<Definition>> = BTreeMap::new();
    for t in &tracked {
        files
            .entry(t.def.path.as_str())
            .or_default()
            .push(t.def.def.clone());
    }
    let mut out = BTreeMap::new();
    for t in &tracked {
        let defs = &files[t.def.path.as_str()];
        let i = t.def.index as usize;
        out.insert(
            t.lineage,
            Place {
                address: address(&t.def.path, &defs[i].name),
                own: own_name(defs, i).to_string(),
                container: container(defs, i).map(|p| address(&t.def.path, &defs[p].name)),
            },
        );
    }
    Ok(out)
}

/// Whether the diff lists the pair `from -> to` itself: under `moved`, or under
/// `changed` or `reordered` with where it was.
fn lists_pair(d: &SemanticDiff, from: &str, to: &str) -> bool {
    d.moved.iter().any(|m| m.from == from && m.to == to)
        || d.changed
            .iter()
            .any(|c| c.address == to && c.from.as_deref() == Some(from))
        || d.reordered
            .iter()
            .any(|r| r.address == to && r.from.as_deref() == Some(from))
}

/// The two properties of the semantic diff from `a` to `b`, judged by the lineages the
/// two commits share (the store must hold both histories):
///
/// - **complete**: a definition whose address or own name differs between the two ends
///   is listed as that pair (moved, or changed or reordered with where it was); or it
///   kept its own name and its container is such a pair, listed or carried in turn; or
///   the file it was in, or the file it is in, is the same at both ends (only the files
///   that differ take part in a diff, so it never saw one end of the pair).
/// - **guesses are marked**: when a guess carried the lineage from one end to the other
///   (an event with a score at a commit in the history of exactly one end), the entry
///   that lists the definition, in whatever list, carries a score. This too is asked
///   only where the diff saw both ends: when one of the two files is the same at both
///   ends, the entry at the definition's address pairs it with another definition (the
///   one that was at that address), and that pairing rests on no guess.
pub fn diff_is_complete(
    repo: &Repo,
    store: &mut SqliteStore,
    a: &CommitId,
    b: &CommitId,
    options: &Options,
) -> Result<(), String> {
    let d = semantic_diff(repo, store, grammars(), a, b, options)
        .map_err(|e| format!("semantic_diff: {e}"))?;
    let store = &*store;
    let (old, new) = (
        places(repo, store, a, options)?,
        places(repo, store, b, options)?,
    );
    let history = |c: &CommitId| -> Result<BTreeSet<Oid>, String> {
        Ok(repo
            .walk(std::slice::from_ref(c))
            .map_err(|e| format!("walk: {e}"))?
            .into_iter()
            .map(|i| i.id.0)
            .collect())
    };
    let (in_a, in_b) = (history(a)?, history(b)?);
    // Whether the file at `path` is the same at both ends.
    let untouched = |path: &str| -> Result<bool, String> {
        let at = |c: &CommitId| repo.blob_at(c, path).map_err(|e| format!("blob_at: {e}"));
        let (x, y) = (at(a)?, at(b)?);
        Ok(x.is_some() && x == y)
    };
    for (lineage, from) in &old {
        let Some(to) = new.get(lineage) else {
            continue;
        };
        if from.address != to.address || from.own != to.own {
            // Up through the containers while each is carried under its own name.
            let (mut x, mut y) = (from, to);
            let mut found = lists_pair(&d, &x.address, &y.address)
                || untouched(parse_address(&x.address).0)?
                || untouched(parse_address(&y.address).0)?;
            while !found && x.own == y.own {
                let (Some(cx), Some(cy)) = (&x.container, &y.container) else {
                    break;
                };
                if cx == cy {
                    break;
                }
                if lists_pair(&d, cx, cy) {
                    found = true;
                    break;
                }
                // The containers need not share a lineage: the diff may have matched
                // them itself. Go on up only through a pair it could have carried.
                let up = old
                    .values()
                    .find(|p| p.address == *cx)
                    .zip(new.values().find(|p| p.address == *cy));
                let Some((px, py)) = up else {
                    break;
                };
                (x, y) = (px, py);
            }
            if !found {
                return Err(format!(
                    "{} -> {} (lineage {}) is in no list of the diff: {d:?}",
                    from.address,
                    to.address,
                    lineage.short()
                ));
            }
        }
        let guessed = store
            .events(*lineage)
            .map_err(|e| format!("events({}): {e}", lineage.short()))?
            .iter()
            .any(|e| e.guess.is_some() && in_a.contains(&e.commit) != in_b.contains(&e.commit));
        if !guessed
            || untouched(parse_address(&from.address).0)?
            || untouched(parse_address(&to.address).0)?
        {
            continue;
        }
        let at = &to.address;
        let scores: Vec<Option<f64>> = (d.changed.iter())
            .filter(|c| c.address == *at)
            .map(|c| c.guess)
            .chain(
                (d.reordered.iter())
                    .filter(|r| r.address == *at)
                    .map(|r| r.guess),
            )
            .chain(d.moved.iter().filter(|m| m.to == *at).map(|m| m.guess))
            .chain(
                (d.references_updated.iter())
                    .filter(|u| u.address == *at)
                    .map(|u| u.guess),
            )
            .collect();
        if scores.iter().any(Option::is_none) {
            return Err(format!(
                "{at} (lineage {}) was carried across by a guess and is listed without a \
                 score: {d:?}",
                lineage.short()
            ));
        }
    }
    Ok(())
}
