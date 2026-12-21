//! Scripted histories through `leyline index` and `leyline lineage`, with golden output.

mod common;

use assert_cmd::Command;
use common::{guessed_class, lineage_id, run, run_in};
use serde_json::Value;
use sorcerer_leyline_testkit::TestRepo;

const V1: &str = "def void_invoice(invoice):\n    total = invoice.balance\n    if total > 0:\n        \
                  invoice.status = \"void\"\n    return total\n";
const V2: &str = "def void_invoice(invoice):\n    total = invoice.balance\n    if total > 0:\n        \
                  invoice.status = \"void\"\n        invoice.log.append(\"void\")\n    return total\n";
const V3: &str = "def cancel_invoice(invoice):\n    total = invoice.balance\n    if total > 0:\n        \
                  invoice.status = \"void\"\n        invoice.log.append(\"void\")\n    return total\n";
const V4: &str = "def cancel_invoice(invoice):\n    amount = invoice.balance\n    if amount > 0:\n        \
                  invoice.status = \"void\"\n        invoice.log.append(\"void\")\n    return amount\n";

const OTHER: &str = "def lookup(key):\n    return key.strip().lower()\n";
const OTHER2: &str = "def charge(card, cents):\n    return card.send(cents * 100)\n";

/// A function that is created, edited, moved to another file with a new name, and then
/// has a local renamed; the files hold other definitions, so no module moves with it.
/// Returns the commits.
fn invoice_history() -> (TestRepo, Vec<String>) {
    let r = TestRepo::new();
    r.write("src/invoices/service.py", format!("{OTHER}\n{V1}"));
    r.write("src/billing/commands.py", OTHER2);
    let c1 = r.commit("create");
    r.write("src/invoices/service.py", format!("{OTHER}\n{V2}"));
    let c2 = r.commit("log it");
    r.write("src/invoices/service.py", OTHER);
    r.write("src/billing/commands.py", format!("{OTHER2}\n{V3}"));
    let c3 = r.commit("move and rename");
    r.write("src/billing/commands.py", format!("{OTHER2}\n{V4}"));
    let c4 = r.commit("identifiers");
    (r, vec![c1, c2, c3, c4])
}

#[test]
fn lineage_of_a_renamed_moved_and_edited_function() {
    let (r, c) = invoice_history();
    let out = run(&r, &["lineage", "cancel_invoice"]);
    let id = lineage_id(&c[0], "src/invoices/service.py", "void_invoice");
    let s = |i: usize| &c[i][..7];
    let expected = format!(
        "lineage {}  src/billing/commands.py:cancel_invoice\n\
         2026-01-01  {}  created as src/invoices/service.py:void_invoice\n\
         2026-01-01  {}  body changed\n\
         2026-01-01  {}  moved to src/billing/commands.py\n\
         2026-01-01  {}  renamed void_invoice -> cancel_invoice\n\
         2026-01-01  {}  identifiers changed: total -> amount\n",
        id.short(),
        s(0),
        s(1),
        s(2),
        s(2),
        s(3),
    );
    assert_eq!(out.stdout, expected);
    assert!(
        out.stderr
            .contains("indexed history: 4 commits (4 processed, 0 already done), "),
        "{}",
        out.stderr
    );
}

const HELPER: &str =
    "def helper(x):\n    y = x + 1\n    return y * 2\n\ndef main():\n    return helper(3)\n";

fn references_repo() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("a.py", HELPER);
    let c1 = r.commit("create");
    r.write("a.py", HELPER.replace("helper", "assist"));
    let c2 = r.commit("rename helper");
    (r, c1, c2)
}

#[test]
fn lineage_hides_references_updated_without_all() {
    let (r, c1, c2) = references_repo();
    let id = lineage_id(&c1, "a.py", "main");
    let head = format!("lineage {}  a.py:main\n", id.short());
    let created = format!("2026-01-01  {}  created as a.py:main\n", &c1[..7]);
    let updated = format!("2026-01-01  {}  references updated\n", &c2[..7]);
    assert_eq!(
        run(&r, &["lineage", "main"]).stdout,
        format!("{head}{created}")
    );
    assert_eq!(
        run(&r, &["lineage", "main", "--all"]).stdout,
        format!("{head}{created}{updated}")
    );
}

const LEDGER: &str = "class Ledger:\n    def add(self, x):\n        self.items.append(x)\n        return len(self.items)\n";
const LEDGER_TOTAL: &str =
    "\n    def total(self):\n        return sum(i.amount for i in self.items)\n";

#[test]
fn lineage_hides_members_changed_without_all() {
    let r = TestRepo::new();
    r.write("a.py", LEDGER);
    let c1 = r.commit("create");
    r.write("a.py", format!("{LEDGER}{LEDGER_TOTAL}"));
    let c2 = r.commit("add a method");
    let id = lineage_id(&c1, "a.py", "Ledger");
    let head = format!("lineage {}  a.py:Ledger\n", id.short());
    let created = format!("2026-01-01  {}  created as a.py:Ledger\n", &c1[..7]);
    let members = format!("2026-01-01  {}  members changed\n", &c2[..7]);
    assert_eq!(
        run(&r, &["lineage", "Ledger"]).stdout,
        format!("{head}{created}")
    );
    assert_eq!(
        run(&r, &["lineage", "Ledger", "--all"]).stdout,
        format!("{head}{created}{members}")
    );
    // JSON carries it, whatever `--all`.
    let v: Value = serde_json::from_str(&run(&r, &["lineage", "Ledger", "--json"]).stdout).unwrap();
    assert_eq!(v["events"][1]["kind"], "members_changed");
}

#[test]
fn lineage_json_matches_the_contract() {
    let (r, c) = invoice_history();
    let raw = run(&r, &["lineage", "cancel_invoice", "--json"]).stdout;
    let v: Value = serde_json::from_str(&raw).unwrap();
    let id = lineage_id(&c[0], "src/invoices/service.py", "void_invoice");
    assert_eq!(v["lineage"], id.to_hex().as_str());
    assert_eq!(v["address"], "src/billing/commands.py:cancel_invoice");
    assert_eq!(v["commit"], c[3].as_str());
    let kinds: Vec<&str> = v["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "created",
            "body_changed",
            "moved",
            "renamed",
            "identifiers_changed"
        ]
    );
    let events = v["events"].as_array().unwrap();
    assert_eq!(events[0]["commit"], c[0].as_str());
    assert_eq!(events[0]["time"], "2026-01-01T00:00:00Z");
    assert_eq!(events[0]["address"], "src/invoices/service.py:void_invoice");
    assert_eq!(events[0]["from"], Value::Null);
    assert_eq!(events[0]["renaming"], serde_json::json!([]));
    assert_eq!(events[0]["copied_from"], Value::Null);
    assert_eq!(events[0]["guess"], Value::Null);
    assert_eq!(events[2]["from"], "src/invoices/service.py:void_invoice");
    assert_eq!(events[2]["time"], "2026-01-01T02:00:00Z");
    assert_eq!(
        events[4]["renaming"],
        serde_json::json!([["total", "amount"]])
    );
    assert_eq!(events[4]["time"], "2026-01-01T03:00:00Z");
    // Key order is the contract.
    let mut at = 0;
    for key in ["lineage", "address", "commit", "events"] {
        at += raw[at..].find(&format!("\"{key}\":")).unwrap() + key.len();
    }
    let first = &raw[raw.find("\"events\"").unwrap()..];
    let first = &first[..first.find("}").unwrap()];
    let mut at = 0;
    for key in [
        "commit",
        "time",
        "kind",
        "address",
        "from",
        "renaming",
        "copied_from",
        "guess",
    ] {
        at += first[at..]
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("key {key} missing or out of order"))
            + key.len();
    }
    // JSON carries every event, whatever `--all`.
    let (r, _, _) = references_repo();
    let v: Value = serde_json::from_str(&run(&r, &["lineage", "main", "--json"]).stdout).unwrap();
    assert_eq!(v["events"].as_array().unwrap().len(), 2);
    assert_eq!(v["events"][1]["kind"], "references_updated");
}

#[test]
fn lineage_at_an_older_revision() {
    let (r, c) = invoice_history();
    let out = run(&r, &["lineage", "void_invoice", "--at", "HEAD~2"]).stdout;
    let id = lineage_id(&c[0], "src/invoices/service.py", "void_invoice");
    assert_eq!(
        out,
        format!(
            "lineage {}  src/invoices/service.py:void_invoice\n\
             2026-01-01  {}  created as src/invoices/service.py:void_invoice\n\
             2026-01-01  {}  body changed\n",
            id.short(),
            &c[0][..7],
            &c[1][..7]
        )
    );
}

