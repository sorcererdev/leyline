//! `leyline users`, `uses` and `reach`: the three dependency questions, each answered
//! from the table of every name of the revision (design 6.2), with the places it could
//! not settle. Asked of the working folder, each is answered from HEAD's table, with
//! the definitions edited since that the answer cannot speak for.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::{Places, Reach, reached, target, uses, without_ordinals};

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::adapters::sqlite_store_file::SqliteStoreFile;
use crate::cli::args::QuestionArgs;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::question::{asked, write_list};
use crate::cli::render::{clean, json};
use crate::cli::status_line::text;
use crate::domain::answer::{Answer, Elsewhere, NOT_COVERED};
use crate::domain::file_not_covered::files_not_covered;
use crate::domain::questions::lists::{
    IMPLIED_USES, Listing, ListsOf, REACH_WHOLE, USES_WHOLE, answer, chain_addresses, holds_others,
    no_lists, no_table, places_of, reach_between, reach_from, remainder, table_of,
};
use crate::domain::questions::tables::{Found, Tables, Target};
use crate::domain::questions::view::View;
use crate::usecases::questions::tables::{answered_from, find_target};

/// The question asked.
pub enum Question<'a> {
    Uses { target: &'a str },
    Reach { a: &'a str, b: &'a str },
}

pub fn run(env: &mut Env, question: Question, args: &QuestionArgs) -> Result<String, Failure> {
    let asked = asked(env, args)?;
    let env = &*env;
    let mut deps = env.dependency_half();
    let mut store = SqliteStoreFile::new(env);
    let disk = DiskFolder::new(&env.repo, &env.options);
    let view = env.view();
    let from = answered_from(&view, &mut deps.asking(), &mut store, &disk, &asked)?;
    let mut find = |target: &str| find_target(&view, &mut store, &from, target);
    match question {
        Question::Uses { target } => uses_of(&from.tables, &find(target)?, &from.view, args),
        Question::Reach { a, b } => {
            let a = find(a)?;
            let b = find(b)?;
            reach_of(&from.tables.tables, &a, &b, &from.view, args)
        }
    }
}

/// `uses` of `target`.
fn uses_of(
    tables: &Tables,
    target: &Target,
    view: &View,
    args: &QuestionArgs,
) -> Result<String, Failure> {
    let empty = no_table();
    let places = table_of(tables, target, view, &empty);
    let mut notes = Vec::new();
    let lists = match target.found {
        Some(f) => {
            let whole = self::target(places, f.def);
            let lists = uses(places, &whole);
            if holds_others(places, &whole) {
                notes.push(USES_WHOLE.to_string());
            }
            if !lists.implied.is_empty() {
                notes.push(IMPLIED_USES.to_string());
            }
            lists
        }
        None => no_lists(),
    };
    let of = ListsOf {
        question: "uses",
        places,
        here: &target.here,
        view,
        listing: listing(args),
    };
    let mut answer = answer(&of, &lists, None, notes);
    if let Some(w) = &view.folder {
        let mut edited = w.edited_of(w.within(&target.here));
        if target.found.is_none() {
            edited.insert(target.here.clone());
        }
        view.finish(&mut answer, edited);
    }
    write_list(&answer, args.remainder, Format::from_json_flag(args.json))
}

/// How many places an answer lists, as `--all` says.
fn listing(args: &QuestionArgs) -> Listing {
    if args.all {
        Listing::Every
    } else {
        Listing::UpToTheLimit
    }
}

/// What `reach` answers.
#[derive(serde::Serialize)]
struct ReachAnswer {
    /// `yes` or `no`.
    answer: &'static str,
    /// From `a` to `b`, consecutive equal addresses once; empty for a `no`.
    chain: Vec<String>,
    /// How many definitions were reached: every one for a `no`; for a `yes`, those
    /// reached when the chain was found.
    reached: u32,
}

/// Whether `a` reaches `b`, as [`reach_between`] says. A target new in the working
/// folder has nothing at HEAD: the answer is `no`, from what `a` reaches when it is at
/// HEAD.
fn reach_of(
    tables: &[Places],
    a: &Target,
    b: &Target,
    view: &View,
    args: &QuestionArgs,
) -> Result<String, Failure> {
    let empty = no_table();
    let places = match (a.found, b.found) {
        (Some(f), _) | (None, Some(f)) => &tables[f.table],
        (None, None) => &empty,
    };
    let (r, mut notes) = match (a.found, b.found) {
        (Some(fa), Some(fb)) => reach_between(tables, fa, fb),
        (Some(fa), None) => (reach_from(places, fa.def), Vec::new()),
        (None, _) => (
            Reach {
                chain: None,
                reached: 0,
                unsettled: 0,
                named: Vec::new(),
                files_not_read: 0,
                complete: true,
            },
            Vec::new(),
        ),
    };
    let holds = |f: Option<Found>| {
        f.is_some_and(|f| holds_others(&tables[f.table], &target(&tables[f.table], f.def)))
    };
    if holds(a.found) || holds(b.found) {
        notes.push(REACH_WHOLE.to_string());
    }
    let chain = chain_addresses(places, r.chain.as_deref().unwrap_or_default(), view);
    let placed = places_of(places, &r.named, view);
    let named_left_out = (r.named.len() - placed.len()) as u32;
    let mut answer = Answer {
        question: "reach",
        target: format!(
            "{} -> {}",
            without_ordinals(&a.here),
            without_ordinals(&b.here)
        ),
        at: view.at.clone(),
        answer: ReachAnswer {
            answer: if r.chain.is_some() { "yes" } else { "no" },
            chain,
            reached: r.reached,
        },
        complete: r.complete,
        remainder: remainder(r.unsettled - named_left_out, placed, listing(args)),
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within: None,
        files_not_read: r.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: false,
        shallow: false,
        folder: None,
        edited: None,
        inputs_changed: None,
    };
    if let Some(w) = &view.folder {
        // For a `yes`, the definitions on the chain; for a `no`, those reached.
        let on_the_way = match (&r.chain, a.found) {
            (Some(chain), _) => chain.clone(),
            (None, Some(fa)) => reached(places, &target(places, fa.def)),
            (None, None) => Vec::new(),
        };
        // Each of them with what is inside it in the folder, and `A`'s whole: a
        // definition added inside one is a way on that HEAD's table does not have.
        let on_the_way: BTreeSet<String> = on_the_way
            .iter()
            .filter_map(|&d| view.here(&places.defs[d as usize].address))
            .chain([a.here.clone()])
            .collect();
        let mut edited = w.edited_of(on_the_way.iter().flat_map(|here| w.within(here)));
        for t in [a, b] {
            if t.found.is_none() {
                edited.insert(t.here.clone());
            }
        }
        // For a `no`, `B` when its address differs from HEAD's: a name of the new
        // address may now reach it.
        if r.chain.is_none()
            && let Some(fb) = b.found
            && tables[fb.table].defs[fb.def as usize].address != b.here
        {
            edited.insert(b.here.clone());
        }
        view.finish(&mut answer, edited);
    }
    if args.json {
        return Ok(json(&answer)?);
    }
    let body = match answer.answer.answer {
        "yes" => {
            let chain: Vec<String> = answer.answer.chain.iter().map(|a| clean(a)).collect();
            format!("yes\n{}\n", chain.join(" -> "))
        }
        _ => "no\n".to_string(),
    };
    Ok(text(&answer, &body, args.remainder))
}
