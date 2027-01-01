//! `leyline doctor`: what leyline finds, without creating or changing anything, as text
//! or JSON.

use std::path::Path;

use serde::Serialize;
use sorcerer_leyline_deps::{Found, FoundBy};
use sorcerer_leyline_history::Repo;
use sorcerer_leyline_store::{SqliteDepsStore, SqliteStore};

use crate::adapters::env::{GlobalOptions, grammars_in_force, start_dir, store_path};
use crate::adapters::found_indexers::FoundIndexers;
use crate::adapters::process_environment::ProcessEnvironment;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::json;
use crate::domain::clean::clean;
use crate::domain::reports::doctor::{
    CopyState, Doctor, FileState, GrammarFound, IndexerFound, LanguageFound, RecipeCopy, SetupCopy,
};
use crate::error::Error;
use crate::usecases::doctor::{Request, doctor};

/// Finds the repository, looks at the store and the dependency file beside it without
/// opening them for writing, asks the use case what is found of every language's
/// indexer and grammar, and gives it in `format`. The grammars are the process's one
/// value, only asked where each library is: none is fetched.
pub(crate) fn run(global: &GlobalOptions, format: Format) -> Result<String, Failure> {
    let repo = Repo::discover(&start_dir(global)).map_err(Error::from)?;
    let store = store_path(global, &repo);
    let request = request_of(&repo, &store);
    let report = doctor(
        &request,
        &FoundIndexers::new(),
        &ProcessEnvironment,
        grammars_in_force(),
    );
    match format {
        Format::Text => Ok(text(&report)),
        Format::Json => Ok(json(&report_json(&report))?),
    }
}

/// The repository's git directory, and the store at `store` and the dependency file
/// beside it as the store's adapters find them: the store first.
fn request_of(repo: &Repo, store: &Path) -> Request {
    let dependency_file = SqliteDepsStore::path_beside(store);
    Request {
        git_dir: repo.common_dir().to_path_buf(),
        store: FileState {
            path: store.to_path_buf(),
            state: SqliteStore::probe(store),
        },
        dependency_file: FileState {
            state: SqliteDepsStore::probe(&dependency_file),
            path: dependency_file,
        },
    }
}

// ---- the text ----

/// The repository, the two files, then each language's lines.
fn text(report: &Doctor) -> String {
    let mut out = format!(
        "repository: {}\n",
        clean(&report.repository.display().to_string())
    );
    for (label, file) in [
        ("store", &report.store),
        ("dependency file", &report.dependency_file),
    ] {
        out.push_str(&format!(
            "{label}: {} ({})\n",
            file.state,
            clean(&file.path.display().to_string())
        ));
    }
    for language in &report.languages {
        out.push_str(&language_lines(language));
    }
    out
}

/// A language's lines: its indexer, then, indented, `setup`'s copy and each helper, and
/// last its grammar.
fn language_lines(l: &LanguageFound) -> String {
    let mut out = format!("{}: {}\n", l.language, clean(&first_line(l)));
    if let Some(indexer) = &l.indexer {
        if let Some(recipe) = &indexer.recipe {
            out.push_str(&copy_line(recipe));
        }
        for helper in &indexer.helpers {
            let found = match &helper.found {
                Some(path) => format!("found at {}", path.display()),
                None => "not found".to_string(),
            };
            out.push_str(&format!(
                "  {}: {}\n",
                clean(&helper.program),
                clean(&found)
            ));
        }
    }
    out.push_str(&grammar_line(&l.grammar));
    out
}

/// Where the grammar is; that it is not in the folder named; that it is not on this
/// machine, and will be fetched; or that where it would be is not known, and why.
fn grammar_line(grammar: &GrammarFound) -> String {
    let said = match grammar {
        GrammarFound::There(path) => format!("there ({})", path.display()),
        GrammarFound::Absent {
            only_in: Some(folder),
            ..
        } => format!("not in {}", folder.display()),
        GrammarFound::Absent { only_in: None, .. } => {
            "not on this machine (fetched at first use)".to_string()
        }
        GrammarFound::Unknown(why) => format!("not known ({why})"),
    };
    format!("  grammar: {}\n", clean(&said))
}

/// `no indexer`; the indexer found, where and which way, and its version; or the
/// indexer and why it was not found.
fn first_line(l: &LanguageFound) -> String {
    let reason = l.reason().unwrap_or_default();
    match &l.indexer {
        None => reason,
        Some(indexer) => match &indexer.found {
            Ok(found) => found_line(indexer, found),
            Err(_) => format!("{} {reason}", indexer.indexer),
        },
    }
}

