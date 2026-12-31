//! Formatting a Haskell file with `ormolu` changes no definition's name, kind, shape
//! or skeleton.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, Ready, analyze, normalized_text};

fn hs() -> &'static Ready {
    testing::ready("haskell")
}

/// The `ormolu` configurations each corpus file is formatted under. Ormolu has no
/// style options. With `ImportQualifiedPost` it moves `qualified` after the module
/// name, a known difference listed in `languages/haskell/SOURCES`.
const CONFIGS: &[&[&str]] = &[&[]];

/// Whether `ormolu` runs. When it does not: an error if `LEYLINE_REQUIRE_TOOLS` is
/// set, otherwise a notice.
fn ormolu_available() -> bool {
    let ok = Command::new("ormolu")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        assert!(
            std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
            "ormolu is not on the PATH and LEYLINE_REQUIRE_TOOLS is set"
        );
        eprintln!("notice: ormolu is not on the PATH; skipping the formatter test");
    }
    ok
}

fn ormolu(source: &str, args: &[&str]) -> String {
    let mut child = Command::new("ormolu")
        .args(["--no-cabal", "--no-dot-ormolu", "--color", "never"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ormolu runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "ormolu {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

type Row = (String, String, Hash, Hash);

fn rows(source: &str) -> Vec<Row> {
    analyze(hs(), source.as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.kind, d.shape, d.skeleton))
        .collect()
}

/// The normalised text of definition `name`, for failure messages.
fn text_of(source: &str, name: &str) -> String {
    let defs = analyze(hs(), source.as_bytes()).defs;
    match defs.iter().position(|d| d.name == name) {
        Some(i) => normalized_text(hs(), source.as_bytes(), i, Idents::Keep).unwrap(),
        None => format!("<no definition {name:?}>"),
    }
}

#[test]
fn ormolu_changes_no_definition() {
    if !ormolu_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/haskell");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "hs"))
        .collect();
    files.sort();
    assert!(files.len() >= 6, "the corpus has too few files");
    let mut failures = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap();
        let expected = rows(&source);
        for args in CONFIGS {
            let formatted = ormolu(&source, args);
            let got = rows(&formatted);
            if got == expected {
                continue;
            }
            let mut msg = format!("{} under {args:?}:\n", file.display());
            let names: Vec<_> = expected.iter().map(|r| r.0.clone()).collect();
            if got.iter().map(|r| &r.0).ne(names.iter()) {
                let got_names: Vec<_> = got.iter().map(|r| &r.0).collect();
                msg += &format!("  names {names:?}\n  became {got_names:?}\n");
            }
            for (e, g) in expected.iter().zip(&got) {
                if e != g && e.0 == g.0 {
                    msg += &format!(
                        "  {:?}\n    {}\n    {}\n",
                        e.0,
                        text_of(&source, &e.0),
                        text_of(&formatted, &e.0)
                    );
                }
            }
            failures.push(msg);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
