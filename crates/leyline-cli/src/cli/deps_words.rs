//! The text of a language's dependency half: the note of the files it does not cover,
//! the `Dependencies:` line, and its JSON entry, made from [`HalfOf`].

use sorcerer_leyline_deps::{Places, TreeDeps, Unavailable};

use crate::cli::render::{DepLanguageJson, NotCoveredJson, clean, thousands};
use crate::domain::reports::deps_half::HalfOf;

/// The note that begins the text output showing the half `deps` of `revision` (as
/// written), with its newline: the files the indexer was not shown, in the order
/// recorded. None when it was shown every file.
pub(crate) fn note(revision: &str, deps: &TreeDeps) -> Option<String> {
    if deps.not_covered.is_empty() {
        return None;
    }
    let paths: Vec<String> = deps.not_covered.iter().map(|f| clean(&f.path)).collect();
    Some(format!(
        "Not covered by the dependency half at {}: {}. What their definitions use is not \
         known, and uses of them may be missing.\n",
        clean(revision),
        paths.join(", ")
    ))
}

/// The human line of one language's entry: `Dependencies: <language> by <indexer>
/// <version>, isolated; 1,204 of 14,870 names not resolved.`, the end being `..., 31 of
/// them because the index pointed at a definition of another name.` when some are,
/// followed by `; 712 resolved by the engine where the index was wrong` when the engine
/// resolved some itself, then `; 1 file not covered` (`; 3 files not covered`) when the
/// indexer was not shown some, before the full stop, or
/// `Dependencies: <language>: no indexer for this language.`; for the status `head`,
/// `; 1 file not covered at HEAD` (`; 3 files not covered at HEAD`) before the full stop
/// when there are any.
pub(crate) fn human_line(entry: &DepLanguageJson) -> String {
    let text = match (&entry.indexer, &entry.version, &entry.mode) {
        (Some(indexer), Some(version), Some(mode)) => {
            let by_another_name = match entry.distrusted.unwrap_or(0) {
                0 => String::new(),
                n => format!(
                    ", {} of them because the index pointed at a definition of another name",
                    thousands(n)
                ),
            };
            let by_the_engine = match entry.recovered.unwrap_or(0) {
                0 => String::new(),
                n => format!(
                    "; {} resolved by the engine where the index was wrong",
                    thousands(n)
                ),
            };
            let not_covered = match entry.files_not_covered.as_ref().map_or(0, Vec::len) {
                0 => String::new(),
                1 => "; 1 file not covered".to_string(),
                n => format!("; {} files not covered", thousands(n as u64)),
            };
            format!(
                "{} by {indexer} {version}, {mode}; {} of {} names not resolved\
                 {by_another_name}{by_the_engine}{not_covered}.",
                entry.language,
                thousands(entry.unresolved.unwrap_or(0)),
                thousands(entry.names.unwrap_or(0)),
            )
        }
        _ => {
            // At the working folder, the files not covered at HEAD, whose uses are followed.
            let at_head = match entry.status.as_str() {
                "head" => entry.files_not_covered_from.as_ref().map_or(0, Vec::len),
                _ => 0,
            };
            let not_covered = match at_head {
                0 => String::new(),
                1 => "; 1 file not covered at HEAD".to_string(),
                n => format!("; {} files not covered at HEAD", thousands(n as u64)),
            };
            format!(
                "{}: {}{not_covered}.",
                entry.language,
                entry.reason.as_deref().unwrap_or_default()
            )
        }
    };
    format!("Dependencies: {}\n", clean(&text))
}

/// The JSON entry of one language's half, as `half` says it: for a half had, its indexer
/// and `names`, `unresolved`, `distrusted` and `recovered` over the definitions; else its
/// status and reason.
pub(crate) fn half_json(language: &str, half: &HalfOf<'_>) -> DepLanguageJson {
    match half {
        HalfOf::Had(deps) => had_json(language, deps),
        HalfOf::AtHead(places) => DepLanguageJson {
            files_not_covered_from: Some(files_not_covered(places)),
            ..without_json(language, "head", HEAD_REASON.to_string())
        },
        HalfOf::NotHad(why) => without_json(language, why.status(), why.reason()),
        HalfOf::NotHadFor(why) => without_json(language, "unavailable", why.to_string()),
        HalfOf::LeftOut(why) => without_json(language, "skipped", why.to_string()),
    }
}

/// The JSON entry of one language's half when it has it, else its status and reason.
pub(crate) fn language_json(
    language: &str,
    half: &Result<TreeDeps, Unavailable>,
) -> DepLanguageJson {
    match half {
        Ok(deps) => ok_json(language, deps),
        Err(why) => unavailable_json(language, why),
    }
}

/// The JSON entry of a language that has the half.
pub(crate) fn ok_json(language: &str, deps: &TreeDeps) -> DepLanguageJson {
    half_json(language, &HalfOf::Had(deps))
}