#[test]
fn lineage_of_an_ambiguous_name_exits_2() {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    r.write("b.py", "def f():\n    return 2\n");
    r.commit("two");
    let dir = tempfile::tempdir().unwrap();
    let out = run_in(&dir.path().join("s.db"), &r, &["lineage", "f"], 2);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr
            .contains("f matches 2 definitions:\n  a.py:f\n  b.py:f\n"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_guess_is_marked() {
    let old = "def process(items):\n    out = []\n    for item in items:\n        if not item:\n            \
               raise ValueError(item)\n        out.append(item.strip())\n    total = len(out)\n    \
               return out, total\n";
    let new = old
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    let r = TestRepo::new();
    r.write("a.py", old);
    r.commit("create");
    r.write("a.py", &new);
    r.commit("rename and edit");
    let out = run(&r, &["lineage", "handle"]).stdout;
    let line = out.lines().find(|l| l.contains("renamed")).unwrap();
    let score = line
        .strip_prefix("2026-01-01  ")
        .and_then(|l| l.split_once("  renamed process -> handle  (guess 0."))
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(score.len(), 2, "{line}");
    assert!(score.bytes().all(|b| b.is_ascii_digit()), "{line}");
}

/// A name is the engine's, never split at a `.` by the command: an operator that has
/// one is shown whole, and a move that keeps its container says only the file.
#[test]
fn an_operator_with_a_dot_in_its_name_is_shown_whole() {
    let ops = |op: &str| {
        format!(
            "module Ops where\n\n({op}) :: Int -> Int -> Int\na {op} b = a + b * 2 - 1\n\n\
             keep :: Int -> Int\nkeep n = n * 3 + 7\n"
        )
    };
    let r = TestRepo::new();
    r.write("src/Ops.hs", ops(".:"));
    r.commit("create");
    r.write("src/Ops.hs", ops(".="));
    r.commit("rename the operator");
    r.mv("src/Ops.hs", "src/Other.hs");
    r.write(
        "src/Other.hs",
        ops("<.>")
            .replace("module Ops", "module Other")
            .replace("keep", "kept"),
    );
    r.commit("move the file, rename again");
    let out = run(&r, &["lineage", "src/Other.hs:<.>", "--all"]).stdout;
    let lines: Vec<&str> = out.lines().map(|l| &l[21..]).collect();
    assert_eq!(
        lines[1..],
        [
            "created as src/Ops.hs:.:",
            "renamed .: -> .=",
            "moved with its container to src/Other.hs:<.>",
            "renamed .= -> <.>",
        ],
        "{out}"
    );
}

#[test]
fn a_move_between_containers_names_the_new_address() {
    let body = "    def run(self, n):\n        total = 0\n        for i in range(n):\n            \
                total += i * 2\n        return total\n";
    let r = TestRepo::new();
    r.write(
        "a.py",
        format!("class A:\n{body}\nclass B:\n    def other(self):\n        return 1\n"),
    );
    r.commit("create");
    r.write(
        "a.py",
        format!("class A:\n    pass\n\nclass B:\n    def other(self):\n        return 1\n\n{body}"),
    );
    r.commit("move");
    let out = run(&r, &["lineage", "B.run"]).stdout;
    assert!(out.contains("  moved to a.py:B.run\n"), "{out}");
}

#[test]
fn index_reports_and_is_idempotent() {
    let (r, _) = invoice_history();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let first = run_in(&store, &r, &["index"], 0);
    assert_eq!(first.stdout, "");
    assert!(
        first
            .stderr
            .starts_with("indexed history: 4 commits (4 processed, 0 already done), "),
        "{}",
        first.stderr
    );
    assert!(first.stderr.ends_with(" events\n"), "{}", first.stderr);
    let events: u32 = first
        .stderr
        .rsplit_once(", ")
        .unwrap()
        .1
        .trim_end()
        .strip_suffix(" events")
        .unwrap()
        .parse()
        .unwrap();
    assert!(events >= 5);
    let second = run_in(&store, &r, &["index"], 0);
    assert_eq!(
        second.stderr,
        "indexed history: 4 commits (0 processed, 4 already done), 0 events\n"
    );
}

#[test]
fn index_json() {
    let (r, _) = invoice_history();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let out = run_in(&store, &r, &["index", "--json"], 0);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(v["commits"], 4);
    assert_eq!(v["processed"], 4);
    assert_eq!(v["already_done"], 0);
    assert!(v["events"].as_u64().unwrap() >= 5);
    assert_eq!(v["shallow"], false);
    let mut at = 0;
    for key in ["commits", "processed", "already_done", "events", "shallow"] {
        at += out.stdout[at..].find(&format!("\"{key}\":")).unwrap() + key.len();
    }
    let again = run_in(&store, &r, &["index", "--json"], 0);
    let v: Value = serde_json::from_str(&again.stdout).unwrap();
    assert_eq!(
        (
            &v["commits"],
            &v["processed"],
            &v["already_done"],
            &v["events"]
        ),
        (
            &Value::from(4),
            &Value::from(0),
            &Value::from(4),
            &Value::from(0)
        )
    );
}

#[test]
fn index_two_revisions() {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    r.commit("base");
    r.branch("feature");
    r.switch("feature");
    r.write("b.py", "def g():\n    return 2\n");
    r.commit("on feature");
    r.switch("main");
    r.write("a.py", "def f():\n    return 3\n");
    r.commit("on main");
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let out = run_in(&store, &r, &["index", "main", "feature"], 0);
    assert!(
        out.stderr
            .starts_with("indexed history: 3 commits (3 processed, 0 already done), "),
        "{}",
        out.stderr
    );
    let again = run_in(&store, &r, &["index", "feature"], 0);
    assert_eq!(
        again.stderr,
        "indexed history: 2 commits (0 processed, 2 already done), 0 events\n"
    );
}

#[test]
fn show_has_the_lineage_once_indexed_and_a_dash_before() {
    let (r, c) = invoice_history();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let before = run_in(&store, &r, &["show", "cancel_invoice"], 0).stdout;
    assert!(
        before.starts_with(
            "address   src/billing/commands.py:cancel_invoice\nlineage   -\nkind      "
        ),
        "{before}"
    );
    let json: Value =
        serde_json::from_str(&run_in(&store, &r, &["show", "cancel_invoice", "--json"], 0).stdout)
            .unwrap();
    assert_eq!(json["lineage"], Value::Null);
    run_in(&store, &r, &["index"], 0);
    let id = lineage_id(&c[0], "src/invoices/service.py", "void_invoice");
    let after = run_in(&store, &r, &["show", "cancel_invoice"], 0).stdout;
    assert!(
        after.starts_with(&format!(
            "address   src/billing/commands.py:cancel_invoice\nlineage   {}\nkind      ",
            id.short()
        )),
        "{after}"
    );
    let raw = run_in(&store, &r, &["show", "cancel_invoice", "--json"], 0).stdout;
    let json: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(json["lineage"], id.to_hex().as_str());
    // The key comes after `normalized`, just before what the dependency half adds.
    assert!(
        raw.contains(&format!(
            "\"lineage\": \"{}\",\n  \"meaning\": ",
            id.to_hex()
        )),
        "{raw}"
    );
}

#[test]
fn a_shallow_clone_says_so() {
    let r = TestRepo::new();
    let ids = four_commits_of_f(&r);
    let dest = tempfile::tempdir().unwrap();
    let clone = shallow_clone_of(&r, dest.path());
    let home = common::empty_home();
    let store = dest.path().join("s.db");
    assert_shallow_lineage_answer(&home, &clone, &store, &ids);
    assert_index_reports_shallow(&home, &clone, &store);

    // Deepened: the next command says the stored lineages were rebuilt, in one line,
    // and answers as a fresh store does.
    r.git(&[
        "-C",
        clone.to_str().unwrap(),
        "fetch",
        "--quiet",
        "--unshallow",
    ]);
    assert_deepened_lineages_rebuilt(&home, &clone, &store, dest.path(), &ids);
}

// Four commits that each change the body of `f` in `a.py`; returns their ids.
fn four_commits_of_f(r: &TestRepo) -> Vec<String> {
    let mut ids = Vec::new();
    for n in 0..4 {
        r.write("a.py", format!("def f():\n    return {n}\n"));
        ids.push(r.commit(&format!("c{n}")));
    }
    ids
}

// A clone of the repo two commits deep, made inside `dest`; returns its path.
fn shallow_clone_of(r: &TestRepo, dest: &std::path::Path) -> std::path::PathBuf {
    let clone = dest.join("clone");
    r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", r.path().display()),
        clone.to_str().unwrap(),
    ]);
    clone
}

