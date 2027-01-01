//! `leyline users`, `uses` and `reach`: each opens the repository, resolves the revision
//! (at `WORKTREE` the folder is read and said), asks its use case with the dependency
//! half, the store opened at its first need and the working folder on the disk, and gives
//! the answer as lines of text or as JSON.

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::sqlite_store_file::SqliteStoreFile;
use crate::adapters::typed_path::EnvTypedPaths;
use crate::cli::args::QuestionArgs;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::json;
use crate::cli::status_line::{lines, text};
use crate::domain::answer::Answer;
use crate::domain::clean::clean;
use crate::domain::folder_keys::WORKTREE;
use crate::domain::questions::lists::{Listing, Reaches};
use crate::error::Error;
use crate::usecases::deps_half::StoredTable;
use crate::usecases::questions::reach::{self, reach};
use crate::usecases::questions::tables::{Asked, At, TablesAsked};
use crate::usecases::questions::users::{self, users};
use crate::usecases::questions::uses::{self, uses};

/// `users TARGET [PATH]`: the definitions that use the one `target` names, in the files
/// under `path` when one is given.
pub(crate) fn run_users(
    global: &GlobalOptions,
    target: &str,
    path: Option<&str>,
    args: &QuestionArgs,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let request = users::Request {
        asked: asked(&mut env, args)?,
        target: target.to_string(),
        path: path.map(str::to_string),
    };
    let mut deps = env.dependency_half();
    let mut store = SqliteStoreFile::new(&env);
    let folder = DiskFolder::new(&env.repo, &env.options, env.grammars);
    let paths = EnvTypedPaths::new(&env);
    let answer = users(
        &env.view(),
        &mut deps.asking(),
        &mut store,
        &folder,
        &paths,
        &request,
    )?;
    write_list(&answer, args.remainder, format)
}

/// `uses TARGET`: what the definition `target` names uses.
pub(crate) fn run_uses(
    global: &GlobalOptions,
    target: &str,
    args: &QuestionArgs,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let request = uses::Request {
        asked: asked(&mut env, args)?,
        target: target.to_string(),
    };
    let mut deps = env.dependency_half();
    let mut store = SqliteStoreFile::new(&env);
    let folder = DiskFolder::new(&env.repo, &env.options, env.grammars);
    let answer = uses(
        &env.view(),
        &mut deps.asking(),
        &mut store,
        &folder,
        &request,
    )?;
    write_list(&answer, args.remainder, format)
}

/// `reach A B`: whether the definition `a` names reaches the one `b` names, and by which
/// chain.
pub(crate) fn run_reach(
    global: &GlobalOptions,
    a: &str,
    b: &str,
    args: &QuestionArgs,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let request = reach::Request {
        asked: asked(&mut env, args)?,
        a: a.to_string(),
        b: b.to_string(),
    };
    let mut deps = env.dependency_half();
    let mut store = SqliteStoreFile::new(&env);
    let folder = DiskFolder::new(&env.repo, &env.options, env.grammars);
    let answer = reach(
        &env.view(),
        &mut deps.asking(),
        &mut store,
        &folder,
        &request,
    )?;
    match format {
        Format::Json => Ok(json(&answer.map(reach_json))?),
        Format::Text => Ok(text(&answer, &reach_body(&answer.answer), args.remainder)),
    }
}

/// What every question is asked besides its targets: the revision resolved, as the first
/// thing done once the repository is open (at `WORKTREE`, the folder read and said), and
/// the options of `args`.
pub(crate) fn asked(env: &mut Env, args: &QuestionArgs) -> Result<Asked, Failure> {
    let at = if args.at == WORKTREE {
        At::Folder(env.resolve(WORKTREE)?)
    } else {
        At::Commit(env.repo.resolve(&args.at).map_err(Error::from)?)
    };
    Ok(Asked {
        at,
        typed: args.at.clone(),
        tables: TablesAsked {
            stored: if args.fresh {
                StoredTable::Ignored
            } else {
                StoredTable::MayAnswer
            },
            indexer_budget: args.indexer_budget,
        },
        listing: if args.all {
            Listing::Every
        } else {
            Listing::UpToTheLimit
        },
    })
}

/// The answer of `users` or `uses` in `format`: the JSON, or a line for each address, the
/// places not settled when `remainder` (`--remainder`), and the status line.
pub(crate) fn write_list(
    answer: &Answer<Vec<String>>,
    remainder: bool,
    format: Format,
) -> Result<String, Failure> {
    match format {
        Format::Json => Ok(json(answer)?),
        Format::Text => Ok(text(answer, &lines(&answer.answer), remainder)),
    }
}

// ---- the words of `reach` ----

/// What `reach` answers, as its JSON writes it.
#[derive(serde::Serialize)]
struct ReachJson {
    /// `yes` or `no`.
    answer: &'static str,
    /// From `a` to `b`, consecutive equal addresses once; empty for a `no`.
    chain: Vec<String>,
    /// How many definitions were reached: every one for a `no`; for a `yes`, those
    /// reached when the chain was found.
    reached: u32,
}

/// The JSON of what `reach` answers: `yes` when it reaches, else `no`.
fn reach_json(reaches: Reaches) -> ReachJson {
    ReachJson {
        answer: if reaches.reaches { "yes" } else { "no" },
        chain: reaches.chain,
        reached: reaches.reached,
    }
}

/// The first lines of the text of `reach`: `yes` and the chain, each address made safe
/// and joined by ` -> `; or `no`.
fn reach_body(reaches: &Reaches) -> String {
    if !reaches.reaches {
        return "no\n".to_string();
    }
    let chain: Vec<String> = reaches.chain.iter().map(|a| clean(a)).collect();
    format!("yes\n{}\n", chain.join(" -> "))
}