/// `IDX found at PROGRAM (WAY), version V`, with a note when `setup` installs another
/// version.
fn found_line(indexer: &IndexerFound, found: &Found) -> String {
    let by = match found.by {
        FoundBy::Variable => format!("by {}", indexer.program_env),
        FoundBy::Setup => "installed by setup".to_string(),
        FoundBy::Path => "on PATH".to_string(),
    };
    let note = match &indexer.recipe {
        Some(recipe) if recipe.pinned != found.version => {
            format!(" (setup installs {})", recipe.pinned)
        }
        _ => String::new(),
    };
    format!(
        "{} found at {} ({by}), version {}{note}",
        indexer.indexer,
        found.program.display(),
        found.version
    )
}

/// Where `setup`'s copy is or would be, or that no user's folder can be told.
fn copy_line(recipe: &RecipeCopy) -> String {
    match &recipe.copy {
        Some(SetupCopy {
            folder,
            installed: CopyState::Installed,
        }) => format!(
            "  setup's copy: installed in {}\n",
            clean(&folder.display().to_string())
        ),
        Some(SetupCopy {
            folder,
            installed: CopyState::NotInstalled,
        }) => format!(
            "  setup's copy: not installed, would be in {}\n",
            clean(&folder.display().to_string())
        ),
        None => "  setup's copy: no folder to look in; set LEYLINE_HOME\n".to_string(),
    }
}

// ---- the JSON ----

#[derive(Serialize)]
pub(crate) struct DoctorJson {
    /// The git common directory.
    pub(crate) repository: String,
    pub(crate) store: FileStateJson,
    pub(crate) dependency_file: FileStateJson,
    /// Every language, in name order.
    pub(crate) languages: Vec<DoctorLanguageJson>,
}

/// A file's path and what is there: `absent`, `schema N` or `not a Leyline store`.
#[derive(Serialize)]
pub(crate) struct FileStateJson {
    pub(crate) path: String,
    pub(crate) state: String,
}

/// A language's indexer, as found: where, which way and its version, else why not
/// (`reason`); `setup`'s copy; and each helper.
#[derive(Serialize)]
pub(crate) struct DoctorLanguageJson {
    pub(crate) language: String,
    /// Null when the language has no indexer.
    pub(crate) indexer: Option<String>,
    /// The program's path; null unless found.
    pub(crate) found: Option<String>,
    /// Which way it was found: `variable`, `setup` or `path`; null unless found.
    pub(crate) found_by: Option<&'static str>,
    pub(crate) version: Option<String>,
    /// The version `setup` installs; null when the language has no recipe.
    pub(crate) pinned: Option<String>,
    /// Null when found: `no indexer`; `unavailable: REASON` when it or a helper was not
    /// found or its variable names what cannot be run; or `failed: REASON` when it was
    /// found but did not give its version.
    pub(crate) reason: Option<String>,
    /// `setup`'s copy: null when the language has no recipe or no user's folder can be
    /// told.
    pub(crate) setup: Option<DoctorSetupJson>,
    /// Each helper, in the order of the data file; null when the language has no
    /// indexer.
    pub(crate) helpers: Option<Vec<DoctorHelperJson>>,
    /// The language's grammar on this machine.
    pub(crate) grammar: DoctorGrammarJson,
}

/// A grammar's library: `there`, at `path`; `absent`, and `path` is where it would be; or
/// `unknown`, with `path` null and `why` saying why. `why` is null unless `unknown`.
#[derive(Serialize)]
pub(crate) struct DoctorGrammarJson {
    pub(crate) state: &'static str,
    pub(crate) path: Option<String>,
    pub(crate) why: Option<String>,
}

/// Where `setup`'s copy goes, and whether a whole copy is there.
#[derive(Serialize)]
pub(crate) struct DoctorSetupJson {
    pub(crate) folder: String,
    pub(crate) installed: bool,
}

/// A helper and where it was found; `found` is null when it was not.
#[derive(Serialize)]
pub(crate) struct DoctorHelperJson {
    pub(crate) program: String,
    pub(crate) found: Option<String>,
}

/// The whole document.
fn report_json(report: &Doctor) -> DoctorJson {
    DoctorJson {
        repository: report.repository.display().to_string(),
        store: file_json(&report.store),
        dependency_file: file_json(&report.dependency_file),
        languages: report.languages.iter().map(language_json).collect(),
    }
}

fn file_json(file: &FileState) -> FileStateJson {
    FileStateJson {
        path: file.path.display().to_string(),
        state: file.state.to_string(),
    }
}