// Runs `lineage f` in the clone with this store; returns its stdout and stderr.
fn lineage_f_in(
    home: &tempfile::TempDir,
    clone: &std::path::Path,
    store: &std::path::Path,
) -> (String, String) {
    let out = Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(clone)
        .arg("--store")
        .arg(store)
        .args(["lineage", "f"])
        .assert()
        .success()
        .get_output()
        .clone();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

// The shallow clone's lineage answer says it is shallow and shows only the two commits it has.
fn assert_shallow_lineage_answer(
    home: &tempfile::TempDir,
    clone: &std::path::Path,
    store: &std::path::Path,
    ids: &[String],
) {
    let (stdout, stderr) = lineage_f_in(home, clone, store);
    assert!(stderr.ends_with("; the history is shallow\n"), "{stderr}");
    let id = lineage_id(&ids[2], "a.py", "f");
    assert_eq!(
        stdout,
        format!(
            "lineage {}  a.py:f\n2026-01-01  {}  created as a.py:f\n2026-01-01  {}  body changed\n",
            id.short(),
            &ids[2][..7],
            &ids[3][..7]
        )
    );
}

// `index --json` on the shallow clone reports `shallow: true`.
fn assert_index_reports_shallow(
    home: &tempfile::TempDir,
    clone: &std::path::Path,
    store: &std::path::Path,
) {
    let idx = Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(clone)
        .arg("--store")
        .arg(store)
        .args(["index", "--json"])
        .assert()
        .success()
        .get_output()
        .clone();
    let v: Value = serde_json::from_slice(&idx.stdout).unwrap();
    assert_eq!(v["shallow"], true);
}

// After the clone is deepened: the stored lineages are rebuilt, the answer equals a fresh
// store's, and the run after that finds nothing stale.
fn assert_deepened_lineages_rebuilt(
    home: &tempfile::TempDir,
    clone: &std::path::Path,
    store: &std::path::Path,
    dest: &std::path::Path,
    ids: &[String],
) {
    let (stdout, stderr) = lineage_f_in(home, clone, store);
    assert_eq!(
        stderr,
        "leyline: the history is deeper than when it was indexed (a shallow clone was \
         deepened); the stored lineages were cleared and computed again\n\
         indexed history: 4 commits (4 processed, 0 already done), 5 events\n"
    );
    let (fresh, fresh_stderr) = lineage_f_in(home, clone, &dest.join("fresh.db"));
    assert_eq!(
        fresh_stderr,
        "indexed history: 4 commits (4 processed, 0 already done), 5 events\n"
    );
    assert_eq!(stdout, fresh);
    assert!(
        stdout.contains(&format!("{}  created as a.py:f\n", &ids[0][..7])),
        "{stdout}"
    );
    // Nothing is stale any more.
    let (_, stderr) = lineage_f_in(home, clone, store);
    assert_eq!(
        stderr,
        "indexed history: 4 commits (0 processed, 4 already done), 0 events\n"
    );
}

#[test]
fn an_absolute_path_through_a_symlink_to_a_deleted_file_resolves() {
    let r = TestRepo::new();
    r.write("src/gone.py", "def f():\n    return 1\n");
    r.write("src/kept.py", "def g():\n    return 2\n");
    r.commit("two files");
    r.remove("src/gone.py");
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("link");
    if let Err(e) = sorcerer_leyline_platform::testing::link_to(&r.path().join("src"), &link) {
        sorcerer_leyline_platform::testing::not_run(
            "an_absolute_path_through_a_symlink_to_a_deleted_file_resolves",
            &format!("a symbolic link cannot be made: {e}"),
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = link.join("gone.py");
    let out = run_in(
        &dir.path().join("s.db"),
        &r,
        &["defs", path.to_str().unwrap()],
        0,
    );
    assert!(out.stdout.contains("src/gone.py:f"), "{}", out.stdout);
    assert!(!out.stdout.contains("kept"), "{}", out.stdout);
}

const TWO: &str =
    "def f(x):\n    y = x + 1\n    return y * 2\n\ndef g(x):\n    z = x - 1\n    return z * 3\n";

#[test]
fn lineage_says_copied_from_an_untouched_file() {
    let r = TestRepo::new();
    let body = "(x):\n    y = x + 1\n    for i in range(y):\n        y += i\n    return y * 2\n";
    r.write("a.py", format!("def f{body}"));
    r.commit("create f");
    r.write("b.py", format!("def f{body}"));
    let c2 = r.commit("copy f to b.py, leaving a.py alone");
    let out = run(&r, &["lineage", "b.py:f"]).stdout;
    let id = lineage_id(&c2, "b.py", "f");
    assert_eq!(
        out,
        format!(
            "lineage {}  b.py:f\n2026-01-01  {}  created as b.py:f, copied from a.py:f\n",
            id.short(),
            &c2[..7]
        )
    );
}

#[test]
fn copied_from_names_the_address_at_the_copy_not_a_later_one() {
    let r = TestRepo::new();
    let body = "(x):\n    y = x + 1\n    for i in range(y):\n        y += i\n    return y * 2\n";
    let keep = "def keep(a, b):\n    return a - b\n";
    r.write("a.py", format!("{keep}\ndef f{body}"));
    r.commit("create f");
    // The copy's source is found among the files the commit touches.
    r.write("a.py", format!("{keep}\n# touched\ndef f{body}"));
    r.write("b.py", format!("def f{body}"));
    let c2 = r.commit("copy f to b.py");
    r.write("a.py", format!("{keep}\n# touched\ndef renamed{body}"));
    r.commit("rename the original");
    let out = run(&r, &["lineage", "b.py:f"]).stdout;
    let id = lineage_id(&c2, "b.py", "f");
    assert_eq!(
        out,
        format!(
            "lineage {}  b.py:f\n2026-01-01  {}  created as b.py:f, copied from a.py:f\n",
            id.short(),
            &c2[..7]
        )
    );
}

#[test]
fn a_deletion_a_merge_did_not_keep_is_said_so() {
    let r = TestRepo::new();
    r.write("a.py", TWO);
    let c1 = r.commit("base");
    r.branch("feat");
    r.switch("feat");
    r.write("a.py", "def f(x):\n    y = x + 1\n    return y * 2\n");
    r.commit("feat deletes g");
    r.switch("main");
    let edited = TWO.replace("z * 3", "z * 4");
    r.write("a.py", &edited);
    let c3 = r.commit("main edits g");
    r.merge_resolved(&["feat"], "merge", |r| {
        r.write("a.py", &edited);
    });
    let out = run(&r, &["lineage", "g"]).stdout;
    let id = lineage_id(&c1, "a.py", "g");
    assert!(
        out.starts_with(&format!(
            "lineage {}  a.py:g\n2026-01-01  {}  created as a.py:g\n",
            id.short(),
            &c1[..7]
        )),
        "{out}"
    );
    assert!(
        out.contains(&format!("{}  body changed\n", &c3[..7])),
        "{out}"
    );
    assert!(
        out.contains("  deleted on a branch; a merge kept it\n"),
        "{out}"
    );
    assert!(!out.contains("  deleted\n"), "{out}");
    let json = run(&r, &["lineage", "g", "--json"]).stdout;
    assert!(json.contains("\"kind\": \"deleted\""), "{json}");
}

#[test]
fn an_edit_on_an_unmerged_branch_is_not_shown() {
    let r = TestRepo::new();
    r.write("a.py", TWO);
    let c1 = r.commit("base");
    r.branch("feat");
    r.switch("feat");
    r.write("a.py", TWO.replace("y * 2", "y * 5"));
    r.commit("feat edits f");
    r.switch("main");
    r.write("b.py", "def h():\n    return 1\n");
    r.commit("main moves on");
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    run_in(&store, &r, &["index", "main", "feat"], 0);
    let out = run_in(&store, &r, &["lineage", "f", "--at", "main"], 0).stdout;
    let id = lineage_id(&c1, "a.py", "f");
    assert_eq!(
        out,
        format!(
            "lineage {}  a.py:f\n2026-01-01  {}  created as a.py:f\n",
            id.short(),
            &c1[..7]
        )
    );
}

#[test]
fn all_shows_moved_with_its_container() {
    let a = "class A:\n    def m(self):\n        return self.x + 1\n";
    let r = TestRepo::new();
    r.write("a.py", a);
    let c1 = r.commit("create");
    r.write("a.py", a.replace("class A", "class B"));
    let c2 = r.commit("rename the class");
    let id = lineage_id(&c1, "a.py", "A.m");
    let head = format!("lineage {}  a.py:B.m\n", id.short());
    let created = format!("2026-01-01  {}  created as a.py:A.m\n", &c1[..7]);
    assert_eq!(
        run(&r, &["lineage", "B.m"]).stdout,
        format!("{head}{created}")
    );
    assert_eq!(
        run(&r, &["lineage", "B.m", "--all"]).stdout,
        format!(
            "{head}{created}2026-01-01  {}  moved with its container to a.py:B.m\n",
            &c2[..7]
        )
    );
}

/// An event that rests on a guess is shown without `--all`, whatever its kind.
#[test]
fn a_guessed_event_is_never_hidden() {
    let (r, c1, c2) = guessed_class();
    let (c1, c2) = (&c1[..7], &c2[..7]);
    let flag = lineage_id(&r.git(&["rev-parse", c1]), "pkg/a.py", "Alpha.flag");
    assert_eq!(
        run(&r, &["lineage", "Beta.flag"]).stdout,
        format!(
            "lineage {}  lib/b.py:Beta.flag\n\
             2026-01-01  {c1}  created as pkg/a.py:Alpha.flag\n\
             2026-01-01  {c2}  moved with its container to lib/b.py:Beta.flag  (guess 0.80)\n",
            flag.short()
        )
    );
    let label = lineage_id(&r.git(&["rev-parse", c1]), "pkg/a.py", "Alpha.label");
    assert_eq!(
        run(&r, &["lineage", "Beta.label"]).stdout,
        format!(
            "lineage {}  lib/b.py:Beta.label\n\
             2026-01-01  {c1}  created as pkg/a.py:Alpha.label\n\
             2026-01-01  {c2}  moved with its container to lib/b.py:Beta.label  (guess 0.80)\n\
             2026-01-01  {c2}  references updated  (guess 0.80)\n",
            label.short()
        )
    );
    // One that does not is still left out: `two` is linked by its equal content.
    let two = lineage_id(&r.git(&["rev-parse", c1]), "pkg/a.py", "Alpha.two");
    assert_eq!(
        run(&r, &["lineage", "Beta.two"]).stdout,
        format!(
            "lineage {}  lib/b.py:Beta.two\n\
             2026-01-01  {c1}  created as pkg/a.py:Alpha.two\n",
            two.short()
        )
    );
}

/// A commit whose author line no parser accepts does not fail the history commands:
/// its events are dated by its committer, or 1970-01-01 when that line is no better.
#[test]
fn a_commit_with_a_malformed_author_line_is_indexed_and_dated() {
    let good = "Test <test@example.invalid> 1767232800 +0000";
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    let c1 = r.commit("c1");
    let raw = |parent: &str, n: u32, author: &str, committer: &str| -> String {
        r.write("a.py", format!("def f():\n    return {n}\n"));
        r.git(&["add", "-A"]);
        let tree = r.git(&["write-tree"]);
        r.write(
            ".git/raw-commit",
            format!("tree {tree}\nparent {parent}\n{author}\n{committer}\n\nby hand\n"),
        );
        r.git(&[
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--literally",
            ".git/raw-commit",
        ])
    };
    let c2 = raw(&c1, 2, "author Broken Author", &format!("committer {good}"));
    let c3 = raw(&c2, 3, "author Broken Author", "committer Nobody");
    let id = lineage_id(&c1, "a.py", "f");
    assert_eq!(
        run(&r, &["lineage", "f", "--at", &c3]).stdout,
        format!(
            "lineage {}  a.py:f\n\
             2026-01-01  {}  created as a.py:f\n\
             2026-01-01  {}  body changed\n\
             1970-01-01  {}  body changed\n",
            id.short(),
            &c1[..7],
            &c2[..7],
            &c3[..7]
        )
    );
}

#[test]
fn a_hostile_file_name_is_escaped_in_human_output_and_exact_in_json() {
    let test = "a_hostile_file_name_is_escaped_in_human_output_and_exact_in_json";
    for made in common::ways_to_make(test, &["we\nird.py"]) {
        eprintln!("the commit made {made:?}");
        let r = TestRepo::new();
        r.put(made, "we\nird.py", "def f():\n    return 1\n");
        r.commit_made(made, "odd name");
        let out = run(&r, &["lineage", "f"]).stdout;
        assert_eq!(out.lines().count(), 2, "{out}");
        assert!(out.contains("  we\\nird.py:f\n"), "{out}");
        assert!(out.contains("created as we\\nird.py:f\n"), "{out}");
        let v: Value = serde_json::from_str(&run(&r, &["lineage", "f", "--json"]).stdout).unwrap();
        assert_eq!(v["address"], "we\nird.py:f");
        assert_eq!(v["events"][0]["address"], "we\nird.py:f");
    }
}

#[test]
fn the_readme_lineage_example_is_real_output() {
    let (r, _) = invoice_history();
    let out = run(&r, &["lineage", "cancel_invoice"]);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!(
        "$ leyline lineage cancel_invoice\n{}{}```",
        out.stderr, out.stdout
    );
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

const COMMANDS1: &str = "def cancel_invoice(invoice):\n    invoice.status = \"cancelled\"\n    return invoice\n\n\n\
                         def reopen_invoice(invoice):\n    invoice.status = \"open\"\n    \
                         invoice.log.append(\"reopened\")\n    return invoice\n";
/// The two functions swapped, and `cancel_invoice` edited.
const COMMANDS2: &str = "def reopen_invoice(invoice):\n    invoice.status = \"open\"\n    \
                         invoice.log.append(\"reopened\")\n    return invoice\n\n\n\
                         def cancel_invoice(invoice):\n    invoice.status = \"cancelled\"\n    \
                         invoice.log.append(\"cancelled\")\n    return invoice\n";
const PORTS1: &str = "class InvoiceRepository:\n    def save(self, row):\n        self.rows.append(row)\n        \
                      return row\n";
const PORTS2: &str = "class InvoiceRepository:\n    def save(self, record):\n        self.rows.append(record)\n        \
                      return record\n";
const LEGACY1: &str =
    "def old_total(items):\n    return sum(items)\n\n\ndef legacy_rate():\n    return 0.2\n";
const LEGACY2: &str = "def legacy_rate():\n    return 0.2\n";
const TOTAL: &str = "def total(lines):\n    amount = 0\n    for line in lines:\n        \
                     amount += line.price * line.quantity\n    return amount\n";
const UTIL1: &str = "def fmt(amount):\n    return \"%.2f\" % amount\n\n\n\
                     def describe(invoice):\n    return \"Invoice \" + fmt(invoice.balance)\n";
const VOID: &str = "def void_invoice(invoice):\n    invoice.status = \"void\"\n    \
                    invoice.log.append(\"voided\")\n    return invoice\n";
const REFUNDS: &str = "def refund_total(refunds):\n    return sum(r.amount for r in refunds)\n\n\n\
                       class RefundPolicy:\n    def allows(self, refund):\n        \
                       return refund.amount < self.limit\n";
const MONEY1: &str = "CURRENCY = 'EUR'\n\n\n\ndef cents(amount):\n    return int(amount * 100)\n";
const MONEY2: &str = "CURRENCY = \"EUR\"\n\n\ndef cents(amount):\n\n    return int(amount * 100)\n";

/// A history whose second commit gives every section of `diff`: a function and a class
/// added, one removed, edits, a module reordered, moves and a rename, a caller updated
/// and a file reformatted. Returns the two commits.
fn billing_history() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("src/billing/commands.py", COMMANDS1);
    r.write("src/billing/ports.py", PORTS1);
    r.write("src/billing/legacy.py", LEGACY1);
    r.write("src/invoices/totals.py", TOTAL);
    r.write("src/billing/util.py", UTIL1);
    r.write("src/invoices/service.py", format!("{OTHER}\n\n{VOID}"));
    r.write("src/billing/money.py", MONEY1);
    let c1 = r.commit("billing");
    r.write("src/billing/commands.py", COMMANDS2);
    r.write("src/billing/ports.py", PORTS2);
    r.write("src/billing/legacy.py", LEGACY2);
    r.remove("src/invoices/totals.py");
    r.write(
        "src/billing/totals.py",
        TOTAL
            .replace("def total", "def net_total")
            .replace("return amount", "return amount - discount(lines)"),
    );
    r.write("src/billing/util.py", UTIL1.replace("fmt", "format_amount"));
    r.write("src/invoices/service.py", OTHER);
    r.write("src/billing/voids.py", VOID);
    r.write("src/billing/refunds.py", REFUNDS);
    r.write("src/billing/money.py", MONEY2);
    let c2 = r.commit("refunds, renames and moves");
    (r, c1, c2)
}

const DIFF_HUMAN: &str = "\
Without the dependency half (--no-deps): changes through a dependency are not looked for.
Added (5)
  src/billing/refunds.py
  src/billing/refunds.py:RefundPolicy
  src/billing/refunds.py:RefundPolicy.allows
  src/billing/refunds.py:refund_total
  src/billing/voids.py
Removed (1)
  src/billing/legacy.py:old_total
Changed (3)
  src/billing/commands.py:cancel_invoice       body changed
  src/billing/ports.py:InvoiceRepository.save  identifiers changed: row -> record
  src/billing/totals.py:net_total              body changed, was src/invoices/totals.py:total  (guess 0.88)
Reordered (1)
  src/billing/commands.py  members reordered
Moved or renamed, content identical (3)
  src/invoices/totals.py -> src/billing/totals.py  (guess 0.88)
  src/billing/util.py:fmt -> src/billing/util.py:format_amount
  src/invoices/service.py:void_invoice -> src/billing/voids.py:void_invoice
References updated only: 1
Formatting, comments and docs only: 1 file
Dependencies: python: --no-deps was given.
";

#[test]
fn diff_human_output_is_exact() {
    let (r, c1, c2) = billing_history();
    let out = run(&r, &["diff", &c1, &c2, "--no-deps"]);
    assert_eq!(out.stdout, DIFF_HUMAN);
    assert!(
        out.stderr
            .contains("indexed history: 2 commits (2 processed, 0 already done), "),
        "{}",
        out.stderr
    );
    // `B` defaults to `HEAD`.
    assert_eq!(run(&r, &["diff", &c1, "--no-deps"]).stdout, DIFF_HUMAN);
}

#[test]
fn diff_all_lists_reference_updates() {
    let (r, c1, _) = billing_history();
    let out = run(&r, &["diff", &c1, "--all", "--no-deps"]).stdout;
    let expected = DIFF_HUMAN.replace(
        "References updated only: 1\n",
        "References updated only: 1\n  src/billing/util.py:describe\n",
    );
    assert_eq!(out, expected);
}

/// A definition under "References updated only" whose pairing rests on a guess is
/// listed with its score without `--all`; the others only with it.
#[test]
fn diff_lists_a_guessed_reference_update_with_its_score() {
    let (r, c1, _) = guessed_class();
    let head = "\
Without the dependency half (--no-deps): changes through a dependency are not looked for.
Changed (1)
  lib/b.py:Beta.one  body changed, was pkg/a.py:Alpha.one  (guess 0.80)
Moved or renamed, content identical (3)
  pkg/a.py -> lib/b.py  (guess 0.80)
  pkg/a.py:Alpha -> lib/b.py:Beta  (guess 0.80)
  pkg/util.py:fmt -> pkg/util.py:format_thing
References updated only: 2
  lib/b.py:Beta.label  (guess 0.80)
";
    let tail = "\
Formatting, comments and docs only: 0 files
Dependencies: python: --no-deps was given.
";
    assert_eq!(
        run(&r, &["diff", &c1, "--no-deps"]).stdout,
        format!("{head}{tail}")
    );
    assert_eq!(
        run(&r, &["diff", &c1, "--all", "--no-deps"]).stdout,
        format!("{head}  pkg/util.py:show\n{tail}")
    );
    let v: Value =
        serde_json::from_str(&run(&r, &["diff", &c1, "--json", "--no-deps"]).stdout).unwrap();
    assert_eq!(
        v["references_updated"],
        serde_json::json!([
            { "address": "lib/b.py:Beta.label", "guess": 0.8 },
            { "address": "pkg/util.py:show", "guess": null }
        ])
    );
}

#[test]
fn diff_json_matches_the_contract() {
    let (r, c1, c2) = billing_history();
    let raw = run(&r, &["diff", &c1, &c2, "--json", "--no-deps"]).stdout;
    let v: Value = serde_json::from_str(&raw).unwrap();
    // The scores of the guesses, as the matcher gives them.
    assert_eq!(v["changed"][2]["guess"].as_f64(), Some(0.875));
    // The file followed its one function, whose own link is that guess.
    assert_eq!(v["moved"][0]["guess"].as_f64(), Some(0.875));
    assert_eq!(raw, expected_billing_diff_json(&c1, &c2));
}

// The whole `diff --json --no-deps` answer expected between the two billing commits.
fn expected_billing_diff_json(c1: &str, c2: &str) -> String {
    format!(
        r#"{{
  "from": "{c1}",
  "to": "{c2}",
  "added": [
    "src/billing/refunds.py",
    "src/billing/refunds.py:RefundPolicy",
    "src/billing/refunds.py:RefundPolicy.allows",
    "src/billing/refunds.py:refund_total",
    "src/billing/voids.py"
  ],
  "removed": [
    "src/billing/legacy.py:old_total"
  ],
  "changed": [
    {{
      "address": "src/billing/commands.py:cancel_invoice",
      "from": null,
      "kind": "body_changed",
      "renaming": [],
      "guess": null
    }},
    {{
      "address": "src/billing/ports.py:InvoiceRepository.save",
      "from": null,
      "kind": "identifiers_changed",
      "renaming": [
        [
          "row",
          "record"
        ]
      ],
      "guess": null
    }},
    {{
      "address": "src/billing/totals.py:net_total",
      "from": "src/invoices/totals.py:total",
      "kind": "body_changed",
      "renaming": [],
      "guess": 0.875
    }}
  ],
  "reordered": [
    {{
      "address": "src/billing/commands.py",
      "from": null,
      "guess": null
    }}
  ],
  "moved": [
    {{
      "from": "src/invoices/totals.py",
      "to": "src/billing/totals.py",
      "references_updated": false,
      "guess": 0.875
    }},
    {{
      "from": "src/billing/util.py:fmt",
      "to": "src/billing/util.py:format_amount",
      "references_updated": false,
      "guess": null
    }},
    {{
      "from": "src/invoices/service.py:void_invoice",
      "to": "src/billing/voids.py:void_invoice",
      "references_updated": false,
      "guess": null
    }}
  ],
  "references_updated": [
    {{
      "address": "src/billing/util.py:describe",
      "guess": null
    }}
  ],
  "formatting_only_files": 1,
  "dependency_half": {{
    "languages": [
      {{
        "language": "python",
        "status": "skipped",
        "reason": "--no-deps was given",
        "indexer": null,
        "version": null,
        "mode": null,
        "names": null,
        "unresolved": null,
        "distrusted": null,
        "recovered": null
      }}
    ]
  }},
  "through_dependency": null
}}
"#
    )
}

#[test]
fn diff_of_identical_commits_prints_three_lines() {
    let (r, _, c2) = billing_history();
    let expected = "Without the dependency half (--no-deps): changes through a dependency are not looked for.\n\
                    References updated only: 0\n\
                    Formatting, comments and docs only: 0 files\n\
                    Dependencies: python: --no-deps was given.\n";
    assert_eq!(run(&r, &["diff", &c2, &c2, "--no-deps"]).stdout, expected);
    assert_eq!(run(&r, &["diff", "HEAD", "--no-deps"]).stdout, expected);
}

#[test]
fn diff_with_an_unknown_revision_exits_1() {
    let (r, c1, _) = billing_history();
    let tree = r.git(&["rev-parse", "HEAD^{tree}"]);
    let blob = r.git(&["rev-parse", "HEAD:src/billing/util.py"]);
    for (args, named) in [
        (vec!["diff", "nonesuch"], "nonesuch"),
        (vec!["diff", c1.as_str(), "nonesuch"], "nonesuch"),
        (vec!["diff", tree.as_str()], tree.as_str()),
        (vec!["diff", c1.as_str(), blob.as_str()], blob.as_str()),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = run_in(&dir.path().join("s.db"), &r, &args, 1);
        assert_eq!(out.stdout, "");
        assert_eq!(out.stderr, format!("leyline: unknown revision: {named}\n"));
    }
}

#[test]
fn diff_escapes_a_hostile_file_name() {
    for made in common::ways_to_make("diff_escapes_a_hostile_file_name", &["we\nird.py"]) {
        eprintln!("the commits made {made:?}");
        let r = TestRepo::new();
        r.put(made, "we\nird.py", "def f():\n    return 1\n");
        let c1 = r.commit_made(made, "odd name");
        r.put(made, "we\nird.py", "def f():\n    return 2\n");
        r.commit_made(made, "edit");
        let out = run(&r, &["diff", &c1, "--no-deps"]).stdout;
        assert!(out.contains("\n  we\\nird.py:f  body changed\n"), "{out}");
    }
}

#[test]
fn the_readme_diff_example_is_real_output() {
    let (r, c1, _) = billing_history();
    let out = run(&r, &["diff", "HEAD~1", "--no-deps"]);
    assert_eq!(out.stdout, run(&r, &["diff", &c1, "--no-deps"]).stdout);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!(
        "$ leyline diff HEAD~1 --no-deps\n{}{}```",
        out.stderr, out.stdout
    );
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

#[test]
fn diff_shows_where_a_reordered_container_was_and_flags_an_updated_move() {
    let foo = "class Foo:\n    def one(self):\n        return self.a + 1\n\n    \
               def two(self):\n        return self.b * 2\n";
    // Renamed, members swapped, and `one` edited, so the class's link is a guess.
    let bar = "class Bar:\n    def two(self):\n        return self.b * 2\n\n    \
               def one(self):\n        return self.a + 10\n";
    let helper = "def helper(x):\n    y = x + 1\n    return y * 2\n";
    let user = "def user():\n    return helper(3)\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{helper}\n\n{user}\n\n{foo}"));
    let c1 = r.commit("first");
    r.write(
        "a.py",
        format!("{}\n\n{bar}", helper.replace("helper", "assist")),
    );
    r.write("z.py", user.replace("helper", "assist"));
    r.commit("rename, move the caller, rename and swap the class");
    let out = run(&r, &["diff", &c1, "--no-deps"]).stdout;
    let expected = "\
Without the dependency half (--no-deps): changes through a dependency are not looked for.
Added (1)
  z.py
Changed (1)
  a.py:Bar.one  body changed, was a.py:Foo.one  (guess 0.78)
Reordered (1)
  a.py:Bar  members reordered, was a.py:Foo  (guess 0.50)
Moved or renamed, content identical (2)
  a.py:helper -> a.py:assist
  a.py:user -> z.py:user  (references updated)
References updated only: 0
Formatting, comments and docs only: 0 files
Dependencies: python: --no-deps was given.
";
    assert_eq!(out, expected);
}

