//! `leyline city A B [PATH]`: the description of what changed between two revisions, as
//! JSON on stdout, or as a page and its description written to the disk.

use std::path::Path;

use sorcerer_leyline_city::domain::page::page;

use crate::adapters::city_description::{Asked, described};
use crate::adapters::disk_pages::{Written, pages_dir, write_both};
use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::json_text::description_json;
use crate::adapters::live::{self, Handed, Stopping, Watch};
use crate::cli::failure::{Failure, words};
use crate::cli::format::Format;
use crate::cli::run::{SIGNALLED, STOP_PATIENCE};
use crate::domain::clean::clean;
use crate::error::Error;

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
    let text =
        description_json(&description).map_err(|why| Error::DescriptionNotSerialised { why })?;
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

/// The two lines that say where the page and its description were written.
fn wrote(written: &Written) -> String {
    format!(
        "wrote {}\nwrote {}\n",
        clean(&written.page.display().to_string()),
        clean(&written.description.display().to_string())
    )
}
