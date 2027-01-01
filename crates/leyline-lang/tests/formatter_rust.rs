//! Formatting a Rust file with `rustfmt` at two other line widths changes no
//! definition's name or kind. Only comments and layout are normalised, so a definition
//! whose text `rustfmt` changes in another way (a trailing comma added or removed when
//! a list is wrapped or joined) has another shape: those are an exact list here.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, Ready, analyze, normalized_text};

fn rs() -> &'static Ready {
    testing::ready("rust")
}

/// The widths each corpus file is formatted at; the files are formatted at rustfmt's
/// default, 100.
const WIDTHS: &[u32] = &[50, 140];

/// The edition of the workspace's `Cargo.toml`.
const EDITION: &str = "2024";

/// The definitions whose shape or skeleton moves, as `file:name  max_width=N` (a
/// module's name is empty). Every entry has one or both of two causes, neither of them
/// layout and neither a change of what the code does: a trailing comma `rustfmt` adds
/// when it wraps a list (parameters, arguments, a `use` group, fields, generics) or
/// drops when it joins one; and a `match` arm's expression that `rustfmt` puts in a
/// block `{ ... }`, dropping the arm's comma, when it no longer fits on one line, or
/// takes out of its block when it does. No rule beyond comments and layout is added to
/// shorten the list (design, "After the builder check", call 2).
const EXPECTED: &[&str] = &[
    "defs.rs:  max_width=50",
    "defs.rs:within  max_width=50",
    "defs.rs:prefix  max_width=50",
    "defs.rs:join  max_width=50",
    "defs.rs:repo_path  max_width=50",
    "defs.rs:run  max_width=50",
    "exact.rs:  max_width=50",
    "exact.rs:mostly_values  max_width=50",
    "exact.rs:exact_sets  max_width=50",
    "exact.rs:sets  max_width=50",
    "exact.rs:sets  max_width=140",
    "expressions.rs:  max_width=50",
    "expressions.rs:Point  max_width=50",
    "expressions.rs:area  max_width=50",
    "expressions.rs:report  max_width=50",
    "expressions.rs:read_lines  max_width=50",
    "expressions.rs:write_all  max_width=50",
    "expressions.rs:slurp  max_width=50",
    "expressions.rs:Shape  max_width=140",
    "expressions.rs:area  max_width=140",
    "impls.rs:impl Map<K, V>.with  max_width=50",
    "impls.rs:impl Into<Vec<(K, V)>> for Map<K, V>  max_width=50",
    "impls.rs:impl fmt::Display for Map<K, V>.fmt  max_width=50",
    "impls.rs:impl FromIterator<(K, V)> for Map<K, V>.from_iter  max_width=50",
    "impls.rs:impl Describe for Map<K, V>  max_width=50",
    "impls.rs:build  max_width=50",
    "impls.rs:nested.single  max_width=50",
    "impls.rs:impl Map<K, V>.new  max_width=140",
    "lineage.rs:LineageId  max_width=50",
    "lineage.rs:impl LineageId.derive  max_width=50",
    "lineage.rs:impl EventKind.as_str  max_width=50",
    "lineage.rs:impl EventKind.parse  max_width=50",
    "lineage.rs:LineageStore.begin_lineages  max_width=50",
    "lineage.rs:LineageStore.has_commit  max_width=50",
    "lineage.rs:LineageStore.put_commit  max_width=50",
    "lineage.rs:LineageStore.commit_parents  max_width=50",
    "lineage.rs:LineageStore.commit_ord  max_width=50",
    "lineage.rs:LineageStore.file_state  max_width=50",
    "lineage.rs:LineageStore.states_of  max_width=50",
    "lineage.rs:LineageStore.events  max_width=50",
    "lineage.rs:LineageStore.commits_missing_parents  max_width=50",
    "lineage.rs:LineageStore.clear_lineages  max_width=50",
    "oid.rs:Oid  max_width=50",
    "oid.rs:impl Oid.to_hex  max_width=50",
    "oid.rs:impl Oid.from_hex  max_width=50",
    "oid.rs:tests.twenty_and_thirty_two_byte_ids_round_trip  max_width=50",
    "signatures.rs:group_by_key  max_width=50",
    "signatures.rs:describe  max_width=50",
    "signatures.rs:Store.load_many  max_width=50",
    "signatures.rs:merge_counts  max_width=140",
    "signatures.rs:first_matching  max_width=140",
    "signatures.rs:Store.load_many  max_width=140",
];

/// Whether `rustfmt` runs. When it does not: an error if `LEYLINE_REQUIRE_TOOLS` is
/// set, otherwise a notice.
fn rustfmt_available() -> bool {
    let ok = Command::new("rustfmt")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        assert!(
            std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
            "rustfmt is not on the PATH and LEYLINE_REQUIRE_TOOLS is set"
        );
        eprintln!("notice: rustfmt is not on the PATH; skipping the formatter test");
    }
    ok
}

fn rustfmt(source: &str, width: u32) -> String {
    let mut child = Command::new("rustfmt")
        .args(["--emit", "stdout", "--edition", EDITION, "--config"])
        .arg(format!("max_width={width}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("rustfmt runs");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "rustfmt at {width} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

type Row = (String, String, Hash, Hash);

fn rows(source: &str) -> Vec<Row> {
    analyze(rs(), source.as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.kind, d.shape, d.skeleton))
        .collect()
}

/// The normalised text of definition `name`, for failure messages.
fn text_of(source: &str, name: &str) -> String {
    let defs = analyze(rs(), source.as_bytes()).defs;
    match defs.iter().position(|d| d.name == name) {
        Some(i) => normalized_text(rs(), source.as_bytes(), i, Idents::Keep).unwrap(),
        None => format!("<no definition {name:?}>"),
    }
}

#[test]
fn rustfmt_changes_no_name_or_kind_and_the_listed_shapes_only() {
    if !rustfmt_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/rust");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    assert!(files.len() >= 6, "the corpus has too few files");
    let mut failures = Vec::new();
    let mut moved = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap();
        let file_name = file.file_name().unwrap().to_string_lossy();
        let expected = rows(&source);
        for &width in WIDTHS {
            let formatted = rustfmt(&source, width);
            let got = rows(&formatted);
            let names = |rows: &[Row]| -> Vec<(String, String)> {
                rows.iter().map(|r| (r.0.clone(), r.1.clone())).collect()
            };
            if names(&got) != names(&expected) {
                failures.push(format!(
                    "{file_name} at {width}: names and kinds\n  {:?}\n  became {:?}",
                    names(&expected),
                    names(&got)
                ));
                continue;
            }
            for (e, g) in expected.iter().zip(&got) {
                if e != g {
                    let line = format!("{file_name}:{}  max_width={width}", e.0);
                    if !EXPECTED.contains(&line.as_str()) {
                        failures.push(format!(
                            "not in EXPECTED: {line}\n    {}\n    {}",
                            text_of(&source, &e.0),
                            text_of(&formatted, &e.0)
                        ));
                    }
                    moved.push(line);
                }
            }
        }
    }
    for line in EXPECTED {
        if !moved.iter().any(|m| m == line) {
            failures.push(format!("in EXPECTED, no longer moves: {line}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