// ---- dupes ----

/// A function of `lines` statements, named `name`.
fn func(name: &str, lines: usize) -> String {
    let mut s = format!("def {name}(row):\n");
    for i in 0..lines {
        s.push_str(&format!("    row.add(row.get({i}) + {i})\n"));
    }
    s.push_str("    return row\n");
    s
}

/// A class with the given methods, each of `lines` statements.
fn class_of(methods: &[(&str, usize)]) -> String {
    let mut s = "class Importer:\n".to_string();
    for (name, lines) in methods {
        s.push_str(&format!("    def {name}(self, row):\n"));
        for i in 0..*lines {
            s.push_str(&format!("        row.add(row.get({i}) + {i})\n"));
        }
        s.push_str("        return row\n");
    }
    s
}

/// The whole size of the definition at `address`, from `defs --json`: its own, for a
/// definition with nothing inside it.
fn size_of(r: &TestRepo, address: &str) -> u64 {
    let v: Value = serde_json::from_str(&run(r, &["defs", "--json"]).stdout).unwrap();
    v["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["address"] == address)
        .unwrap()["size"]
        .as_u64()
        .unwrap()
}

/// The headings of an empty section.
const NO_TESTS: &str = "Tests: 0 families, 0 definitions, 0 lines repeated\n";

fn copies_repo() -> TestRepo {
    let r = TestRepo::new();
    for f in ["north", "south", "west"] {
        r.write(&format!("src/{f}.py"), func("parse_row", 3));
    }
    for f in ["east", "far"] {
        r.write(&format!("src/{f}.py"), func("merge_rows", 8));
    }
    r.commit("copies");
    r
}

/// `leyline dupes --level identical` and `args`.
fn identical(r: &TestRepo, args: &[&str]) -> String {
    let mut all = vec!["dupes", "--level", "identical"];
    all.extend_from_slice(args);
    run(r, &all).stdout
}

#[test]
fn copies_are_grouped_and_ordered() {
    let r = copies_repo();
    let out = run(&r, &["dupes", "--level", "identical"]);
    // 10 lines a copy against 5: one repeated, against two; equal, so by first address.
    assert_eq!(
        out.stdout,
        format!(
            "Outside tests: 2 families, 5 definitions, 20 lines repeated\n\
             identical: 2 copies, 10 lines, 10 repeated\n  src/east.py:merge_rows\n  \
             src/far.py:merge_rows\n\
             identical: 3 copies, 5 lines, 10 repeated\n  src/north.py:parse_row\n  \
             src/south.py:parse_row\n  src/west.py:parse_row\n{NO_TESTS}"
        )
    );
    assert!(out.stderr.starts_with("indexed history:"), "{}", out.stderr);
}

#[test]
fn small_definitions_are_not_reported() {
    let r = TestRepo::new();
    r.write("a.py", "def f(x):\n    return x + 1\n");
    r.write("b.py", "def f(x):\n    return x + 1\n");
    r.commit("small");
    let empty = format!("Outside tests: 0 families, 0 definitions, 0 lines repeated\n{NO_TESTS}");
    assert_eq!(identical(&r, &[]), empty);
    assert_eq!(run(&r, &["dupes"]).stdout, empty);
}

/// A JSON object whose one key holds a list of 40 numbers: well over the size of a copy.
fn data_object() -> String {
    let items: Vec<String> = (0..40).map(|i| i.to_string()).collect();
    format!("{{\"rows\": [{}]}}\n", items.join(", "))
}

#[test]
fn data_and_prose_parts_are_reported_only_with_data() {
    let r = copies_repo();
    r.write("a.json", data_object());
    r.write("b.json", data_object());
    let section = "# Rows\n\n".to_string() + &"- one item of the list\n".repeat(30);
    r.write("a.md", section.clone());
    r.write("b.md", section);
    r.commit("data");
    let code = identical(&r, &[]);
    assert!(code.contains("src/west.py:parse_row"), "{code}");
    for level in ["identical", "alike"] {
        let plain = run(&r, &["dupes", "--level", level]).stdout;
        assert!(
            !plain.contains(".json") && !plain.contains(".md"),
            "{plain}"
        );
        let all = run(&r, &["dupes", "--level", level, "--data"]).stdout;
        assert!(
            all.contains("a.json:rows") && all.contains("b.json:rows"),
            "{all}"
        );
        assert!(all.contains("a.md") && all.contains("b.md"), "{all}");
        assert!(all.contains("src/west.py:parse_row"), "{all}");
    }
    // The code families are the same with the flag as without it.
    let json = |args: &[&str]| -> Value {
        let mut all = vec!["dupes", "--json"];
        all.extend_from_slice(args);
        serde_json::from_str(&run(&r, &all).stdout).unwrap()
    };
    let (plain, all) = (json(&[]), json(&["--data"]));
    assert!(!plain.to_string().contains(".json"), "{plain}");
    assert!(all.to_string().contains("a.json:rows"), "{all}");
    let kept = |v: &Value| -> usize {
        v["code"]["families"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f.to_string().contains("src/"))
            .count()
    };
    assert_eq!(kept(&plain), 2);
    assert_eq!(kept(&all), 2);
}

#[test]
fn classes_with_the_same_shell_and_different_methods_are_not_copies() {
    let r = TestRepo::new();
    r.write("a.py", class_of(&[("load", 3), ("save", 4)]));
    r.write("b.py", class_of(&[("load", 3), ("save", 5)]));
    r.commit("shells");
    assert_eq!(
        identical(&r, &[]),
        format!(
            "Outside tests: 1 family, 2 definitions, 5 lines repeated\n\
             identical: 2 copies, 5 lines, 5 repeated\n  a.py:Importer.load\n  \
             b.py:Importer.load\n{NO_TESTS}"
        )
    );
}

#[test]
fn an_identical_class_is_one_group_not_one_per_method() {
    let r = TestRepo::new();
    r.write("a.py", class_of(&[("load", 3), ("save", 4)]));
    r.write("b.py", class_of(&[("load", 3), ("save", 4)]));
    r.commit("twins");
    assert!(size_of(&r, "a.py:Importer") < 20);
    assert_eq!(
        identical(&r, &[]),
        format!(
            "Outside tests: 1 family, 2 definitions, 12 lines repeated\n\
             identical: 2 copies, 12 lines, 12 repeated\n  a.py:Importer\n  b.py:Importer\n\
             {NO_TESTS}"
        )
    );
}

#[test]
fn a_group_with_a_free_member_lists_the_nested_ones_and_counts_them_once() {
    let r = TestRepo::new();
    r.write("a.py", class_of(&[("load", 3), ("save", 4)]));
    r.write("a2.py", class_of(&[("load", 3), ("save", 4)]));
    r.write(
        "b.py",
        "class Other:\n".to_string() + &class_of(&[("load", 3), ("zap", 6)])[16..],
    );
    r.commit("one free copy");
    // The two copies of `load` inside the copied class count as one: 5 + 5 - 5.
    assert_eq!(
        identical(&r, &[]),
        format!(
            "Outside tests: 2 families, 5 definitions, 17 lines repeated\n\
             identical: 2 copies, 12 lines, 12 repeated\n  a.py:Importer\n  a2.py:Importer\n\
             identical: 3 copies, 5 lines, 5 repeated\n  a.py:Importer.load\n  \
             a2.py:Importer.load\n  b.py:Other.load\n{NO_TESTS}"
        )
    );
}

#[test]
fn modules_are_not_reported() {
    let r = TestRepo::new();
    r.write("a.py", func("parse_row", 3));
    r.write("b.py", func("parse_row", 3));
    r.commit("twin files");
    assert_eq!(
        identical(&r, &[]),
        format!(
            "Outside tests: 1 family, 2 definitions, 5 lines repeated\n\
             identical: 2 copies, 5 lines, 5 repeated\n  a.py:parse_row\n  b.py:parse_row\n\
             {NO_TESTS}"
        )
    );
}

#[test]
fn the_path_filter_keeps_groups_touching_it() {
    let r = copies_repo();
    r.write("docs/x.py", func("merge_rows", 8));
    r.commit("more");
    let small = "identical: 3 copies, 5 lines, 10 repeated\n  src/north.py:parse_row\n  \
                 src/south.py:parse_row\n  src/west.py:parse_row\n";
    let big = "identical: 3 copies, 10 lines, 20 repeated\n  docs/x.py:merge_rows\n  \
               src/east.py:merge_rows\n  src/far.py:merge_rows\n";
    let heading = |families: &str, defs: u64, lines: u64| {
        format!("Outside tests: {families}, {defs} definitions, {lines} lines repeated\n")
    };
    assert_eq!(
        identical(&r, &[]),
        format!("{}{big}{small}{NO_TESTS}", heading("2 families", 6, 30))
    );
    assert_eq!(
        identical(&r, &["src/north.py"]),
        format!("{}{small}{NO_TESTS}", heading("1 family", 3, 10))
    );
    assert_eq!(
        identical(&r, &["docs"]),
        format!("{}{big}{NO_TESTS}", heading("1 family", 3, 20))
    );
    let none = run(&r, &["dupes", "nowhere", "--level", "identical"]);
    assert_eq!(
        none.stdout,
        format!("{}{NO_TESTS}", heading("0 families", 0, 0))
    );
    assert!(
        none.stderr
            .contains("leyline: no indexed file matches nowhere\n"),
        "{}",
        none.stderr
    );
    let v: Value = serde_json::from_str(&run(&r, &["dupes", "nowhere", "--json"]).stdout).unwrap();
    assert_eq!(v["code"]["families"], serde_json::json!([]));
    assert_eq!(v["tests"]["families"], serde_json::json!([]));
}

/// A copy of `merge_rows`, 7 lines, too small to be compared for likeness.
const MERGE_ROWS: &str = "def merge_rows(left, right):\n    out = {}\n    for key in left:\n        \
                          out[key] = left[key]\n    for key in right:\n        \
                          out[key] = right[key]\n    return out\n";
/// `parse_row`, and a copy with every name changed.
const PARSE_ROW: &str = "def parse_row(line):\n    parts = line.strip().split(\",\")\n    \
                         if not parts:\n        return None\n    first = parts[0]\n    \
                         rest = parts[1:]\n    return first, rest\n";
const READ_ROW: &str = "def read_row(text):\n    bits = text.strip().split(\",\")\n    \
                        if not bits:\n        return None\n    head = bits[0]\n    \
                        tail = bits[1:]\n    return head, tail\n";

/// `describe`, whose first label is `large`.
fn describe(large: &str) -> String {
    format!(
        "def describe(order):\n    total = order.price * order.count\n    if total > 100:\n        \
         label = \"{large} order\"\n    else:\n        label = \"small order\"\n    \
         return label + \" of \" + str(total)\n"
    )
}

/// The `i`-th statement of a long function: one of three kinds, in turn.
fn statement(i: usize) -> String {
    match i % 3 {
        0 => format!("    total += row.get({i})\n"),
        1 => format!("    names.append(row.name + \"{i}\")\n"),
        _ => format!("    seen.add(row.key({i}))\n"),
    }
}

/// A function of 30 statements, with `extra` more of another kind after the 15th.
fn long_load(name: &str, extra: usize) -> String {
    let mut s = format!("def {name}(row, total, names, seen, log):\n");
    for i in 0..30 {
        s.push_str(&statement(i));
        if i == 14 {
            for j in 0..extra {
                s.push_str(&format!("    log.write(\"checked\", {j})\n"));
            }
        }
    }
    s.push_str("    return total\n");
    s
}

/// A copy at each level: verbatim, renamed, with a string changed, and a long function
/// with three statements added.
fn four_levels_repo() -> TestRepo {
    let r = TestRepo::new();
    r.write("src/east.py", MERGE_ROWS);
    r.write("src/far.py", MERGE_ROWS);
    r.write("src/north.py", PARSE_ROW);
    r.write("src/south.py", READ_ROW);
    r.write("src/orders.py", describe("large"));
    r.write("src/sales.py", describe("big"));
    r.write("importers/east.py", long_load("load_east", 0));
    r.write("importers/west.py", long_load("load_west", 3));
    r.commit("copies at four levels");
    r
}

const FOUR_LEVELS: &str = "Outside tests: 4 families, 8 definitions, 53 lines repeated\n\
                           alike, 91% or more: 2 copies, 32 to 35 lines, 32 repeated\n  \
                           importers/east.py:load_east\n  importers/west.py:load_west\n\
                           identical: 2 copies, 7 lines, 7 repeated\n  \
                           src/east.py:merge_rows\n  src/far.py:merge_rows\n\
                           same but for names: 2 copies, 7 lines, 7 repeated\n  \
                           src/north.py:parse_row\n  src/south.py:read_row\n\
                           same but for names and values: 2 copies, 7 lines, 7 repeated\n  \
                           src/orders.py:describe\n  src/sales.py:describe\n\
                           Tests: 0 families, 0 definitions, 0 lines repeated\n";

#[test]
fn dupes_reports_the_four_levels() {
    let r = four_levels_repo();
    // Each small copy is of at least the size listed and under the size compared for
    // likeness; the long ones are compared.
    for a in [
        "src/east.py:merge_rows",
        "src/north.py:parse_row",
        "src/orders.py:describe",
    ] {
        let size = size_of(&r, a);
        assert!((20..50).contains(&size), "{a}: {size}");
    }
    assert!(size_of(&r, "importers/east.py:load_east") >= 50);
    assert_eq!(run(&r, &["dupes"]).stdout, FOUR_LEVELS);
    assert_eq!(run(&r, &["dupes", "--level", "alike"]).stdout, FOUR_LEVELS);
}

#[test]
fn dupes_level_cuts_before_families() {
    let r = four_levels_repo();
    assert_eq!(
        run(&r, &["dupes", "--level", "names"]).stdout,
        "Outside tests: 2 families, 4 definitions, 14 lines repeated\n\
         identical: 2 copies, 7 lines, 7 repeated\n  src/east.py:merge_rows\n  \
         src/far.py:merge_rows\n\
         same but for names: 2 copies, 7 lines, 7 repeated\n  src/north.py:parse_row\n  \
         src/south.py:read_row\n\
         Tests: 0 families, 0 definitions, 0 lines repeated\n"
    );
    let values = run(&r, &["dupes", "--level", "values"]).stdout;
    assert!(values.starts_with("Outside tests: 3 families,"), "{values}");
    assert!(!values.contains("alike"), "{values}");
    let bad = run_in(
        &tempfile::tempdir().unwrap().path().join("s.db"),
        &r,
        &["dupes", "--level", "loose"],
        2,
    );
    assert!(bad.stderr.contains("loose"), "{}", bad.stderr);
}

/// A request function of 34 statements for `verb`, with `extra` more after the 17th.
fn request(name: &str, verb: &str, extra: usize) -> String {
    let mut s = format!("def {name}(client, url, data):\n");
    for i in 0..34 {
        s.push_str(&match i % 2 {
            0 => format!("    client.headers.set(\"x-{i}\", data.get({i}))\n"),
            _ => format!("    client.check(url, {i})\n"),
        });
        if i == 16 {
            for _ in 0..extra {
                s.push_str("    await client.wait()\n");
            }
        }
    }
    s.push_str(&format!("    return client.send(\"{verb}\", url, data)\n"));
    s
}

/// Three requests that differ by their names and verbs, in two modules: the second's
/// with three statements added.
fn requests_repo() -> TestRepo {
    let r = TestRepo::new();
    for (file, extra) in [("sync.py", 0), ("aio.py", 3)] {
        let file_text = [("patch", "PATCH"), ("post", "POST"), ("put", "PUT")]
            .iter()
            .map(|(name, verb)| request(name, verb, extra))
            .collect::<Vec<_>>()
            .join("\n\n");
        r.write(file, file_text);
    }
    r.commit("requests");
    r
}

#[test]
fn dupes_lists_an_exact_set_inside_an_alike_family() {
    let r = requests_repo();
    // 36 and 39 lines: three of each, less the longest.
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        "Outside tests: 1 family, 6 definitions, 186 lines repeated\n\
         alike, 93% or more: 6 copies, 36 to 39 lines, 186 repeated\n  \
         same but for names and values:\n    aio.py:patch\n    aio.py:post\n    aio.py:put\n  \
         same but for names and values:\n    sync.py:patch\n    sync.py:post\n    sync.py:put\n\
         Tests: 0 families, 0 definitions, 0 lines repeated\n"
    );
}

