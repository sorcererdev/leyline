//! Spike: every edge of a revision's stored Python dependency half, one a line:
//! `<user address>\t<used address>\t<index|recovered>`. An edge is `recovered` when the
//! user reaches the used definition only through names the engine resolved by its own
//! lookup; `index` otherwise. Lines that start with `#` give the files not covered.
//! Reads what is stored; runs no indexer. Throwaway; never ships.
//!
//! edges -C <repository dir> --store <store.db> --at <revision>

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sorcerer_leyline_deps::{Ask, config_of, deps_at};
use sorcerer_leyline_history::{Options, Repo};
use sorcerer_leyline_store::SqliteDepsStore;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("edges: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let (mut dir, mut store, mut at) = (None, None, None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "-C" => dir = Some(PathBuf::from(val()?)),
            "--store" => store = Some(PathBuf::from(val()?)),
            "--at" => at = Some(val()?),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let repo = Repo::discover(&dir.ok_or("missing -C")?).map_err(|e| err(&e))?;
    let options = Options::default();
    let commit = repo.resolve(&at.ok_or("missing --at")?).map_err(|e| err(&e))?;
    let deps_path = SqliteDepsStore::path_beside(&store.ok_or("missing --store")?);
    let deps_dir = deps_path.parent().map(PathBuf::from).unwrap_or_default();
    let language = sorcerer_leyline_lang::by_name("python").ok_or("no such language")?;
    config_of(language).ok_or("the language has no deps config")?;
    let mut store = SqliteDepsStore::open(&deps_path).map_err(|e| err(&e))?;
    let (on_run, on_again) = (|| {}, |_: &str| {});
    let ask = Ask {
        run: false,
        budget: Duration::from_secs(600),
        renames: None,
        find: &sorcerer_leyline_deps::find,
        on_run: &on_run,
        on_again: &on_again,
        leave_out: &[],
    };
    let deps = deps_at(&repo, &mut store, &deps_dir, &commit, language, &options, &ask)
        .map_err(|e| err(&e))?
        .map_err(|why| why.reason())?;
    for f in &deps.not_covered {
        println!("# not covered: {}\t{}", f.path, f.why);
    }
    let graph = &deps.graph;
    println!("# files {} definitions {}", deps.files.len(), graph.defs.len());
    for (d, uses) in graph.uses.iter().enumerate() {
        let recovered: BTreeSet<_> = graph.recovered_uses[d].iter().collect();
        for u in uses {
            let kind = if recovered.contains(u) { "recovered" } else { "index" };
            println!("{}\t{}\t{kind}", graph.defs[d].address, graph.defs[*u as usize].address);
        }
    }
    Ok(())
}
