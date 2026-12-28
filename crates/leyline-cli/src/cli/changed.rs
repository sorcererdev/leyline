//! `leyline changed A B [PATH]`: the fourth history question, in the answer's shape
//! (design 6.3), as text or as JSON.

use serde::Serialize;

use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::typed_path::repo_path;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::history_questions::write;
use crate::cli::lineage::guess_suffix;
use crate::cli::render::clean;
use crate::domain::reports::changed::ChangedItem;
use crate::domain::revision::Revision;
use crate::error::Error;
use crate::usecases::changed::{self, Under, changed};

/// `leyline changed A B [PATH]`: opens the repository, takes the revisions and the path
/// ([`asked`]), opens the store, asks the use case what changed between the two
/// revisions under the path, and gives it in `format`: in text, one line an item, `-` for
/// none.
pub(crate) fn run(
    global: &GlobalOptions,
    a: &str,
    b: &str,
    path: Option<&str>,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let request = asked(&mut env, a, b, path)?;
    let mut store = env.open_store()?;
    let found = changed(&mut env.reading(&mut store), &request)?;
    let items: Vec<ChangedItemJson> = found.items.iter().map(item_json).collect();
    let answer = found.answer(env.repo.folder(), items);
    write(&answer, changed_lines(&found.items), format)
}

/// What `changed A B [PATH]` is asked, as `city` asks it too: `WORKTREE` as `a` refused,
/// then the path made one from the root (the root is as no path), then `a` resolved, then
/// `b` (at `WORKTREE`, the folder read and said).
pub(crate) fn asked(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
) -> Result<changed::Request, Error> {
    Env::refuse_worktree(a)?;
    let under = match path {
        Some(typed) => {
            let from_root = repo_path(env, typed)?;
            (!from_root.is_empty()).then(|| Under {
                typed: typed.to_string(),
                from_root,
            })
        }
        None => None,
    };
    let from = Revision {
        commit: env.resolve(a)?,
        typed: a.to_string(),
    };
    let to = Revision {
        commit: env.resolve(b)?,
        typed: b.to_string(),
    };
    Ok(changed::Request { from, to, under })
}

/// A definition `changed` lists, and how it changed, as its JSON writes it.
#[derive(Serialize)]
struct ChangedItemJson {
    /// At the second revision; at the first for a removal.
    address: String,
    /// At the first revision, when it differs.
    from: Option<String>,
    kind: String,
    change: &'static str,
    guess: Option<f64>,
}

fn item_json(i: &ChangedItem) -> ChangedItemJson {
    ChangedItemJson {
        address: i.address.clone(),
        from: i.from.clone(),
        kind: i.kind.clone(),
        change: i.change.as_str(),
        guess: i.guess,
    }
}

/// The text lines of `changed`, one for each item, or `-` for none.
fn changed_lines(items: &[ChangedItem]) -> String {
    let mut body = String::new();
    for i in items {
        let mut line = format!("{}  {}", i.change.as_str(), i.address);
        if i.kind == "module" {
            line.push_str(" (module)");
        }
        if let Some(from) = &i.from {
            line.push_str(&format!(" (was {from})"));
        }
        line.push_str(&guess_suffix(i.guess));
        body.push_str(&format!("{}\n", clean(&line)));
    }
    if items.is_empty() {
        body.push_str("-\n");
    }
    body
}
