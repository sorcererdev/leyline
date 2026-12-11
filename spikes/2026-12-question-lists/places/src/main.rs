//! Spike: for each `users` question of a file, every candidate place of the kept table of
//! names with the list it falls in, as the library's `users` sorts it. The command line
//! prints the answer by definition and `elsewhere` by count; the measurement of the
//! design's section 8 needs each place. Throwaway; never ships. Runs no indexer.
//!
//! places -C <repository dir> --store <store.db> --at <revision> --questions <in.json>
//!        --out <out.json>
//!
//! `in.json`: a list of `{"id", "target", "scope": [path, ...]}` (an empty scope is the
//! whole tree).

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use sorcerer_leyline_deps::{Ask, Settled, Unavailable, candidates, config_of, places_at, target};
use sorcerer_leyline_history::{Options, Repo};
use sorcerer_leyline_store::SqliteDepsStore;
use serde_json::{Value, json};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("places: {e}");
            ExitCode::FAILURE
        }
    }
}

fn within(file: &str, path: &str) -> bool {
    path.is_empty()
        || file == path
        || file.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))
}

fn run() -> Result<(), String> {
    let mut found = std::collections::BTreeMap::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        found.insert(a.clone(), it.next().ok_or(format!("{a} needs a value"))?);
    }
    let arg = |k: &str| found.get(k).cloned().ok_or(format!("missing {k}"));
    let err = |e: &dyn std::fmt::Display| e.to_string();

    let repo = Repo::discover(&PathBuf::from(arg("-C")?)).map_err(|e| err(&e))?;
    let options = Options::default();
    let commit = repo.resolve(&arg("--at")?).map_err(|e| err(&e))?;
    let deps_path = SqliteDepsStore::path_beside(&PathBuf::from(arg("--store")?));
    let deps_dir = deps_path.parent().map(PathBuf::from).unwrap_or_default();
    let language = sorcerer_leyline_lang::by_name("python").ok_or("no language python")?;
    config_of(language).ok_or("python has no deps config")?;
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
    let had = places_at(&repo, &mut store, &deps_dir, &commit, language, &options, &ask, false)
        .map_err(|e| err(&e))?;
    let table = had.map_err(|why: Unavailable| format!("unavailable: {}", why.reason()))?;
    let places = &table.places;

    let text = std::fs::read_to_string(arg("--questions")?).map_err(|e| err(&e))?;
    let questions: Vec<Value> = serde_json::from_str(&text).map_err(|e| err(&e))?;
    let mut out = Vec::new();
    for q in &questions {
        let address = q["target"].as_str().ok_or("a question without a target")?;
        let Some(id) = places.id(address) else {
            out.push(json!({"id": q["id"], "target": address, "error": "no such definition"}));
            continue;
        };
        let ids = target(places, id);
        let scope: Vec<String> = q["scope"]
            .as_array()
            .map(|s| s.iter().filter_map(|p| p.as_str()).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.trim_end_matches('/').to_string())
            .collect();
        let inside = |file: &str| scope.is_empty() || scope.iter().any(|p| within(file, p));
        let mut rows = Vec::new();
        for n in candidates(places, &ids, &inside) {
            let name = &places.names[n as usize];
            let addresses = |defs: &[u32]| -> Vec<&str> {
                defs.iter().map(|&d| places.defs[d as usize].address.as_str()).collect()
            };
            let (list, detail) = match &name.what {
                Settled::Binds => continue,
                Settled::Defs(defs) if defs.is_empty() => ("remainder", json!("unresolved")),
                Settled::Defs(defs) if defs.iter().any(|d| ids.contains(d)) => {
                    ("answer", json!(addresses(defs)))
                }
                Settled::Defs(defs) => ("elsewhere", json!(addresses(defs))),
                Settled::Local => ("elsewhere", json!("local")),
                Settled::Outside { .. } => ("elsewhere", json!("outside")),
                Settled::Unresolved => ("remainder", json!("unresolved")),
                Settled::TurnedAway(defs) => ("remainder", json!({"turned away": addresses(defs)})),
                Settled::NoDefinitionRead => ("remainder", json!("no definition read")),
                Settled::OnNoName => ("remainder", json!("on no name")),
                Settled::FileNotCovered => ("remainder", json!("file not covered")),
            };
            rows.push(json!({
                "file": places.file_of(name).path,
                "line": name.line,
                "text": places.texts[name.text as usize],
                "in": places.defs[name.def as usize].address,
                "list": list,
                "detail": detail,
            }));
        }
        out.push(json!({"id": q["id"], "target": address, "places": rows}));
    }
    let body = serde_json::to_string(&out).map_err(|e| err(&e))?;
    std::fs::write(arg("--out")?, body).map_err(|e| err(&e))
}
