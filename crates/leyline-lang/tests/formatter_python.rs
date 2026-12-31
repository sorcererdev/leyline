//! Formatting a Python file with `ruff format`, under several configurations, changes
//! no definition's name, kind, shape or skeleton.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, Ready, analyze, normalized_text};

fn py() -> &'static Ready {
    testing::ready("python")
}

/// The `ruff format` configurations each corpus file is formatted under.
const CONFIGS: &[&[&str]] = &[
    &[],
    &["--line-length", "40"],
    &["--line-length", "200"],
    &[
        "--config",
        "format.quote-style = 'single'",
        "--config",
        "format.skip-magic-trailing-comma = true",
    ],
];

/// Whether `ruff` runs. When it does not: an error if `LEYLINE_REQUIRE_TOOLS` is set,
/// otherwise a notice.
fn ruff_available() -> bool {
    let ok = Command::new("ruff")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        assert!(
            std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
            "ruff is not on the PATH and LEYLINE_REQUIRE_TOOLS is set"
        );
        eprintln!("notice: ruff is not on the PATH; skipping the formatter test");
    }
    ok
}

fn ruff_format(source: &str, args: &[&str]) -> String {
    let mut child = Command::new("ruff")
        .args(["format", "--isolated", "--stdin-filename", "x.py"])
        .args(args)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ruff runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "ruff format {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

type Row = (String, String, Hash, Hash);

fn rows(source: &str) -> Vec<Row> {
    analyze(py(), source.as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.kind, d.shape, d.skeleton))
        .collect()
}

/// The normalised text of definition `name`, for failure messages.
fn text_of(source: &str, name: &str) -> String {
    let defs = analyze(py(), source.as_bytes()).defs;
    match defs.iter().position(|d| d.name == name) {
        Some(i) => normalized_text(py(), source.as_bytes(), i, Idents::Keep).unwrap(),
        None => format!("<no definition {name:?}>"),
    }
}

#[test]
fn ruff_format_changes_no_definition() {
    if !ruff_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/python");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    files.sort();
    assert!(files.len() >= 6, "the corpus has too few files");
    let mut failures = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap();
        let expected = rows(&source);
        for args in CONFIGS {
            let formatted = ruff_format(&source, args);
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
