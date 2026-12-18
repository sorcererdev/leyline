//! The JSON of a diff as the tests compare it: guesses marked, and the answers of a diff
//! that reports nothing.

use serde_json::Value;

/// Checks that a `guess` is a number in (0, 1] and returns it.
pub(super) fn checked_guess(v: &Value, context: &str) -> f64 {
    let g = v
        .as_f64()
        .unwrap_or_else(|| panic!("guess is not a number: {v} in {context}"));
    assert!(g > 0.0 && g <= 1.0, "guess {g} out of (0, 1] in {context}");
    g
}

/// Replaces each numeric `guess` with `"guess"`, after checking its range.
pub fn mark_guesses(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                if k == "guess" && x.is_number() {
                    checked_guess(x, "diff");
                    *x = Value::from("guess");
                } else {
                    mark_guesses(x);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(mark_guesses),
        _ => {}
    }
}

/// The `dependency_half` entry of a diff run with `--no-deps`, for a language with a
/// file at either end: Python's indexer is skipped, and Haskell has none.
pub fn no_indexer(language: &str) -> Value {
    let (status, reason) = match language {
        "python" => ("skipped", "--no-deps was given"),
        _ => ("none", "no indexer for this language"),
    };
    serde_json::json!({
        "language": language, "status": status, "reason": reason,
        "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
        "distrusted": null, "recovered": null
    })
}

/// The diff JSON (as [`History::diff`] gives it) of a diff that reports nothing, with
/// `formatting_only_files` files changed only in formatting, between commits with files
/// of `languages` (in name order), run with `--no-deps`.
pub fn empty_diff(formatting_only_files: u64, languages: &[&str]) -> Value {
    serde_json::json!({
        "added": [],
        "removed": [],
        "changed": [],
        "reordered": [],
        "moved": [],
        "references_updated": [],
        "formatting_only_files": formatting_only_files,
        "dependency_half": {
            "languages": languages.iter().map(|l| no_indexer(l)).collect::<Vec<_>>()
        },
        "through_dependency": null
    })
}

/// The `references_updated` list of a diff (as [`History::diff`] gives it) for these
/// addresses, none of them paired by a guess.
pub fn updated(addresses: &[&str]) -> Value {
    addresses
        .iter()
        .map(|a| serde_json::json!({ "address": a, "guess": null }))
        .collect()
}
