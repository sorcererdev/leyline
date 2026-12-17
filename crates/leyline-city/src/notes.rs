//! The notes of a description: what a reader must be told about how far the sentences
//! and the map can be trusted. Plain words, written once here, so that the page writes
//! none of them.

use crate::ReachLanguage;
use crate::describe::DescribedReach;

/// The notes, in order. With no reach there is one note and nothing else.
pub(crate) fn notes(reach: Option<&DescribedReach>) -> Vec<String> {
    let Some(reach) = reach else {
        return vec!["What this change reaches was not asked for (--deps).".to_string()];
    };
    let mut notes: Vec<String> = reach.languages.iter().filter_map(language_note).collect();
    if let Some(note) = inputs_note(reach.inputs_changed.len()) {
        notes.push(note);
    }
    notes
}

/// What one language's entry says, when it says anything.
fn language_note(entry: &ReachLanguage) -> Option<String> {
    let name = &entry.language;
    match entry.status.as_str() {
        "ok" => match (entry.names, entry.unresolved) {
            (Some(names), Some(unresolved)) if unresolved > 0 => Some(format!(
                "{name}: {unresolved} of {names} names could not be followed to a definition here. A use made through one of them is not counted."
            )),
            _ => None,
        },
        "head" => Some(format!(
            "{name}: uses are followed as they stood at the last commit, not in the edited files."
        )),
        status => {
            let why = entry.reason.as_deref().unwrap_or(status);
            Some(format!(
                "{name}: what uses these files is not known ({why})."
            ))
        }
    }
}

/// The note of the files the indexer reads that were edited, when there are any.
fn inputs_note(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some(
            "1 file the indexer reads was edited, so names it settles may have moved.".to_string(),
        ),
        k => Some(format!(
            "{k} files the indexer reads were edited, so names it settles may have moved."
        )),
    }
}
