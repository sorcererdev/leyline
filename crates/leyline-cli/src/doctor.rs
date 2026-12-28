//! `leyline doctor`: what leyline finds, without creating or changing anything.

use std::path::Path;

use sorcerer_leyline_deps::{
    Found, FoundBy, Unavailable, config_of, copy_dir, find, find_helper, home, installed, setup_of,
};
use sorcerer_leyline_history::Repo;
use sorcerer_leyline_store::{SqliteDepsStore, SqliteStore, StoreState};

use crate::cli::failure::Failure;
use crate::cli::render::{
    DoctorHelperJson, DoctorJson, DoctorLanguageJson, DoctorSetupJson, FileStateJson, clean, json,
};

fn file_state(path: &Path, state: StoreState) -> FileStateJson {
    FileStateJson {
        path: path.display().to_string(),
        state: state.to_string(),
    }
}

/// A language's report: its indexer found or why not, by the same lookup the other
/// commands make; the copy `setup` installs; and each helper. Looks and creates
/// nothing.
fn language(language: &sorcerer_leyline_lang::Language) -> DoctorLanguageJson {
    let mut out = DoctorLanguageJson {
        language: language.name.to_string(),
        indexer: None,
        found: None,
        found_by: None,
        version: None,
        pinned: None,
        reason: None,
        setup: None,
        helpers: None,
    };
    let Some(config) = config_of(language) else {
        out.reason = Some("no indexer".to_string());
        return out;
    };
    out.indexer = Some(config.indexer.clone());
    match find(config) {
        Ok(Found {
            program,
            version,
            by,
            ..
        }) => {
            out.found = Some(program.display().to_string());
            out.found_by = Some(match by {
                FoundBy::Variable => "variable",
                FoundBy::Setup => "setup",
                FoundBy::Path => "path",
            });
            out.version = Some(version);
        }
        Err(missing @ (Unavailable::Unusable { .. } | Unavailable::NotFound { .. })) => {
            out.reason = Some(format!("unavailable: {}", missing.reason()))
        }
        Err(Unavailable::Failed { reason, .. }) => out.reason = Some(format!("failed: {reason}")),
        Err(other) => out.reason = Some(other.reason()),
    }
    let env = |name: &str| std::env::var_os(name);
    let path = std::env::var_os("PATH");
    if let Some(recipe) = setup_of(language) {
        out.pinned = Some(recipe.version.clone());
        out.setup = home(&env).map(|home| DoctorSetupJson {
            folder: copy_dir(&home, language.name, &config.indexer, &recipe.version)
                .display()
                .to_string(),
            installed: installed(&home, language, config, recipe),
        });
    }
    out.helpers = Some(
        config
            .helpers
            .iter()
            .map(|h| DoctorHelperJson {
                program: h.program.clone(),
                found: find_helper(h, &env, path.as_deref())
                    .ok()
                    .map(|p| p.display().to_string()),
            })
            .collect(),
    );
    out
}

/// A language's lines in the human output: its indexer, then, indented, `setup`'s copy
/// and each helper.
fn language_lines(l: &DoctorLanguageJson, program_env: Option<&str>) -> String {
    let first = match (&l.indexer, &l.found, &l.version, &l.reason) {
        (Some(indexer), Some(found), Some(version), _) => {
            let by = match l.found_by {
                Some("variable") => format!("by {}", program_env.unwrap_or_default()),
                Some("setup") => "installed by setup".to_string(),
                _ => "on PATH".to_string(),
            };
            let note = match &l.pinned {
                Some(pinned) if pinned != version => format!(" (setup installs {pinned})"),
                _ => String::new(),
            };
            format!("{indexer} found at {found} ({by}), version {version}{note}")
        }
        (Some(indexer), _, _, Some(reason)) => format!("{indexer} {reason}"),
        (_, _, _, reason) => reason.clone().unwrap_or_default(),
    };
    let mut out = format!("{}: {}\n", l.language, clean(&first));
    match (&l.pinned, &l.setup) {
        (Some(_), Some(setup)) if setup.installed => {
            out.push_str(&format!(
                "  setup's copy: installed in {}\n",
                clean(&setup.folder)
            ));
        }
        (Some(_), Some(setup)) => out.push_str(&format!(
            "  setup's copy: not installed, would be in {}\n",
            clean(&setup.folder)
        )),
        (Some(_), None) => {
            out.push_str("  setup's copy: no folder to look in; set LEYLINE_HOME\n");
        }
        (None, _) => {}
    }
    for helper in l.helpers.iter().flatten() {
        let found = match &helper.found {
            Some(path) => format!("found at {path}"),
            None => "not found".to_string(),
        };
        out.push_str(&format!(
            "  {}: {}\n",
            clean(&helper.program),
            clean(&found)
        ));
    }
    out
}

/// `doctor`: the repository's git directory, the store and the dependency file beside
/// it, each as it is without opening it for writing, and every language's indexer.
pub fn run(repo: &Repo, store_path: &Path, as_json: bool) -> Result<String, Failure> {
    let deps_path = SqliteDepsStore::path_beside(store_path);
    let mut languages: Vec<&sorcerer_leyline_lang::Language> =
        sorcerer_leyline_lang::all().iter().collect();
    languages.sort_by_key(|l| l.name);
    let report = DoctorJson {
        repository: repo.common_dir().display().to_string(),
        store: file_state(store_path, SqliteStore::probe(store_path)),
        dependency_file: file_state(&deps_path, SqliteDepsStore::probe(&deps_path)),
        languages: languages.iter().map(|l| language(l)).collect(),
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
    for (l, language) in report.languages.iter().zip(&languages) {
        let program_env = config_of(language).map(|c| c.program_env.as_str());
        out.push_str(&language_lines(l, program_env));
    }
    Ok(out)
}
