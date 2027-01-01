//! Leyline's recorded grammar revisions against the core's pins. The tests load grammars
//! the core fetched and compiled at its own pinned commits (`scripts/test-grammars.sh`),
//! so a revision written in a language's `SOURCES` that the core does not pin would be a
//! grammar the tests never see. No network: the core's language data is built into it.

use std::path::PathBuf;

use sorcerer_core::domain::language::{GrammarSource, Languages};

/// The core's pinned revision of each of Leyline's languages' grammars.
fn pins() -> Vec<(String, String)> {
    let empty = tempfile::tempdir().unwrap();
    let languages = Languages::assemble(empty.path(), &[]).unwrap();
    sorcerer_leyline_lang::all()
        .iter()
        .map(|ours| {
            let name = ours.name.to_string();
            let theirs = languages
                .get(&name)
                .unwrap_or_else(|| panic!("the core does not ship {name}"));
            match &theirs.grammar {
                GrammarSource::Git { rev, .. } => (name, rev.clone()),
                other => panic!("the core's grammar for {name} is not a git pin: {other:?}"),
            }
        })
        .collect()
}

/// The 40 hex digits after `revision ` in the `Grammar:` entry of a SOURCES file: that line
/// and the indented lines that follow it.
fn written_revision(name: &str) -> Option<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../languages")
        .join(name)
        .join("SOURCES");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let mut entry = String::new();
    let mut lines = text.lines().skip_while(|l| !l.starts_with("Grammar:"));
    entry.push_str(lines.next()?);
    for line in lines.take_while(|l| l.starts_with("  ")) {
        entry.push(' ');
        entry.push_str(line.trim());
    }
    let after = entry.split("revision ").nth(1)?;
    let digits: String = after.chars().take_while(char::is_ascii_hexdigit).collect();
    (digits.len() == 40).then_some(digits)
}

#[test]
fn every_language_is_shipped_by_the_core() {
    // `pins` panics on a language the core lacks or one that is not a git pin.
    assert_eq!(pins().len(), sorcerer_leyline_lang::all().len());
}

#[test]
fn each_sources_file_names_the_cores_revision() {
    let wrong: Vec<String> = pins()
        .into_iter()
        .filter_map(|(name, pinned)| {
            let written = written_revision(&name);
            (written.as_deref() != Some(pinned.as_str())).then(|| {
                format!("languages/{name}/SOURCES says {written:?}, the core pins {pinned}")
            })
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
