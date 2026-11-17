//! `montjoie doctor`: what montjoie finds, without creating or changing anything.

use std::path::Path;

use montjoie_deps::{Found, Unavailable, config_of, find};
use montjoie_history::Repo;
use montjoie_store::{SqliteDepsStore, SqliteStore, StoreState};

use crate::Failure;
use crate::render::{DoctorJson, DoctorLanguageJson, FileStateJson, clean, json};

fn file_state(path: &Path, state: StoreState) -> FileStateJson {
    FileStateJson {
        path: path.display().to_string(),
        state: state.to_string(),
    }
}

/// A language's line: its indexer found or why not, by the same lookup the other
/// commands make.
fn language(language: &montjoie_lang::Language) -> DoctorLanguageJson {
    let mut out = DoctorLanguageJson {
        language: language.name.to_string(),
        indexer: None,
        found: None,
        version: None,
        reason: None,
    };
    let Some(config) = config_of(language) else {
        out.reason = Some("no indexer".to_string());
        return out;
    };
    out.indexer = Some(config.indexer.clone());
    match find(config) {
        Ok(Found {
            program, version, ..
        }) => {
            out.found = Some(program.display().to_string());
            out.version = Some(version);
        }
        Err(Unavailable::NotFound {
            program,
            program_env,
        }) => {
            out.reason = Some(format!(
                "not found; set {program_env} or put {program} on PATH"
            ))
        }
        Err(Unavailable::Failed { reason, .. }) => out.reason = Some(format!("failed: {reason}")),
        Err(other) => out.reason = Some(other.reason()),
    }
    out
}

/// `doctor`: the repository's git directory, the store and the dependency file beside
/// it, each as it is without opening it for writing, and every language's indexer.
pub fn run(repo: &Repo, store_path: &Path, as_json: bool) -> Result<String, Failure> {
    let deps_path = SqliteDepsStore::path_beside(store_path);
    let mut languages: Vec<&montjoie_lang::Language> = montjoie_lang::all().iter().collect();
    languages.sort_by_key(|l| l.name);
    let report = DoctorJson {
        repository: repo.common_dir().display().to_string(),
        store: file_state(store_path, SqliteStore::probe(store_path)),
        dependency_file: file_state(&deps_path, SqliteDepsStore::probe(&deps_path)),
        languages: languages.into_iter().map(language).collect(),
    };
    if as_json {
        return Ok(json(&report)?);
    }
    let mut out = format!("repository: {}\n", clean(&report.repository));
    for (label, file) in [
        ("store", &report.store),
        ("dependency file", &report.dependency_file),
    ] {
        out.push_str(&format!(
            "{label}: {} ({})\n",
            file.state,
            clean(&file.path)
        ));
    }
    for l in &report.languages {
        let text = match (&l.indexer, &l.found, &l.version, &l.reason) {
            (Some(indexer), Some(found), Some(version), _) => {
                format!("{indexer} found at {found}, version {version}")
            }
            (Some(indexer), _, _, Some(reason)) => format!("{indexer} {reason}"),
            (_, _, _, reason) => reason.clone().unwrap_or_default(),
        };
        out.push_str(&format!("{}: {}\n", l.language, clean(&text)));
    }
    Ok(out)
}
