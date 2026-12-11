//! Spike: dump every name of every definition of a revision's Python dependency half,
//! with what the engine says it is, as JSON lines. Throwaway; never ships.
//!
//! dump -C <repository dir> --store <store.db> --at <revision> --out <file.jsonl>

use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::{Ask, Unavailable, Use, config_of, deps_at};
use sorcerer_leyline_history::{Options, Repo};
use sorcerer_leyline_lang::{Budget, parse_file};
use sorcerer_leyline_store::SqliteDepsStore;
use serde_json::{Value, json};

struct Args {
    dir: PathBuf,
    store: PathBuf,
    at: String,
    out: PathBuf,
}

fn args() -> Result<Args, String> {
    let mut dir = None;
    let mut store = None;
    let mut at = None;
    let mut out = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "-C" => dir = Some(PathBuf::from(val()?)),
            "--store" => store = Some(PathBuf::from(val()?)),
            "--at" => at = Some(val()?),
            "--out" => out = Some(PathBuf::from(val()?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        dir: dir.ok_or("missing -C")?,
        store: store.ok_or("missing --store")?,
        at: at.unwrap_or_else(|| "HEAD".to_string()),
        out: out.ok_or("missing --out")?,
    })
}

/// 1-based line and column (in bytes) of `byte` given the line starts.
fn line_col(starts: &[usize], byte: usize) -> (usize, usize) {
    let line = starts.partition_point(|&s| s <= byte);
    (line, byte - starts[line - 1] + 1)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dump: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let started = Instant::now();
    let a = args()?;
    let err = |e: &dyn std::fmt::Display| e.to_string();

    // As `Env::new`, with default options.
    let repo = Repo::discover(&a.dir).map_err(|e| err(&e))?;
    let options = Options::default();
    let commit = repo.resolve(&a.at).map_err(|e| err(&e))?;
    let deps_path = SqliteDepsStore::path_beside(&a.store);
    let deps_dir = match deps_path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };

    // As `language_half`, with `run: false`.
    let language = sorcerer_leyline_lang::by_name("python").ok_or("no language python")?;
    let config = config_of(language).ok_or("python has no deps config")?;
    if !deps_path.exists() {
        let why = match sorcerer_leyline_deps::find(config) {
            Ok(_) => Unavailable::NotStored,
            Err(not_found) => not_found,
        };
        return Err(format!("dependency half unavailable: {}", why.reason()));
    }
    let mut store = SqliteDepsStore::open(&deps_path).map_err(|e| err(&e))?;
    let on_run = || {};
    let ask = Ask {
        run: false,
        budget: Duration::from_secs(600),
        renames: None,
        find: &sorcerer_leyline_deps::find,
        on_run: &on_run,
    };
    let half = deps_at(&repo, &mut store, &deps_dir, &commit, language, &options, &ask)
        .map_err(|e| err(&e))?;
    let deps = half.map_err(|why| format!("dependency half unavailable: {}", why.reason()))?;
    eprintln!("half loaded in {:.1}s", started.elapsed().as_secs_f64());

    // Parse every file again, as `derive` does, for the names' ranges.
    let sources: Vec<Vec<u8>> = deps
        .files
        .iter()
        .map(|(_, blob)| repo.read_blob(blob).map_err(|e| err(&e)))
        .collect::<Result<_, _>>()?;
    let parsed: Vec<_> = sources
        .iter()
        .map(|s| {
            parse_file(language, s, Budget::seconds(options.file_budget_seconds))
                .map_err(|_| "a file went over its budget".to_string())
        })
        .collect::<Result<_, _>>()?;
    let line_starts: Vec<Vec<usize>> = sources
        .iter()
        .map(|s| {
            std::iter::once(0)
                .chain(s.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1))
                .collect()
        })
        .collect();

    let graph = &deps.graph;
    let file = std::fs::File::create(&a.out).map_err(|e| format!("{}: {e}", a.out.display()))?;
    let mut out = BufWriter::new(file);
    let mut line = |v: Value| -> Result<(), String> {
        serde_json::to_writer(&mut out, &v).map_err(|e| err(&e))?;
        out.write_all(b"\n").map_err(|e| err(&e))
    };
    line(json!({
        "kind": "meta",
        "commit": commit.0.to_hex(),
        "files": deps.files.len(),
        "defs": graph.defs.len(),
        "off_leaf": graph.off_leaf,
        "indexer": deps.indexer.name,
        "version": deps.indexer.version,
    }))?;

    let (mut names_total, mut unresolved_total, mut name_lines) = (0u64, 0u64, 0u64);
    let mut mismatches = 0u64;
    for (d, gdef) in graph.defs.iter().enumerate() {
        let f = gdef.file as usize;
        let i = gdef.index as usize;
        let path = &deps.files[f].0;
        let pf = &parsed[f];
        let src = &sources[f];
        let def = &pf.defs().defs[i];
        line(json!({
            "kind": "def",
            "id": d,
            "address": gdef.address,
            "file": path,
            "index": i,
            "start_line": def.start_line,
            "end_line": def.end_line,
            "start": def.start_byte,
            "end": def.end_byte,
        }))?;
        let names = pf
            .names(i, &config.binds)
            .map_err(|_| "names over budget".to_string())?
            .unwrap_or_default();
        let gnames = &graph.names[d];
        let n_written = names.iter().filter(|n| n.written).count();
        if n_written != gnames.written.len() || names.len() - n_written != gnames.hidden.len() {
            mismatches += 1;
            eprintln!(
                "count mismatch at {}: parsed {}w/{}h, graph {}w/{}h",
                gdef.address,
                n_written,
                names.len() - n_written,
                gnames.written.len(),
                gnames.hidden.len()
            );
            continue;
        }
        // The graph keeps written names in walk order (= source order of the written
        // ones) with ranges and hidden ones in source order without; `classify` pushes
        // each name of `names()` to one or the other by `written`, so walking `names()`
        // and taking the next of the matching list pairs them.
        let (mut w, mut h) = (gnames.written.iter(), gnames.hidden.iter());
        for n in &names {
            let u = if n.written {
                let (range, u) = w.next().expect("counted");
                if *range != n.range {
                    mismatches += 1;
                    eprintln!("range mismatch at {}: {:?} vs {:?}", gdef.address, range, n.range);
                }
                u
            } else {
                h.next().expect("counted")
            };
            let (ln, col) = line_col(&line_starts[f], n.range.start);
            let before = if n.range.start == 0 {
                String::new()
            } else {
                String::from_utf8_lossy(&src[n.range.start - 1..n.range.start]).into_owned()
            };
            let mut v = json!({
                "kind": "name",
                "def": d,
                "file": path,
                "start": n.range.start,
                "end": n.range.end,
                "line": ln,
                "col": col,
                "text": String::from_utf8_lossy(&src[n.range.clone()]),
                "hidden": !n.written,
                "before": before,
            });
            let kind = match u {
                Use::Binds => "binds",
                Use::Local(k) => {
                    v["local"] = json!(k);
                    "local"
                }
                Use::Defs(ids) => {
                    v["defs"] = json!(ids);
                    "defs"
                }
                Use::Outside(s) => {
                    v["outside"] = json!(s);
                    "outside"
                }
                Use::Text => "text",
                Use::Unresolved => "unresolved",
            };
            v["use"] = json!(kind);
            if !matches!(u, Use::Binds) {
                names_total += 1;
                if matches!(u, Use::Unresolved) {
                    unresolved_total += 1;
                }
            }
            name_lines += 1;
            line(v)?;
        }
    }
    drop(line);
    out.flush().map_err(|e| err(&e))?;

    let (gn, gu) = graph.totals();
    eprintln!(
        "names not binds {names_total} (engine {gn}), unresolved {unresolved_total} (engine {gu}), \
         name lines {name_lines}, mismatches {mismatches}, {:.1}s",
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
