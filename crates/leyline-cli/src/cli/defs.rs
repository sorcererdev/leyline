//! `leyline defs`: a commit's definitions, those under a PATH when one is given, as a
//! table of addresses and kinds or as JSON.

use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::typed_path::EnvTypedPaths;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{DefJson, DefsJson, Skipped, defs_table, json};
use crate::domain::reports::defs::Defs;
use crate::error::Error;
use crate::usecases::defs::{Request, defs};

/// Opens the repository at the revision `at` and the store, asks the use case for the
/// definitions under `path` (as typed), and gives them in `format`: a table of
/// addresses and kinds, or JSON.
pub(crate) fn run(
    global: &GlobalOptions,
    path: Option<&str>,
    at: &str,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = Request {
        commit,
        typed_path: path.map(str::to_string),
    };
    let report = defs(
        &mut env.reading(&mut store),
        &EnvTypedPaths::new(&env),
        &request,
    )?;
    match format {
        Format::Text => Ok(table(&report)),
        Format::Json => Ok(json_answer(&env, &report)?),
    }
}

// ---- the answer's text ----

/// One line a definition: its address and its kind, in columns.
fn table(report: &Defs) -> String {
    let definitions: Vec<_> = report.definitions.iter().collect();
    defs_table(&definitions)
}

/// The commit as answers name it, the definitions, what indexing skipped, and the keys
/// of the working folder when the commit is the folder's.
fn json_answer(env: &Env, report: &Defs) -> Result<String, Error> {
    let summary = &report.summary;
    json(&DefsJson {
        commit: env.shown(&report.commit),
        definitions: report.definitions.iter().map(DefJson::new).collect(),
        skipped: Skipped {
            large: summary.skipped_large,
            non_utf8_paths: summary.skipped_non_utf8,
            symlinks: summary.skipped_symlinks,
            submodules: summary.skipped_submodules,
            ignored: summary.skipped_ignored,
        },
        folder: env.folder_keys(),
    })
}