/// One language's entry: every field null but `language` and `reason` when it has no
/// indexer.
fn language_json(l: &LanguageFound) -> DoctorLanguageJson {
    let indexer = l.indexer.as_ref();
    let found = indexer.and_then(|i| i.found.as_ref().ok());
    let recipe = indexer.and_then(|i| i.recipe.as_ref());
    DoctorLanguageJson {
        language: l.language.to_string(),
        indexer: indexer.map(|i| i.indexer.clone()),
        found: found.map(|f| f.program.display().to_string()),
        found_by: found.map(|f| way(f.by)),
        version: found.map(|f| f.version.clone()),
        pinned: recipe.map(|r| r.pinned.clone()),
        reason: l.reason(),
        setup: recipe
            .and_then(|r| r.copy.as_ref())
            .map(|copy| DoctorSetupJson {
                folder: copy.folder.display().to_string(),
                installed: copy.installed == CopyState::Installed,
            }),
        helpers: indexer.map(|i| {
            i.helpers
                .iter()
                .map(|h| DoctorHelperJson {
                    program: h.program.clone(),
                    found: h.found.as_ref().map(|p| p.display().to_string()),
                })
                .collect()
        }),
        grammar: grammar_json(&l.grammar),
    }
}

/// The grammar's entry.
fn grammar_json(grammar: &GrammarFound) -> DoctorGrammarJson {
    let (state, path, why) = match grammar {
        GrammarFound::There(path) => ("there", Some(path), None),
        GrammarFound::Absent { path, .. } => ("absent", Some(path), None),
        GrammarFound::Unknown(why) => ("unknown", None, Some(why.clone())),
    };
    DoctorGrammarJson {
        state,
        path: path.map(|p| p.display().to_string()),
        why,
    }
}

/// The word of `found_by`.
fn way(by: FoundBy) -> &'static str {
    match by {
        FoundBy::Variable => "variable",
        FoundBy::Setup => "setup",
        FoundBy::Path => "path",
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// The four states, as `doctor` words them: the default mode's absent and unknown are
    /// built here, since the program is never run in the mode that fetches.
    fn four() -> [(GrammarFound, &'static str, serde_json::Value); 4] {
        let lib = PathBuf::from("cache").join("lib-1");
        let path = lib.display().to_string();
        [
            (
                GrammarFound::There(lib.clone()),
                "  grammar: there (PATH)\n",
                serde_json::json!({ "state": "there", "path": path, "why": null }),
            ),
            (
                GrammarFound::Absent {
                    path: lib.clone(),
                    only_in: None,
                },
                "  grammar: not on this machine (fetched at first use)\n",
                serde_json::json!({ "state": "absent", "path": path, "why": null }),
            ),
            (
                GrammarFound::Absent {
                    path: lib.clone(),
                    only_in: Some(PathBuf::from("cache")),
                },
                "  grammar: not in cache\n",
                serde_json::json!({ "state": "absent", "path": path, "why": null }),
            ),
            (
                GrammarFound::Unknown("there is no place for the grammar cache".to_string()),
                "  grammar: not known (there is no place for the grammar cache)\n",
                serde_json::json!({
                    "state": "unknown", "path": null,
                    "why": "there is no place for the grammar cache"
                }),
            ),
        ]
    }

    #[test]
    fn each_state_is_worded_in_text_and_json() {
        for (grammar, line, json) in four() {
            let path = PathBuf::from("cache").join("lib-1").display().to_string();
            assert_eq!(grammar_line(&grammar), line.replace("PATH", &path));
            assert_eq!(
                serde_json::to_value(grammar_json(&grammar)).unwrap(),
                json,
                "{grammar:?}"
            );
        }
    }

    /// A language with no indexer still ends with its grammar's line (one with an indexer
    /// has it after the helpers, as the program's tests show).
    #[test]
    fn the_grammar_line_comes_last_in_a_language() {
        let grammar = GrammarFound::Absent {
            path: PathBuf::from("lib"),
            only_in: None,
        };
        let bare = LanguageFound {
            language: "synthetic",
            indexer: None,
            grammar: grammar.clone(),
        };
        assert_eq!(
            language_lines(&bare),
            "synthetic: no indexer\n  grammar: not on this machine (fetched at first use)\n"
        );
    }

    /// What cannot be shown is escaped in the line, as every other line of `doctor`.
    #[test]
    fn a_grammar_line_is_cleaned() {
        let line = grammar_line(&GrammarFound::Unknown("a\nb".to_string()));
        assert!(!line.trim_end().contains('\n'), "{line}");
    }
}
