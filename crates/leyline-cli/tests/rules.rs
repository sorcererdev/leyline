//! One scripted history for each matching rule (design 6.3, merges and the diff of 7),
//! run through the binary: `lineage --json` and `diff --json`, asserted whole.
//!
//! Event lists are written one line per event by `common::History::events`:
//! `cN kind address [from X] [renaming a->b] [copied_from <lineage>] [guess]`, where `cN`
//! is the commit's position in the history and `guess` means a score in (0, 1] (checked).

mod common;

use common::{History, empty_diff, lineage_id, updated};
use serde_json::{Value, json};
use sorcerer_leyline_platform::testing;

/// A function big enough for every rule that has a minimum size: `name(arg)` doing a
/// few statements that depend on `seed`, so two seeds give two different bodies.
fn func(name: &str, seed: u32) -> String {
    format!(
        "def {name}(items):\n    out = []\n    for item in items:\n        if item > {seed}:\n            \
         out.append(item * {seed})\n    total = len(out) + {seed}\n    return out, total\n"
    )
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn pass_1_rename() {
    let mut h = History::new();
    h.write("a.py", format!("{}\n\n{}", func("f", 1), func("keep", 2)));
    h.commit("create");
    h.write("a.py", format!("{}\n\n{}", func("h", 1), func("keep", 2)));
    h.commit("rename f to h");
    assert_eq!(
        h.events("a.py:h", "HEAD"),
        lines(&["c0 created a.py:f", "c1 renamed a.py:h from a.py:f"])
    );
    assert_eq!(
        h.events("a.py:keep", "HEAD"),
        lines(&["c0 created a.py:keep"])
    );
    let mut expected = empty_diff(0, &["python"]);
    expected["moved"] = json!([{
        "from": "a.py:f", "to": "a.py:h", "references_updated": false, "guess": null
    }]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn pass_1_move() {
    let mut h = History::new();
    h.write("src/a.py", format!("{}\n\n{}", func("f", 1), func("g", 2)));
    h.write("src/b.py", func("other", 3));
    h.commit("create");
    h.r.mv("src/a.py", "lib/a.py");
    h.commit("move the file");
    assert_eq!(
        h.events("lib/a.py", "HEAD"),
        lines(&["c0 created src/a.py", "c1 moved lib/a.py from src/a.py"])
    );
    for f in ["f", "g"] {
        assert_eq!(
            h.events(&format!("lib/a.py:{f}"), "HEAD"),
            vec![
                format!("c0 created src/a.py:{f}"),
                format!("c1 moved_with_parent lib/a.py:{f} from src/a.py:{f}"),
            ]
        );
    }
    let mut expected = empty_diff(0, &["python"]);
    expected["moved"] = json!([{
        "from": "src/a.py", "to": "lib/a.py", "references_updated": false, "guess": null
    }]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

const WALK: &str = "def walk(node, depth):\n    if node is None:\n        return depth\n    \
                    left = walk(node.left, depth + 1)\n    right = walk(node.right, depth + 1)\n    \
                    return max(left, right)\n";
const TALLY: &str = "def tally(tree):\n    return walk(tree.root, 0) + 1\n";
const RUNNER: &str = "from a import walk\n\n\ndef run(tree):\n    return walk(tree, 0)\n";

#[test]
fn pass_2_recursive_rename() {
    let mut h = History::new();
    h.write("a.py", format!("{WALK}\n\n{TALLY}"));
    h.write("b.py", RUNNER);
    h.commit("create");
    let renamed = |s: &str| s.replace("walk", "descend");
    h.write("a.py", renamed(&format!("{WALK}\n\n{TALLY}")));
    h.write("b.py", renamed(RUNNER));
    h.commit("rename walk to descend, and its calls");
    // Its own recursive calls follow the rename and add no event of their own (the diff
    // below says it, with `references_updated: true` on the move).
    assert_eq!(
        h.events("a.py:descend", "HEAD"),
        lines(&[
            "c0 created a.py:walk",
            "c1 renamed a.py:descend from a.py:walk"
        ])
    );
    for caller in ["a.py:tally", "b.py:run", "b.py"] {
        assert_eq!(
            h.events(caller, "HEAD"),
            vec![
                format!("c0 created {caller}"),
                format!("c1 references_updated {caller}")
            ]
        );
    }
    // Amendment 4: the renamed function's only other change is its own recursive call,
    // so it is under `moved` flagged `references_updated`; the callers at unchanged
    // addresses are in `references_updated`.
    let mut expected = empty_diff(0, &["python"]);
    expected["moved"] = json!([{
        "from": "a.py:walk", "to": "a.py:descend", "references_updated": true, "guess": null
    }]);
    expected["references_updated"] = updated(&["a.py:tally", "b.py", "b.py:run"]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

const UTIL: &str =
    "def helper(row):\n    cells = row.split(\",\")\n    return [c.strip() for c in cells if c]\n";

/// Importer files as (file, function, source).
type Importers = Vec<(&'static str, &'static str, String)>;

/// The three usual ways to import a module and call `helper` from it, as
/// (file, function, source given the module's last segment).
fn importers(module: &str) -> Importers {
    vec![
        (
            "pkg/a.py",
            "load",
            format!(
                "import pkg.{module}\n\n\ndef load(rows):\n    return [pkg.{module}.helper(r) for r in rows]\n"
            ),
        ),
        (
            "pkg/b.py",
            "parse",
            format!(
                "from pkg.{module} import helper\n\n\ndef parse(rows):\n    return [helper(r) for r in rows]\n"
            ),
        ),
        (
            "pkg/c.py",
            "scan",
            format!(
                "from pkg import {module}\n\n\ndef scan(rows):\n    return [{module}.helper(r) for r in rows]\n"
            ),
        ),
    ]
}

/// pkg/util.py moved to pkg/tools.py, with each importer rewritten; returns the history.
fn module_move_history(importers: &dyn Fn(&str) -> Importers) -> History {
    let mut h = History::new();
    h.write("pkg/__init__.py", "");
    h.write("pkg/util.py", UTIL);
    for (file, _, source) in importers("util") {
        h.write(file, source);
    }
    h.commit("create");
    h.r.mv("pkg/util.py", "pkg/tools.py");
    for (file, _, source) in importers("tools") {
        h.write(file, source);
    }
    h.commit("move util to tools, and update the importers");
    assert_eq!(
        h.events("pkg/tools.py", "HEAD"),
        lines(&[
            "c0 created pkg/util.py",
            "c1 moved pkg/tools.py from pkg/util.py"
        ])
    );
    assert_eq!(
        h.events("pkg/tools.py:helper", "HEAD"),
        lines(&[
            "c0 created pkg/util.py:helper",
            "c1 moved_with_parent pkg/tools.py:helper from pkg/util.py:helper"
        ])
    );
    h
}

#[test]
fn pass_2_module_move() {
    let h = module_move_history(&importers);
    // Every importer's import line names the moved module: references updated.
    for (file, _, _) in importers("tools") {
        assert_eq!(
            h.events(file, "HEAD"),
            vec![
                format!("c0 created {file}"),
                format!("c1 references_updated {file}")
            ]
        );
    }
    // A function that calls `helper` through the module's name differs only by the
    // module's rename (design 6.3, pass 2: module names join the map and apply to
    // qualified names). The one that calls it bare did not change.
    for target in ["pkg/a.py:load", "pkg/c.py:scan"] {
        assert_eq!(
            h.events(target, "HEAD"),
            vec![
                format!("c0 created {target}"),
                format!("c1 references_updated {target}")
            ]
        );
    }
    assert_eq!(
        h.events("pkg/b.py:parse", "HEAD"),
        lines(&["c0 created pkg/b.py:parse"])
    );
    let mut expected = empty_diff(0, &["python"]);
    expected["moved"] = json!([{
        "from": "pkg/util.py", "to": "pkg/tools.py", "references_updated": false, "guess": null
    }]);
    expected["references_updated"] = updated(&[
        "pkg/a.py",
        "pkg/a.py:load",
        "pkg/b.py",
        "pkg/c.py",
        "pkg/c.py:scan",
    ]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

/// The part of `pass_2_module_move` that holds today: importers that name the module only
/// in their import line (`from pkg.util import helper`).
#[test]
fn pass_2_module_move_from_imports() {
    let from_imports = |module: &str| {
        [
            ("pkg/a.py", "load"),
            ("pkg/b.py", "parse"),
            ("pkg/c.py", "scan"),
        ]
        .into_iter()
        .map(|(file, name)| {
            (
                file,
                name,
                format!(
                    "from pkg.{module} import helper\n\n\ndef {name}(rows):\n    \
                         return [helper(r) for r in rows]\n"
                ),
            )
        })
        .collect()
    };
    let h = module_move_history(&from_imports);
    for (file, name, _) in from_imports("tools") {
        assert_eq!(
            h.events(file, "HEAD"),
            vec![
                format!("c0 created {file}"),
                format!("c1 references_updated {file}")
            ]
        );
        let f = format!("{file}:{name}");
        assert_eq!(h.events(&f, "HEAD"), vec![format!("c0 created {f}")]);
    }
    let mut expected = empty_diff(0, &["python"]);
    expected["moved"] = json!([{
        "from": "pkg/util.py", "to": "pkg/tools.py", "references_updated": false, "guess": null
    }]);
    expected["references_updated"] = updated(&["pkg/a.py", "pkg/b.py", "pkg/c.py"]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn pass_3_rename_and_edit() {
    let old = "def process(items):\n    out = []\n    for item in items:\n        if not item:\n            \
               raise ValueError(item)\n        out.append(item.strip())\n    total = len(out)\n    \
               return out, total\n";
    let new = old
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    let mut h = History::new();
    h.write("a.py", format!("{old}\n\n{}", func("keep", 2)));
    h.commit("create");
    h.write("a.py", format!("{new}\n\n{}", func("keep", 2)));
    h.commit("rename and edit");
    assert_eq!(
        h.events("a.py:handle", "HEAD"),
        lines(&[
            "c0 created a.py:process",
            "c1 renamed a.py:handle from a.py:process guess",
            "c1 body_changed a.py:handle guess",
        ])
    );
    // Both events rest on the same link, so they carry the same score.
    let g = h.guesses("a.py:handle", "HEAD");
    assert_eq!(g[1], g[2]);
    let mut expected = empty_diff(0, &["python"]);
    expected["changed"] = json!([{
        "address": "a.py:handle", "from": "a.py:process", "kind": "body_changed",
        "renaming": [], "guess": "guess"
    }]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn pass_3_file_split() {
    let fs: Vec<String> = (1..=4).map(|n| func(&format!("f{n}"), n)).collect();
    let mut h = History::new();
    h.write("a.py", fs.join("\n\n"));
    h.commit("create");
    h.remove("a.py");
    h.write("b.py", format!("{}\n\n{}", fs[0], fs[1]));
    h.write("c.py", format!("{}\n\n{}", fs[2], fs[3]));
    h.commit("split a.py into b.py and c.py");
    // Row amended (amendment 2): a container is matched by its members. b.py holds two
    // of a.py's four members and c.py the other two; a.py continues into b.py as a guess
    // (the tie of halves breaks on address order) and c.py is created. So the functions
    // that landed in b.py moved with their container, and those in c.py moved on their
    // own. No function is created. Each function's own link is certain (equal shape).
    for n in [1, 2] {
        assert_eq!(
            h.events(&format!("b.py:f{n}"), "HEAD"),
            vec![
                format!("c0 created a.py:f{n}"),
                format!("c1 moved_with_parent b.py:f{n} from a.py:f{n}"),
            ]
        );
    }
    for n in [3, 4] {
        assert_eq!(
            h.events(&format!("c.py:f{n}"), "HEAD"),
            vec![
                format!("c0 created a.py:f{n}"),
                format!("c1 moved c.py:f{n} from a.py:f{n}"),
            ]
        );
    }
    assert_eq!(
        h.events("b.py", "HEAD"),
        lines(&[
            "c0 created a.py",
            "c1 moved b.py from a.py guess",
            "c1 members_changed b.py guess"
        ])
    );
    // The score is the share of members: 2 of the 4 either module has.
    assert_eq!(h.guesses("b.py", "HEAD"), [None, Some(0.5), Some(0.5)]);
    assert_eq!(h.events("c.py", "HEAD"), lines(&["c1 created c.py"]));
    let mut expected = empty_diff(0, &["python"]);
    expected["added"] = json!(["c.py"]);
    expected["moved"] = json!([
        { "from": "a.py", "to": "b.py", "references_updated": false, "guess": "guess" },
        { "from": "a.py:f3", "to": "c.py:f3", "references_updated": false, "guess": null },
        { "from": "a.py:f4", "to": "c.py:f4", "references_updated": false, "guess": null },
    ]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn copy_rule() {
    let mut h = History::new();
    h.write("a.py", func("f", 1));
    h.commit("create f");
    // Amendment 3: the original's file is not touched by the commit that copies it.
    h.write("b.py", func("f", 1));
    h.commit("copy f to b.py");
    assert_eq!(h.events("a.py:f", "HEAD"), lines(&["c0 created a.py:f"]));
    let original = lineage_id(&h.c[0], "a.py", "f").to_hex();
    assert_eq!(
        h.events("b.py:f", "HEAD"),
        vec![format!("c1 created b.py:f copied_from {original}")]
    );
}

#[test]
fn tiny_rule() {
    let mut h = History::new();
    h.write("a.py", format!("A = 0\n\n\n{}", func("keep_a", 1)));
    h.write("b.py", func("keep_b", 2));
    h.commit("create");
    h.write("a.py", func("keep_a", 1));
    h.write("b.py", format!("B = 0\n\n\n{}", func("keep_b", 2)));
    h.commit("delete A, add B elsewhere");
    // Equal shape, but tiny, renamed and moved: no link.
    assert_eq!(h.events("b.py:B", "HEAD"), lines(&["c1 created b.py:B"]));
    assert_eq!(
        h.stored_events(lineage_id(&h.c[0], "a.py", "A")),
        lines(&["c0 created a.py:A", "c1 deleted a.py:A"])
    );
    let mut expected = empty_diff(0, &["python"]);
    expected["added"] = json!(["b.py:B"]);
    expected["removed"] = json!(["a.py:A"]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn tie_break_same_name() {
    // `f` and `g` have the same body, and a function's own name is not in its shape, so
    // both are equal candidates for the `g` that appears in b.py. Address order alone
    // would pick `f`; the same name picks `g`.
    let body = |name: &str| func(name, 1);
    let mut h = History::new();
    h.write(
        "a.py",
        format!("{}\n\n{}\n\n{}", body("f"), body("g"), func("keep", 2)),
    );
    h.write("b.py", func("other", 3));
    h.commit("create");
    h.write("a.py", func("keep", 2));
    h.write("b.py", format!("{}\n\n{}", func("other", 3), body("g")));
    h.commit("move g to b.py, delete f");
    assert_eq!(
        h.events("b.py:g", "HEAD"),
        lines(&["c0 created a.py:g", "c1 moved b.py:g from a.py:g"])
    );
    assert_eq!(
        h.stored_events(lineage_id(&h.c[0], "a.py", "f")),
        lines(&["c0 created a.py:f", "c1 deleted a.py:f"])
    );
}

#[test]
fn merge_clean() {
    let mut h = History::new();
    h.write("a.py", format!("{}\n\n{}", func("f", 1), func("g", 2)));
    h.commit("base");
    h.r.branch("feat");
    h.write("a.py", format!("{}\n\n{}", func("f", 10), func("g", 2)));
    h.commit("feat edits f");
    h.r.switch("main");
    h.write("a.py", format!("{}\n\n{}", func("f", 1), func("g", 20)));
    h.commit("main edits g");
    let m = h.r.merge("feat", "merge feat");
    h.record(m);
    assert_eq!(
        h.events("a.py:f", "HEAD"),
        lines(&["c0 created a.py:f", "c1 body_changed a.py:f"])
    );
    assert_eq!(
        h.events("a.py:g", "HEAD"),
        lines(&["c0 created a.py:g", "c2 body_changed a.py:g"])
    );
    assert_eq!(h.events("a.py", "HEAD"), lines(&["c0 created a.py"]));
}

#[test]
fn merge_with_resolution() {
    let mut h = History::new();
    h.write("a.py", format!("{}\n\n{}", func("f", 1), func("g", 2)));
    h.commit("base");
    h.r.branch("feat");
    h.write("a.py", format!("{}\n\n{}", func("f", 10), func("g", 2)));
    h.commit("feat edits f");
    h.r.switch("main");
    h.write("a.py", format!("{}\n\n{}", func("f", 20), func("g", 2)));
    h.commit("main edits f");
    let m = h.r.merge_resolved(&["feat"], "merge feat", |r| {
        r.write("a.py", format!("{}\n\n{}", func("f", 30), func("g", 2)));
    });
    h.record(m);
    // Oldest first, in the order the history is walked from HEAD: the first parent's
    // side (c2, on main) before the second's (c1, on feat). The resolution differs from
    // both sides, so the merge records its own `body_changed`.
    assert_eq!(
        h.events("a.py:f", "HEAD"),
        lines(&[
            "c0 created a.py:f",
            "c2 body_changed a.py:f",
            "c1 body_changed a.py:f",
            "c3 body_changed a.py:f",
        ])
    );
    assert_eq!(h.events("a.py:g", "HEAD"), lines(&["c0 created a.py:g"]));
}

#[test]
fn octopus() {
    let mut h = History::new();
    h.write("a.py", func("f", 1));
    h.commit("base");
    for n in 1..=3 {
        h.r.switch("main");
        h.r.branch(&format!("b{n}"));
        h.write(&format!("x{n}.py"), func(&format!("h{n}"), 100 + n));
        h.commit(&format!("b{n} adds x{n}.py"));
    }
    h.r.switch("b1");
    h.write("a.py", func("f", 10));
    h.commit("b1 edits f");
    h.r.switch("main");
    let m = h.r.merge_resolved(&["b1", "b2", "b3"], "octopus", |_| {});
    h.record(m);
    assert_eq!(
        h.r.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .split(' ')
            .count(),
        5
    );
    assert_eq!(
        h.events("a.py:f", "HEAD"),
        lines(&["c0 created a.py:f", "c4 body_changed a.py:f"])
    );
    for n in 1..=3 {
        assert_eq!(
            h.events(&format!("x{n}.py:h{n}"), "HEAD"),
            vec![format!("c{n} created x{n}.py:h{n}")]
        );
        assert_eq!(
            h.events(&format!("x{n}.py"), "HEAD"),
            vec![format!("c{n} created x{n}.py")]
        );
    }
}

#[test]
fn unrelated_histories() {
    let mut h = History::new();
    h.write("a.py", func("f", 1));
    h.commit("main");
    h.r.orphan("other");
    h.write("z.py", func("z", 2));
    h.commit("other root");
    h.r.switch("main");
    let m = h.r.merge_unrelated("other", "merge an unrelated history");
    h.record(m);
    assert_eq!(h.events("a.py:f", "HEAD"), lines(&["c0 created a.py:f"]));
    assert_eq!(h.events("a.py", "HEAD"), lines(&["c0 created a.py"]));
    assert_eq!(h.events("z.py:z", "HEAD"), lines(&["c1 created z.py:z"]));
    assert_eq!(h.events("z.py", "HEAD"), lines(&["c1 created z.py"]));
}

#[test]
fn delete_and_restore() {
    let mut h = History::new();
    let keep = |n: u32| func("keep", n);
    h.write("a.py", format!("{}\n\n{}", func("f", 1), keep(2)));
    h.commit("create");
    h.write("a.py", keep(2));
    h.commit("delete f");
    h.write("a.py", keep(3));
    h.commit("edit keep");
    h.write("a.py", keep(4));
    h.commit("edit keep again");
    h.write("a.py", format!("{}\n\n{}", func("f", 1), keep(4)));
    h.commit("restore f");
    // Amendment 7: the restored function is a new lineage.
    assert_eq!(h.events("a.py:f", "HEAD"), lines(&["c4 created a.py:f"]));
    assert_eq!(
        h.stored_events(lineage_id(&h.c[0], "a.py", "f")),
        lines(&["c0 created a.py:f", "c1 deleted a.py:f"])
    );
    // Across the whole span the same address holds the same content: nothing for `f`.
    // Only `keep` changed.
    let mut expected = empty_diff(0, &["python"]);
    expected["changed"] = json!([{
        "address": "a.py:keep", "from": null, "kind": "body_changed", "renaming": [], "guess": null
    }]);
    assert_eq!(h.diff(&h.c[0], &h.c[4]), expected);
}

#[test]
fn reorder() {
    let one = "@cached\ndef one(x):\n    y = x + 1\n    return y * 2\n";
    let two = "@cached\ndef two(x):\n    z = x - 1\n    return z * 3\n";
    let mut h = History::new();
    h.write("a.py", format!("{one}\n\n{two}"));
    h.commit("create");
    h.write("a.py", format!("{two}\n\n{one}"));
    h.commit("swap");
    assert_eq!(
        h.events("a.py", "HEAD"),
        lines(&["c0 created a.py", "c1 reordered a.py"])
    );
    assert_eq!(
        h.events("a.py:one", "HEAD"),
        lines(&["c0 created a.py:one"])
    );
    assert_eq!(
        h.events("a.py:two", "HEAD"),
        lines(&["c0 created a.py:two"])
    );
    let mut expected = empty_diff(0, &["python"]);
    expected["reordered"] = json!([{ "address": "a.py", "from": null, "guess": null }]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
    let human = h.run(&["diff", "HEAD~1", "--no-deps"]).stdout;
    assert_eq!(
        human,
        "Without the dependency half (--no-deps): changes through a dependency are not looked \
         for.\n\
         Reordered (1)\n  a.py  members reordered\nReferences updated only: 0\n\
         Formatting, comments and docs only: 0 files\n\
         Dependencies: python: --no-deps was given.\n"
    );
}

const DRAFT: &str = "module Server.Draft (draft) where\n\nimport Data.List (sort)\n\n\
                     draft :: [Int] -> [Int]\ndraft xs = sort (map (+ 1) xs)\n";

/// A Haskell module `name` that imports `imported` and calls `draft`.
fn hs_importer(name: &str, imported: &str) -> String {
    let fun = name.to_lowercase();
    format!("module {name} where\n\nimport {imported}\n\n{fun} :: [Int]\n{fun} = draft [3, 2, 1]\n")
}

#[test]
fn haskell_draft_to_conjure() {
    let mut h = History::new();
    h.write("src/Server/Draft.hs", DRAFT);
    h.write("src/App.hs", hs_importer("App", "Server.Draft"));
    h.write("src/Cli.hs", hs_importer("Cli", "Server.Draft"));
    h.commit("create");
    h.r.mv("src/Server/Draft.hs", "src/Server/Conjure.hs");
    h.write(
        "src/Server/Conjure.hs",
        DRAFT.replace("module Server.Draft", "module Server.Conjure"),
    );
    h.write("src/App.hs", hs_importer("App", "Server.Conjure"));
    h.write("src/Cli.hs", hs_importer("Cli", "Server.Conjure"));
    h.commit("Draft becomes Conjure");
    assert_eq!(
        h.events("src/Server/Conjure.hs", "HEAD"),
        lines(&[
            "c0 created src/Server/Draft.hs",
            "c1 moved src/Server/Conjure.hs from src/Server/Draft.hs",
        ])
    );
    assert_eq!(
        h.events("src/Server/Conjure.hs:draft", "HEAD"),
        lines(&[
            "c0 created src/Server/Draft.hs:draft",
            "c1 moved_with_parent src/Server/Conjure.hs:draft from src/Server/Draft.hs:draft",
        ])
    );
    for m in ["src/App.hs", "src/Cli.hs"] {
        assert_eq!(
            h.events(m, "HEAD"),
            vec![
                format!("c0 created {m}"),
                format!("c1 references_updated {m}")
            ]
        );
    }
    let mut expected = empty_diff(0, &["haskell"]);
    expected["moved"] = json!([{
        "from": "src/Server/Draft.hs", "to": "src/Server/Conjure.hs",
        "references_updated": true, "guess": null
    }]);
    expected["references_updated"] = updated(&["src/App.hs", "src/Cli.hs"]);
    assert_eq!(h.diff("HEAD~1", "HEAD"), expected);
}

#[test]
fn haskell_pragma() {
    let before = "module M where\n\nf :: Int -> Int\nf x = x + 1\n\ng :: Int -> Int\ng y = y * 2\n";
    let after = before.replace("f :: Int -> Int\n", "f :: Int -> Int\n{-# INLINE f #-}\n");
    let mut h = History::new();
    h.write("M.hs", before);
    h.commit("create");
    h.write("M.hs", after);
    h.commit("inline f");
    assert_eq!(
        h.events("M.hs:f", "HEAD"),
        lines(&["c0 created M.hs:f", "c1 body_changed M.hs:f"])
    );
    let defs: Value = serde_json::from_str(&h.run(&["defs", "--json"]).stdout).unwrap();
    let addresses: Vec<&str> = defs["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["address"].as_str().unwrap())
        .collect();
    assert_eq!(addresses, ["M.hs", "M.hs:f", "M.hs:g"]);
}

#[test]
fn case_only_rename() {
    let mut h = History::new();
    h.write("util.py", func("f", 1));
    h.write("other.py", func("g", 2));
    h.commit("create");
    if let Err(e) = h.r.try_git(&[
        "mv".as_ref(),
        "-f".as_ref(),
        "util.py".as_ref(),
        "Util.py".as_ref(),
    ]) {
        testing::cannot_here(
            "case_only_rename",
            &format!("the file system refused `git mv -f util.py Util.py`: {e}"),
        );
        return;
    }
    if h.r.git(&["ls-files"]) != "Util.py\nother.py" {
        testing::cannot_here(
            "case_only_rename",
            "the file system cannot hold the new name",
        );
        return;
    }
    h.commit("util.py becomes Util.py");
    assert_eq!(
        h.events("Util.py", "HEAD"),
        lines(&["c0 created util.py", "c1 moved Util.py from util.py"])
    );
    assert_eq!(
        h.events("Util.py:f", "HEAD"),
        lines(&[
            "c0 created util.py:f",
            "c1 moved_with_parent Util.py:f from util.py:f"
        ])
    );
}

#[test]
fn file_becomes_directory() {
    let mut h = History::new();
    h.write("a.py", format!("{}\n\n{}", func("f", 1), func("g", 2)));
    h.commit("create");
    h.remove("a.py");
    h.write(
        "a/__init__.py",
        format!("{}\n\n{}", func("f", 1), func("g", 2)),
    );
    h.commit("a.py becomes a package");
    assert_eq!(
        h.events("a/__init__.py", "HEAD"),
        lines(&["c0 created a.py", "c1 moved a/__init__.py from a.py"])
    );
    for f in ["f", "g"] {
        assert_eq!(
            h.events(&format!("a/__init__.py:{f}"), "HEAD"),
            vec![
                format!("c0 created a.py:{f}"),
                format!("c1 moved_with_parent a/__init__.py:{f} from a.py:{f}"),
            ]
        );
    }
}

#[test]
fn awkward_paths() {
    let first = "my dir/café.py";
    let second = "my dir/caf\té.py";
    for made in common::ways_to_make("awkward_paths", &[first, second, "other.py"]) {
        eprintln!("the commits made {made:?}");
        let mut h = History::new();
        h.r.put(made, first, func("f", 1));
        h.r.put(made, "other.py", func("g", 2));
        h.record(h.r.commit_made(made, "create"));
        h.r.put_moved(made, first, second);
        h.record(h.r.commit_made(made, "rename to a name with a tab"));
        assert_eq!(
            h.events(second, "HEAD"),
            vec![
                format!("c0 created {first}"),
                format!("c1 moved {second} from {first}")
            ]
        );
        let f = format!("{second}:f");
        assert_eq!(
            h.events(&f, "HEAD"),
            vec![
                format!("c0 created {first}:f"),
                format!("c1 moved_with_parent {f} from {first}:f"),
            ]
        );
        let id = lineage_id(&h.c[0], first, "f").short();
        let (c0, c1) = (&h.c[0][..7], &h.c[1][..7]);
        assert_eq!(
            h.run(&["lineage", &f, "--all"]).stdout,
            format!(
                "lineage {id}  my dir/caf\\té.py:f\n\
                 2026-01-01  {c0}  created as my dir/café.py:f\n\
                 2026-01-01  {c1}  moved with its container to my dir/caf\\té.py:f\n"
            )
        );
    }
}