/// The JSON entry of a language at the working folder whose table `places` at HEAD was
/// had: the status `head`, and HEAD's files not covered, in path order.
pub(crate) fn head_json(language: &str, places: &Places) -> DepLanguageJson {
    half_json(language, &HalfOf::AtHead(places))
}

/// The JSON entry of a language that has not the half, and why.
pub(crate) fn unavailable_json(language: &str, why: &Unavailable) -> DepLanguageJson {
    half_json(language, &HalfOf::NotHad(why))
}

/// The files of `places` the indexer was not shown, and why.
pub(crate) fn files_not_covered(places: &Places) -> Vec<NotCoveredJson> {
    places
        .files
        .iter()
        .filter_map(|f| {
            f.not_covered.as_ref().map(|why| NotCoveredJson {
                path: f.path.clone(),
                why: why.clone(),
            })
        })
        .collect()
}

/// The reason of a language's entry at the working folder when HEAD's table was had.
const HEAD_REASON: &str = "the working folder is not indexed: the uses of HEAD are followed";

/// The JSON entry of a language that has the half.
fn had_json(language: &str, deps: &TreeDeps) -> DepLanguageJson {
    let (names, unresolved) = deps.graph.totals();
    DepLanguageJson {
        language: language.to_string(),
        status: "ok".to_string(),
        reason: None,
        indexer: Some(deps.indexer.name.clone()),
        version: Some(deps.indexer.version.clone()),
        mode: Some(deps.indexer.mode.clone()),
        names: Some(names),
        unresolved: Some(unresolved),
        distrusted: Some(u64::from(deps.graph.distrusted)),
        recovered: Some(u64::from(deps.graph.recovered)),
        files_not_covered: Some(deps.not_covered.iter().map(NotCoveredJson::from).collect()),
        files_not_covered_from: None,
    }
}

/// The JSON entry of a language that has not the half, with its status and reason.
fn without_json(language: &str, status: &str, reason: String) -> DepLanguageJson {
    DepLanguageJson {
        language: language.to_string(),
        status: status.to_string(),
        reason: Some(reason),
        indexer: None,
        version: None,
        mode: None,
        names: None,
        unresolved: None,
        distrusted: None,
        recovered: None,
        files_not_covered: None,
        files_not_covered_from: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::NotCovered;

    fn ok_entry(names: u64, unresolved: u64, distrusted: u64, recovered: u64) -> DepLanguageJson {
        DepLanguageJson {
            language: "lang".to_string(),
            status: "ok".to_string(),
            reason: None,
            indexer: Some("scip-x".to_string()),
            version: Some("0.6.8".to_string()),
            mode: Some("isolated".to_string()),
            names: Some(names),
            unresolved: Some(unresolved),
            distrusted: Some(distrusted),
            recovered: Some(recovered),
            files_not_covered: Some(Vec::new()),
            files_not_covered_from: None,
        }
    }

    fn not_covered(paths: &[&str]) -> Vec<NotCovered> {
        paths
            .iter()
            .map(|p| NotCovered {
                path: p.to_string(),
                why: "no".to_string(),
            })
            .collect()
    }

    #[test]
    fn the_engine_s_count_ends_the_line() {
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 0, 712)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 712 resolved by the engine where the index was wrong.\n"
        );
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 31, 1_712)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved, 31 of them because the index pointed at a definition of another \
             name; 1,712 resolved by the engine where the index was wrong.\n"
        );
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 0, 0)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved.\n"
        );
    }

    #[test]
    fn the_count_of_files_not_covered_ends_the_line() {
        let mut entry = ok_entry(24_750, 4_998, 0, 712);
        entry.files_not_covered = Some(not_covered(&["a.x"]).iter().map(Into::into).collect());
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 712 resolved by the engine where the index was wrong; 1 file not \
             covered.\n"
        );
        let mut entry = ok_entry(24_750, 4_998, 0, 0);
        entry.files_not_covered = Some(
            not_covered(&["a.x", "b.x", "c.x"])
                .iter()
                .map(Into::into)
                .collect(),
        );
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 3 files not covered.\n"
        );
    }

    #[test]
    fn the_note_names_the_files_not_covered() {
        let indexer = sorcerer_leyline_deps::IndexerId {
            name: "scip-x".to_string(),
            version: "1.0".to_string(),
            mode: "isolated".to_string(),
        };
        let mut deps = TreeDeps::empty("lang", indexer);
        assert_eq!(note("v1", &deps), None);
        deps.not_covered = not_covered(&["a.x", "d/b\u{1b}.x"]);
        assert_eq!(
            note("v1", &deps).as_deref(),
            Some(
                "Not covered by the dependency half at v1: a.x, d/b\\u{1b}.x. What their \
                 definitions use is not known, and uses of them may be missing.\n"
            )
        );
    }
}