#[test]
fn dupes_puts_test_code_apart() {
    let r = TestRepo::new();
    let check = func("check_rows", 4);
    let load = func("load_rows", 6);
    r.write("src/a.py", &load);
    r.write("tests/test_a.py", format!("{check}\n\n{load}"));
    r.write("tests/test_b.py", &check);
    r.commit("tests");
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        "Outside tests: 1 family, 2 definitions, 8 lines repeated\n\
         identical: 2 copies, 8 lines, 8 repeated\n  src/a.py:load_rows\n  \
         tests/test_a.py:load_rows\n\
         Tests: 1 family, 2 definitions, 6 lines repeated\n\
         identical: 2 copies, 6 lines, 6 repeated\n  tests/test_a.py:check_rows\n  \
         tests/test_b.py:check_rows\n"
    );
    let v: Value = serde_json::from_str(&run(&r, &["dupes", "--json"]).stdout).unwrap();
    assert_eq!(v["tests"]["definitions"], 2);
    assert_eq!(v["tests"]["lines_repeated"], 6);
}

/// The keys of a JSON object, sorted.
fn keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

/// Whether the first object of `text` at `indent` spaces after `from` has `keys` in
/// this order.
fn keys_in_order(text: &str, from: &str, indent: usize, keys: &[&str]) -> bool {
    let text = &text[text.find(from).unwrap()..];
    let at: Vec<usize> = keys
        .iter()
        .map(|k| {
            text.find(&format!("\n{}\"{k}\":", " ".repeat(indent)))
                .unwrap_or(usize::MAX)
        })
        .collect();
    at.windows(2).all(|w| w[0] < w[1]) && at.iter().all(|&i| i != usize::MAX)
}

