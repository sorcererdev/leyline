//! `leyline city A B [PATH]`: the description of what changed between two revisions, as
//! JSON on stdout, or as a page and its description written to the disk.

use std::path::Path;

use sorcerer_leyline_city::domain::describe::Description;
use sorcerer_leyline_city::domain::page::page;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::disk_pages::{Written, pages_dir, write_both};
use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::live::{self, Handed, Stopping, Watch};
use crate::cli::changed::asked;
use crate::cli::failure::{Failure, words};
use crate::cli::format::Format;
use crate::cli::render::{clean, json};
use crate::cli::run::{SIGNALLED, STOP_PATIENCE};
use crate::domain::deps_request::DepsArgs;
use crate::error::Error;
use crate::usecases::city::{self, CodeLimit, city};

/// What the command line asks of `city`, but for the two revisions and where a page goes.
pub(crate) struct Asked<'a> {
    /// Only definitions whose file, at either revision, is this file or under this
    /// directory, as typed.
    pub(crate) path: Option<&'a str>,
    /// How the reach is asked (`--deps`); none when it is not.
    pub(crate) deps: Option<&'a DepsArgs>,
    /// Whether the code is carried (`--no-code`), and up to how many bytes.
    pub(crate) code_limit: CodeLimit,
}

/// `leyline city A B [PATH] [--out DIR] [--json] [--deps] [--no-code | --code-limit
/// BYTES]`: opens the repository, asks the use case for the description, makes its JSON,
/// and gives it on stdout in `Format::Json`; otherwise builds the page and writes both
/// in `out`, or in `city` beside the store file, and says where. A half that cannot be
/// had, and code over the limit, fail the command before anything is written.
pub(crate) fn run(
    global: &GlobalOptions,
    a: &str,
    b: &str,
    asked: &Asked<'_>,
    out: Option<&Path>,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let description = described(&mut env, a, b, asked)?;
    let text = json(&description)?;
    match format {
        Format::Json => Ok(text),
        Format::Text => {
            let page = page(&description);
            let written = write_both(&pages_dir(out, &env.store_path), &page, &text)?;
            Ok(wrote(&written))
        }
    }
}

/// `leyline city --watch [PATH] [--port PORT] [--deps] [--no-code | --code-limit
/// BYTES]`: runs the live city, handing it the words it says while it runs and how a
/// second interrupt ends the process, until it is stopped; nothing more on stdout then.
/// The address line is printed by the live city, before it serves.
pub(crate) fn watch(global: &GlobalOptions, watch: &Watch<'_>) -> Result<String, Failure> {
    let handed = Handed {
        words,
        address_line,
        stopping: Stopping {
            patience: STOP_PATIENCE,
            signalled: SIGNALLED,
        },
    };
    live::run(global, watch, &handed)?;
    Ok(String::new())
}

/// The line that gives the live city's address: on the loopback address, at `port`,
/// with the token, `http://127.0.0.1:8123/?t=0123abcd…`.
fn address_line(port: u16, token: &str) -> String {
    format!("http://127.0.0.1:{port}/?t={token}")
}

/// The description's JSON text, as `city --json` prints it: what the live city's answer
/// (`live/answer.rs`) asks of `env`, which it opened and gave the folder it read.
pub(crate) fn description_json(
    env: &mut Env,
    a: &str,
    b: &str,
    asked: &Asked<'_>,
) -> Result<String, Error> {
    let description = described(env, a, b, asked)?;
    json(&description).map_err(|why| Error::DescriptionNotSerialised { why })
}

/// What the use case is asked ([`request`]), then the store opened, then the description
/// it makes with the dependency half and the working folder on the disk.
fn described(env: &mut Env, a: &str, b: &str, asked: &Asked<'_>) -> Result<Description, Error> {
    let request = request(env, a, b, asked)?;
    let mut store = env.open_store()?;
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options);
    city(
        &mut env.reading(&mut store),
        &mut half.asking(),
        &folder,
        &request,
    )
}

/// What `city` is asked. With `--deps`, before the store or an indexer is asked
/// anything: `WORKTREE` as `a` refused, `a` resolved, then `b` (at `WORKTREE` the folder
/// read and said), and the folder refused unless `a` is the commit it stands on. Then
/// what `changed` is asked ([`asked`]: the path first, then the revisions).
fn request<'a>(
    env: &mut Env,
    a: &str,
    b: &str,
    asked_of_city: &Asked<'a>,
) -> Result<city::Request<'a>, Error> {
    if asked_of_city.deps.is_some() {
        Env::refuse_worktree(a)?;
        let from = env.resolve(a)?;
        env.resolve(b)?;
        if env.repo.folder().is_some_and(|folder| folder.base != from) {
            return Err(Error::FolderNotOn);
        }
    }
    Ok(city::Request {
        changed: asked(env, a, b, asked_of_city.path)?,
        deps: asked_of_city.deps,
        code_limit: asked_of_city.code_limit,
    })
}

/// The two lines that say where the page and its description were written.
fn wrote(written: &Written) -> String {
    format!(
        "wrote {}\nwrote {}\n",
        clean(&written.page.display().to_string()),
        clean(&written.description.display().to_string())
    )
}
