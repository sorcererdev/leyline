//! Builds the grammars the tests load: for each of Leyline's languages, in name order, asks
//! the core to put the grammar's library into a cache folder (fetching the commit it pins
//! with git and compiling it with a C compiler, unless the library is already there), and
//! loads it to see that it works. One line a language says how it got there.
//!
//! Usage: leyline-test-grammars OUT_DIR   (`scripts/test-grammars.sh` runs it). The tests
//! find the libraries through `LEYLINE_GRAMMARS`, which names OUT_DIR. It exits 1, naming
//! the first language that failed.

use std::path::PathBuf;
use std::process::ExitCode;

use sorcerer_core::adapters::grammar::{GrammarCache, load};
use sorcerer_core::domain::language::{GrammarObtained, Languages};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(out), None) = (args.next(), args.next()) else {
        eprintln!("usage: leyline-test-grammars OUT_DIR");
        return ExitCode::from(2);
    };
    match build(PathBuf::from(out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("leyline-test-grammars: {why}");
            ExitCode::FAILURE
        }
    }
}

fn build(out: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    // A folder with no `.sorcerer/languages` in it: the languages the core ships, alone.
    let here = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shipped = Languages::assemble(here.path(), &[]).map_err(|e| e.to_string())?;
    let cache = GrammarCache::at(out);
    for ours in sorcerer_leyline_lang::all() {
        let name = ours.name;
        let language = shipped
            .get(name)
            .ok_or_else(|| format!("{name}: the core does not ship it"))?;
        let (_, obtained) = load(&cache, name, &language.grammar, language.grammar_origin())
            .map_err(|e| format!("{name}: {e}"))?;
        match obtained {
            GrammarObtained::Cached => println!("{name}: there"),
            GrammarObtained::Built { compiler } => println!("{name}: built with {compiler}"),
            GrammarObtained::Downloaded => println!("{name}: downloaded"),
        }
    }
    Ok(())
}