#[test]
fn dupes_json_matches_the_contract() {
    let r = four_levels_repo();
    let out = run(&r, &["dupes", "--json"]).stdout;
    assert!(out.starts_with("{\n  \"commit\""), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(keys(&v), ["code", "commit", "tests"]);
    assert_dupes_keys_in_the_contract_order(&out);
    assert_dupes_sections(&v, &r);
    assert_dupes_families(&v, &r);
    assert_dupes_exact_numbered_by_set();
}

// The keys of the whole answer, of `code`, of a family and of a definition come in the
// contract's order.
fn assert_dupes_keys_in_the_contract_order(out: &str) {
    assert!(
        keys_in_order(out, "{", 2, &["commit", "code", "tests"]),
        "{out}"
    );
    assert!(
        keys_in_order(
            out,
            "\"code\"",
            4,
            &["families", "definitions", "lines_repeated"]
        ),
        "{out}"
    );
    assert!(
        keys_in_order(
            out,
            "\"families\"",
            8,
            &["level", "likeness", "lines_repeated", "definitions"]
        ),
        "{out}"
    );
    assert!(
        keys_in_order(out, "\"definitions\": [", 12, &["address", "lines", "size"]),
        "{out}"
    );
}

// The commit, and the keys and counts of the `code` and `tests` sections.
fn assert_dupes_sections(v: &Value, r: &TestRepo) {
    assert_eq!(v["commit"], r.git(&["rev-parse", "HEAD"]).trim());
    for section in ["code", "tests"] {
        assert_eq!(
            keys(&v[section]),
            ["definitions", "families", "lines_repeated"]
        );
    }
    assert_eq!(v["code"]["definitions"], 8);
    assert_eq!(v["code"]["lines_repeated"], 53);
    assert_eq!(v["tests"]["families"], serde_json::json!([]));
    assert_eq!(v["tests"]["definitions"], 0);
    assert_eq!(v["tests"]["lines_repeated"], 0);
}

// The families of `code`: their levels, the keys of each, and the definitions listed.
fn assert_dupes_families(v: &Value, r: &TestRepo) {
    let families = v["code"]["families"].as_array().unwrap();
    let levels: Vec<&str> = families
        .iter()
        .map(|f| f["level"].as_str().unwrap())
        .collect();
    assert_eq!(levels, ["alike", "identical", "names", "values"]);
    // `likeness` for the alike family only; no `exact` where no set has two members.
    let alike = &families[0];
    assert_eq!(
        keys(alike),
        ["definitions", "level", "likeness", "lines_repeated"]
    );
    let likeness = alike["likeness"].as_f64().unwrap();
    assert!((0.91..0.92).contains(&likeness), "{likeness}");
    assert_eq!(alike["lines_repeated"], 32);
    let east = &alike["definitions"][0];
    assert_eq!(keys(east), ["address", "lines", "size"]);
    assert_eq!(east["address"], "importers/east.py:load_east");
    assert_eq!(east["lines"], 32);
    assert_eq!(east["size"], size_of(r, "importers/east.py:load_east"));
    for f in &families[1..] {
        assert_eq!(keys(f), ["definitions", "level", "lines_repeated"]);
        for d in f["definitions"].as_array().unwrap() {
            assert_eq!(keys(d), ["address", "lines", "size"]);
            assert_eq!(d["lines"], 7);
        }
    }
    assert_eq!(
        families[2]["definitions"],
        serde_json::json!([
            {"address": "src/north.py:parse_row", "lines": 7,
             "size": size_of(r, "src/north.py:parse_row")},
            {"address": "src/south.py:read_row", "lines": 7,
             "size": size_of(r, "src/south.py:read_row")},
        ])
    );
}

// `exact` in an alike family, numbered by set.
fn assert_dupes_exact_numbered_by_set() {
    let r = requests_repo();
    let out = run(&r, &["dupes", "--json"]).stdout;
    assert!(
        keys_in_order(
            &out,
            "\"definitions\": [",
            12,
            &["address", "lines", "size", "exact"]
        ),
        "{out}"
    );
    let v: Value = serde_json::from_str(&out).unwrap();
    let family = &v["code"]["families"][0];
    assert_eq!(family["level"], "alike");
    let exact: Vec<(&str, &Value)> = family["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(keys(d), ["address", "exact", "lines", "size"]);
            (d["address"].as_str().unwrap(), &d["exact"])
        })
        .collect();
    let set = |n: u32| serde_json::json!({"set": n, "level": "values"});
    assert_eq!(
        exact,
        [
            ("aio.py:patch", &set(1)),
            ("aio.py:post", &set(1)),
            ("aio.py:put", &set(1)),
            ("sync.py:patch", &set(2)),
            ("sync.py:post", &set(2)),
            ("sync.py:put", &set(2)),
        ]
    );
}

/// A file over its budget when `dupes` parses it, the history already indexed: the run
/// fails naming it, as the index does, and prints no report.
#[test]
fn dupes_over_the_file_budget_fails_naming_the_file() {
    let r = copies_repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    run_in(&store, &r, &["index"], 0);
    // A budget of 0 is no limit; a nanosecond is spent before any file is parsed.
    let out = run_in(&store, &r, &["dupes", "--file-budget", "0.000000001"], 1);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr
            .contains("leyline: src/east.py took longer than 0.000000001 s to analyse"),
        "{}",
        out.stderr
    );
}

#[test]
fn dupes_of_an_empty_report_prints_both_headings() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.commit("nothing");
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!("Outside tests: 0 families, 0 definitions, 0 lines repeated\n{NO_TESTS}")
    );
    let v: Value = serde_json::from_str(&run(&r, &["dupes", "--json"]).stdout).unwrap();
    let empty = serde_json::json!({"families": [], "definitions": 0, "lines_repeated": 0});
    assert_eq!(v["code"], empty);
    assert_eq!(v["tests"], empty);
}

#[test]
fn the_readme_dupes_example_is_real_output() {
    let r = four_levels_repo();
    let out = run(&r, &["dupes"]);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!("$ leyline dupes\n{}{}```", out.stderr, out.stdout);
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

/// A function and its rewrite under another name: they keep their parameters, their cursor
/// lines and their last lines: a score of about 0.4, over the last pass's floor and
/// under what the similarity pass links at.
const FETCH_ROWS: &str = "def fetch_rows(conn, table, limit):\n    cursor = conn.cursor()\n    \
                          cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    \
                          cursor.close()\n    if limit:\n        rows = rows[:limit]\n    return rows\n";
const LOAD_TABLE: &str = "def load_table(conn, table, limit):\n    cursor = conn.cursor()\n    \
                          cursor.execute(table)\n    rows = []\n    for line in cursor:\n        \
                          if line:\n            rows.append(line.split(\",\"))\n    \
                          if limit:\n        rows = rows[:limit]\n    return rows\n";

/// A caller of `callee`, named `name`.
fn caller(name: &str, callee: &str) -> String {
    format!(
        "def {name}(conn):\n    rows = {callee}(conn, \"orders\", 10)\n    print(len(rows), \"rows\")\n    return rows\n"
    )
}

/// A file of the function and its two callers.
fn rows_file(function: &str, callee: &str) -> String {
    [
        function,
        &caller("report", callee),
        &caller("summary", callee),
    ]
    .join("\n\n")
}

/// The events of `target` at `at`, parsed.
fn events_json(r: &TestRepo, store: &std::path::Path, target: &str, at: &str) -> Vec<Value> {
    let out = run_in(store, r, &["lineage", target, "--at", at, "--json"], 0).stdout;
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    v["events"].as_array().unwrap().clone()
}

/// The guess of the pass that follows what the users of a name did: set, and under
/// the 0.55 that the similarity pass links at (so that no other pass made the link).
fn low_guess(event: &Value) -> f64 {
    let g = event["guess"]
        .as_f64()
        .unwrap_or_else(|| panic!("no guess on {event}"));
    assert!(
        g < 0.55,
        "a guess of {g} is a link some other pass makes: {event}"
    );
    g
}

#[test]
fn a_rename_its_users_followed_is_a_guess_in_lineage_and_diff() {
    let r = TestRepo::new();
    r.write("a.py", rows_file(FETCH_ROWS, "fetch_rows"));
    let c1 = r.commit("create");
    r.write("a.py", rows_file(LOAD_TABLE, "load_table"));
    let c2 = r.commit("rename, rewrite and update the callers");
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");

    let events = events_json(&r, &store, "a.py:load_table", "HEAD");
    let kinds: Vec<(&str, &str)> = events
        .iter()
        .map(|e| (e["commit"].as_str().unwrap(), e["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [
            (c1.as_str(), "created"),
            (c2.as_str(), "renamed"),
            (c2.as_str(), "body_changed")
        ]
    );
    assert_eq!(events[0]["address"], "a.py:fetch_rows");
    assert_eq!(events[1]["from"], "a.py:fetch_rows");
    assert_eq!(events[1]["address"], "a.py:load_table");
    let guess = low_guess(&events[1]);
    assert_eq!(events[2]["guess"].as_f64(), Some(guess));

    // The callers only swapped a name, and are linked without a guess.
    for caller in ["report", "summary"] {
        let events = events_json(&r, &store, &format!("a.py:{caller}"), "HEAD");
        assert_eq!(events.last().unwrap()["commit"], c2.as_str());
        assert!(events.iter().all(|e| e["guess"].is_null()), "{events:?}");
    }

    let out = run_in(&store, &r, &["diff", &c1, &c2, "--json", "--no-deps"], 0).stdout;
    let v: Value = serde_json::from_str(&out).unwrap();
    // Its content is not identical, so the pair is a `changed` entry that says where
    // it was, not a `moved` one.
    assert_eq!(v["moved"], serde_json::json!([]), "{out}");
    let pair = &v["changed"][0];
    assert_eq!(pair["address"], "a.py:load_table");
    assert_eq!(pair["from"], "a.py:fetch_rows");
    assert_eq!(pair["guess"].as_f64(), Some(guess));
    let changed: Vec<(&str, &str)> = v["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["address"].as_str().unwrap(), e["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        changed,
        [
            ("a.py:load_table", "body_changed"),
            ("a.py:report", "identifiers_changed"),
            ("a.py:summary", "identifiers_changed"),
        ],
        "{out}"
    );
    assert_eq!(v["references_updated"], serde_json::json!([]), "{out}");
}

#[test]
fn a_guessed_rename_on_a_branch_survives_the_merge() {
    let r = TestRepo::new();
    r.write("a.py", rows_file(FETCH_ROWS, "fetch_rows"));
    r.write("b.py", "def lookup(key):\n    return key.strip().lower()\n");
    let c1 = r.commit("create");
    r.branch("feat");
    r.switch("feat");
    r.write("a.py", rows_file(LOAD_TABLE, "load_table"));
    let c2 = r.commit("rename, rewrite and update the callers");
    r.switch("main");
    r.write("b.py", "def lookup(key):\n    return key.strip().upper()\n");
    r.commit("an unrelated change");
    let merge = r.merge("feat", "merge");
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");

    let events = events_json(&r, &store, "a.py:load_table", &merge);
    let kinds: Vec<(&str, &str)> = events
        .iter()
        .map(|e| (e["commit"].as_str().unwrap(), e["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [
            (c1.as_str(), "created"),
            (c2.as_str(), "renamed"),
            (c2.as_str(), "body_changed")
        ]
    );
    let guess = low_guess(&events[1]);
    assert_eq!(events[2]["guess"].as_f64(), Some(guess));
    assert!(events.iter().all(|e| e["commit"] != merge.as_str()));
}

// ---------------------------------------------------------------------------------------
// Rust: the commands on a small Rust repository

#[test]
fn rust_defs_lists_impl_blocks_and_their_methods() {
    let h = common::rust_history();
    // Each line is the address (which may hold spaces), the kind and the shape's prefix.
    let rows: Vec<(String, String)> = h
        .run(&["defs"])
        .stdout
        .lines()
        .map(|l| {
            let (rest, shape) = l.rsplit_once(' ').unwrap();
            assert!(shape.len() == 12 && shape.chars().all(|c| c.is_ascii_hexdigit()));
            let (address, kind) = rest.trim_end().rsplit_once(' ').unwrap();
            (address.trim_end().to_string(), kind.to_string())
        })
        .collect();
    let expected = [
        ("src/shapes.rs", "module"),
        ("src/shapes.rs:Foo", "struct"),
        ("src/shapes.rs:impl Foo", "impl"),
        ("src/shapes.rs:impl Foo.new", "function"),
        ("src/shapes.rs:Bar", "struct"),
        ("src/shapes.rs:impl Bar", "impl"),
        ("src/shapes.rs:impl Bar.label", "function"),
        ("src/shapes.rs:impl Bar.area", "function"),
        ("src/shapes.rs:impl fmt::Display for Foo", "impl"),
        ("src/shapes.rs:impl fmt::Display for Foo.fmt", "function"),
        ("src/shapes.rs:impl fmt::Display for Bar", "impl"),
        ("src/shapes.rs:impl fmt::Display for Bar.fmt", "function"),
        ("src/shapes.rs:resize", "function"),
        ("src/shapes.rs:clamp_value", "function"),
        ("src/util.rs", "module"),
        ("src/util.rs:twice", "function"),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(a, k)| (a.to_string(), k.to_string()))
        .collect();
    assert_eq!(rows, expected);
}

/// A rename, a function moved between files, and a method moved between two `impl`
/// blocks of one file; and the body of a trait impl's method edited, by an address with
/// a path in the trait and spaces.
#[test]
fn rust_lineage_across_a_rename_and_two_moves() {
    let h = common::rust_history();
    let s = |i: usize| &h.c[i][..7];
    let lineage = |target: &str| h.run(&["lineage", target, "--all"]).stdout;
    let head = |path: &str, name: &str, now: &str| {
        format!(
            "lineage {}  {now}\n",
            lineage_id(&h.c[0], path, name).short()
        )
    };
    assert_eq!(
        lineage("resize"),
        format!(
            "{}2026-01-01  {}  created as src/shapes.rs:scale\n\
             2026-01-01  {}  renamed scale -> resize\n",
            head("src/shapes.rs", "scale", "src/shapes.rs:resize"),
            s(0),
            s(1)
        )
    );
    assert_eq!(
        lineage("src/shapes.rs:clamp_value"),
        format!(
            "{}2026-01-01  {}  created as src/util.rs:clamp_value\n\
             2026-01-01  {}  moved to src/shapes.rs\n",
            head("src/util.rs", "clamp_value", "src/shapes.rs:clamp_value"),
            s(0),
            s(2)
        )
    );
    assert_eq!(
        lineage("src/shapes.rs:impl Bar.area"),
        format!(
            "{}2026-01-01  {}  created as src/shapes.rs:impl Foo.area\n\
             2026-01-01  {}  moved to src/shapes.rs:impl Bar.area\n",
            head(
                "src/shapes.rs",
                "impl Foo.area",
                "src/shapes.rs:impl Bar.area"
            ),
            s(0),
            s(3)
        )
    );
    let fmt = "src/shapes.rs:impl fmt::Display for Foo.fmt";
    assert_eq!(
        lineage(fmt),
        format!(
            "{}2026-01-01  {}  created as {fmt}\n2026-01-01  {}  body changed\n",
            head("src/shapes.rs", "impl fmt::Display for Foo.fmt", fmt),
            s(0),
            s(1)
        )
    );
}

#[test]
fn rust_diff_human_output_is_exact() {
    let h = common::rust_history();
    let expected = "Changed (1)\n  \
                    src/shapes.rs:impl fmt::Display for Foo.fmt  body changed\n\
                    Moved or renamed, content identical (3)\n  \
                    src/util.rs:clamp_value -> src/shapes.rs:clamp_value\n  \
                    src/shapes.rs:impl Foo.area -> src/shapes.rs:impl Bar.area\n  \
                    src/shapes.rs:scale -> src/shapes.rs:resize\n\
                    References updated only: 0\n\
                    Formatting, comments and docs only: 0 files\n\
                    Dependencies: rust: no indexer for this language.\n";
    assert_eq!(h.run(&["diff", "HEAD~3", "HEAD"]).stdout, expected);
    assert_eq!(
        h.run(&["diff", "HEAD~3", "HEAD", "--no-deps"]).stdout,
        format!(
            "Without the dependency half (--no-deps): changes through a dependency are not \
             looked for.\n{expected}"
        )
    );
    let v = h.diff("HEAD~3", "HEAD");
    assert_eq!(
        v["dependency_half"]["languages"],
        serde_json::json!([common::no_indexer("rust")])
    );
}

/// An inline module of 11 lines, the same in three files.
const RUST_HELPERS: &str = "mod helpers {
    pub fn merge_rows(left: &[u32], right: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for key in left {
            out.push(*key + 1);
        }
        for key in right {
            out.push(*key * 2);
        }
        out.sort();
        out
    }
}
";

/// Known behaviour, kept: an inline `mod` is a module, and `dupes` reports no module
/// as a unit, so three identical inline modules are not one group as three identical
/// Python classes would be; the functions inside them are reported.
#[test]
fn rust_dupes_reports_the_members_of_an_inline_module_not_the_module() {
    let r = TestRepo::new();
    r.write("src/a.rs", RUST_HELPERS);
    r.write("src/b.rs", RUST_HELPERS);
    r.write(
        "src/c.rs",
        format!("pub fn top() -> u32 {{\n    1\n}}\n\n{RUST_HELPERS}"),
    );
    r.commit("three copies of an inline module");
    let expected = format!(
        "Outside tests: 1 family, 3 definitions, 22 lines repeated\n\
         identical: 3 copies, 11 lines, 22 repeated\n  src/a.rs:helpers.merge_rows\n  \
         src/b.rs:helpers.merge_rows\n  src/c.rs:helpers.merge_rows\n{NO_TESTS}"
    );
    assert_eq!(run(&r, &["dupes"]).stdout, expected);
    assert_eq!(identical(&r, &[]), expected);
}

/// The third thing that must not happen: one trait's impl replaced by another's, each
/// with a method `fmt`. The two `fmt` are not linked: the old block and its `fmt` are
/// removed, the new block and its `fmt` added.
#[test]
fn rust_an_impl_of_another_trait_does_not_carry_its_method_on() {
    let r = TestRepo::new();
    let file = |block: &str| {
        format!(
            "use std::fmt;\n\npub struct Foo {{\n    pub width: u32,\n    pub height: u32,\n}}\n\n{block}"
        )
    };
    r.write(
        "src/shapes.rs",
        file(
            "impl fmt::Display for Foo {\n    \
             fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n        \
             write!(f, \"{}x{}\", self.width, self.height)\n    }\n}\n",
        ),
    );
    let c0 = r.commit("display");
    r.write(
        "src/shapes.rs",
        file(
            "impl fmt::Debug for Foo {\n    \
             fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n        \
             f.debug_struct(\"Foo\").field(\"width\", &self.width).finish()\n    }\n}\n",
        ),
    );
    let c1 = r.commit("debug instead");
    assert_eq!(
        run(&r, &["diff", &c0, &c1, "--no-deps"]).stdout,
        "Without the dependency half (--no-deps): changes through a dependency are not \
         looked for.\n\
         Added (2)\n  src/shapes.rs:impl fmt::Debug for Foo\n  \
         src/shapes.rs:impl fmt::Debug for Foo.fmt\n\
         Removed (2)\n  src/shapes.rs:impl fmt::Display for Foo\n  \
         src/shapes.rs:impl fmt::Display for Foo.fmt\n\
         References updated only: 0\n\
         Formatting, comments and docs only: 0 files\n\
         Dependencies: rust: no indexer for this language.\n"
    );
}

/// A file renamed with `git mv` in the commit that also changes its importer's paths
/// from `crate::a` to `crate::b`. Known behaviour, kept: the renamed file is one move;
/// the importing module, whose `use` line changed, is "references updated"; a function
/// that writes the path `crate::a::helper` in its body is "body changed"; a function
/// that calls the imported name alone is not reported.
#[test]
fn rust_a_renamed_file_and_its_importer() {
    let r = TestRepo::new();
    let helper = "pub fn helper(x: u32) -> u32 {\n    let y = x * 3;\n    if y > 10 { y - 1 } else { y + 1 }\n}\n";
    let user = |m: &str| {
        format!(
            "use crate::{m}::helper;\n\npub fn run(x: u32) -> u32 {{\n    \
             let a = helper(x);\n    let b = crate::{m}::helper(a);\n    a + b\n}}\n\n\
             pub fn short(x: u32) -> u32 {{\n    helper(x) + helper(x + 1)\n}}\n"
        )
    };
    r.write("src/a.rs", helper);
    r.write("src/user.rs", user("a"));
    let c0 = r.commit("helper and its user");
    r.git(&["mv", "src/a.rs", "src/b.rs"]);
    r.write("src/user.rs", user("b"));
    let c1 = r.commit("rename a to b");
    assert_eq!(
        run(&r, &["diff", &c0, &c1, "--no-deps"]).stdout,
        "Without the dependency half (--no-deps): changes through a dependency are not \
         looked for.\n\
         Changed (1)\n  src/user.rs:run  body changed\n\
         Moved or renamed, content identical (1)\n  src/a.rs -> src/b.rs\n\
         References updated only: 1\n\
         Formatting, comments and docs only: 0 files\n\
         Dependencies: rust: no indexer for this language.\n"
    );
    let v: serde_json::Value =
        serde_json::from_str(&run(&r, &["diff", &c0, &c1, "--json", "--no-deps"]).stdout).unwrap();
    assert_eq!(v["references_updated"], common::updated(&["src/user.rs"]));
    assert_eq!(
        v["moved"],
        serde_json::json!([{
            "from": "src/a.rs", "to": "src/b.rs", "references_updated": false, "guess": null
        }])
    );
    assert_eq!(
        v["changed"],
        serde_json::json!([{
            "address": "src/user.rs:run", "from": null, "kind": "body_changed",
            "renaming": [], "guess": null
        }])
    );
}
