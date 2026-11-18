//! Scripted histories through `montjoie index` and `montjoie lineage`, with golden output.

mod common;

use assert_cmd::Command;
use common::{guessed_class, lineage_id, run, run_in};
use montjoie_testkit::TestRepo;
use serde_json::Value;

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
    let mut ids = Vec::new();
    for n in 0..4 {
        r.write("a.py", format!("def f():\n    return {n}\n"));
        ids.push(r.commit(&format!("c{n}")));
    }
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", r.path().display()),
        clone.to_str().unwrap(),
    ]);
    let mut cmd = Command::cargo_bin("montjoie").unwrap();
    let store = dest.path().join("s.db");
    let out = cmd
        .arg("-C")
        .arg(&clone)
        .arg("--store")
        .arg(&store)
        .args(["lineage", "f"])
        .assert()
        .success()
        .get_output()
        .clone();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.ends_with("; the history is shallow\n"), "{stderr}");
    let stdout = String::from_utf8(out.stdout).unwrap();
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
    let idx = Command::cargo_bin("montjoie")
        .unwrap()
        .arg("-C")
        .arg(&clone)
        .arg("--store")
        .arg(&store)
        .args(["index", "--json"])
        .assert()
        .success()
        .get_output()
        .clone();
    let v: Value = serde_json::from_slice(&idx.stdout).unwrap();
    assert_eq!(v["shallow"], true);

    // Deepened: the next command says the stored lineages were rebuilt, in one line,
    // and answers as a fresh store does.
    r.git(&[
        "-C",
        clone.to_str().unwrap(),
        "fetch",
        "--quiet",
        "--unshallow",
    ]);
    let lineage = |store: &std::path::Path| {
        let out = Command::cargo_bin("montjoie")
            .unwrap()
            .arg("-C")
            .arg(&clone)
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
    };
    let (stdout, stderr) = lineage(&store);
    assert_eq!(
        stderr,
        "montjoie: the history is deeper than when it was indexed (a shallow clone was \
         deepened); the stored lineages were cleared and computed again\n\
         indexed history: 4 commits (4 processed, 0 already done), 5 events\n"
    );
    let (fresh, fresh_stderr) = lineage(&dest.path().join("fresh.db"));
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
    let (_, stderr) = lineage(&store);
    assert_eq!(
        stderr,
        "indexed history: 4 commits (0 processed, 4 already done), 0 events\n"
    );
}

#[cfg(unix)]
#[test]
fn an_absolute_path_through_a_symlink_to_a_deleted_file_resolves() {
    let r = TestRepo::new();
    r.write("src/gone.py", "def f():\n    return 1\n");
    r.write("src/kept.py", "def g():\n    return 2\n");
    r.commit("two files");
    r.remove("src/gone.py");
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("link");
    std::os::unix::fs::symlink(r.path().join("src"), &link).unwrap();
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
    let r = TestRepo::new();
    r.write("we\nird.py", "def f():\n    return 1\n");
    r.commit("odd name");
    let out = run(&r, &["lineage", "f"]).stdout;
    assert_eq!(out.lines().count(), 2, "{out}");
    assert!(out.contains("  we\\nird.py:f\n"), "{out}");
    assert!(out.contains("created as we\\nird.py:f\n"), "{out}");
    let v: Value = serde_json::from_str(&run(&r, &["lineage", "f", "--json"]).stdout).unwrap();
    assert_eq!(v["address"], "we\nird.py:f");
    assert_eq!(v["events"][0]["address"], "we\nird.py:f");
}

#[test]
fn the_readme_lineage_example_is_real_output() {
    let (r, _) = invoice_history();
    let out = run(&r, &["lineage", "cancel_invoice"]);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!(
        "$ montjoie lineage cancel_invoice\n{}{}```",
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
Dependencies: python: scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH.
";

#[test]
fn diff_human_output_is_exact() {
    let (r, c1, c2) = billing_history();
    let out = run(&r, &["diff", &c1, &c2]);
    assert_eq!(out.stdout, DIFF_HUMAN);
    assert!(
        out.stderr
            .contains("indexed history: 2 commits (2 processed, 0 already done), "),
        "{}",
        out.stderr
    );
    // `B` defaults to `HEAD`.
    assert_eq!(run(&r, &["diff", &c1]).stdout, DIFF_HUMAN);
}

#[test]
fn diff_all_lists_reference_updates() {
    let (r, c1, _) = billing_history();
    let out = run(&r, &["diff", &c1, "--all"]).stdout;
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
Dependencies: python: scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH.
";
    assert_eq!(run(&r, &["diff", &c1]).stdout, format!("{head}{tail}"));
    assert_eq!(
        run(&r, &["diff", &c1, "--all"]).stdout,
        format!("{head}  pkg/util.py:show\n{tail}")
    );
    let v: Value = serde_json::from_str(&run(&r, &["diff", &c1, "--json"]).stdout).unwrap();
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
    let raw = run(&r, &["diff", &c1, &c2, "--json"]).stdout;
    let v: Value = serde_json::from_str(&raw).unwrap();
    // The scores of the guesses, as the matcher gives them.
    assert_eq!(v["changed"][2]["guess"].as_f64(), Some(0.875));
    // The file followed its one function, whose own link is that guess.
    assert_eq!(v["moved"][0]["guess"].as_f64(), Some(0.875));
    let expected = format!(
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
        "status": "unavailable",
        "reason": "scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH",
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
    );
    assert_eq!(raw, expected);
}

#[test]
fn diff_of_identical_commits_prints_three_lines() {
    let (r, _, c2) = billing_history();
    let expected = "References updated only: 0\n\
                    Formatting, comments and docs only: 0 files\n\
                    Dependencies: python: scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH.\n";
    assert_eq!(run(&r, &["diff", &c2, &c2]).stdout, expected);
    assert_eq!(run(&r, &["diff", "HEAD"]).stdout, expected);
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
        assert_eq!(out.stderr, format!("montjoie: unknown revision: {named}\n"));
    }
}

#[test]
fn diff_escapes_a_hostile_file_name() {
    let r = TestRepo::new();
    r.write("we\nird.py", "def f():\n    return 1\n");
    let c1 = r.commit("odd name");
    r.write("we\nird.py", "def f():\n    return 2\n");
    r.commit("edit");
    let out = run(&r, &["diff", &c1]).stdout;
    assert!(out.contains("\n  we\\nird.py:f  body changed\n"), "{out}");
}

#[test]
fn the_readme_diff_example_is_real_output() {
    let (r, c1, _) = billing_history();
    let out = run(&r, &["diff", "HEAD~1"]);
    assert_eq!(out.stdout, run(&r, &["diff", &c1]).stdout);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!("$ montjoie diff HEAD~1\n{}{}```", out.stderr, out.stdout);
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
    let out = run(&r, &["diff", &c1]).stdout;
    let expected = "\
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
Dependencies: python: scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH.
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

/// (size, first 12 hex of the tree) of the definition at `address`, from `defs --json`.
fn size_and_tree(r: &TestRepo, address: &str) -> (u64, String) {
    let v: Value = serde_json::from_str(&run(r, &["defs", "--json"]).stdout).unwrap();
    let d = v["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["address"] == address)
        .unwrap();
    (
        d["size"].as_u64().unwrap(),
        d["tree"].as_str().unwrap()[..12].to_string(),
    )
}

/// The size of a class with its methods: the sum of the stored sizes of each.
fn whole_size(r: &TestRepo, class: &str, methods: &[&str]) -> u64 {
    let (own, _) = size_and_tree(r, class);
    methods
        .iter()
        .map(|m| size_and_tree(r, &format!("{class}.{m}")).0)
        .sum::<u64>()
        + own
}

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

#[test]
fn copies_are_grouped_and_ordered() {
    let r = copies_repo();
    let (small, small_tree) = size_and_tree(&r, "src/north.py:parse_row");
    let (big, big_tree) = size_and_tree(&r, "src/east.py:merge_rows");
    assert!(small >= 20 && big > 2 * small, "{small} {big}");
    let out = run(&r, &["dupes"]);
    let items = big + 2 * small;
    assert_eq!(
        out.stdout,
        format!(
            "2 copies, size {big}  {big_tree}\n  src/east.py:merge_rows\n  src/far.py:merge_rows\n\
             3 copies, size {small}  {small_tree}\n  src/north.py:parse_row\n  \
             src/south.py:parse_row\n  src/west.py:parse_row\n\
             2 groups, 5 definitions, {items} items duplicated\n"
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
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        "0 groups, 0 definitions, 0 items duplicated\n"
    );
}

#[test]
fn classes_with_the_same_shell_and_different_methods_are_not_copies() {
    let r = TestRepo::new();
    r.write("a.py", class_of(&[("load", 3), ("save", 4)]));
    r.write("b.py", class_of(&[("load", 3), ("save", 5)]));
    r.commit("shells");
    let (size, tree) = size_and_tree(&r, "a.py:Importer.load");
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!(
            "2 copies, size {size}  {tree}\n  a.py:Importer.load\n  b.py:Importer.load\n\
             1 group, 2 definitions, {size} items duplicated\n"
        )
    );
}

#[test]
fn an_identical_class_is_one_group_not_one_per_method() {
    let r = TestRepo::new();
    r.write("a.py", class_of(&[("load", 3), ("save", 4)]));
    r.write("b.py", class_of(&[("load", 3), ("save", 4)]));
    r.commit("twins");
    let (own, tree) = size_and_tree(&r, "a.py:Importer");
    assert!(own < 20);
    let size = whole_size(&r, "a.py:Importer", &["load", "save"]);
    assert!(size >= 20);
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!(
            "2 copies, size {size}  {tree}\n  a.py:Importer\n  b.py:Importer\n\
             1 group, 2 definitions, {size} items duplicated\n"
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
    let class = whole_size(&r, "a.py:Importer", &["load", "save"]);
    let (load, load_tree) = size_and_tree(&r, "a.py:Importer.load");
    let (_, class_tree) = size_and_tree(&r, "a.py:Importer");
    assert!(class > load);
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!(
            "2 copies, size {class}  {class_tree}\n  a.py:Importer\n  a2.py:Importer\n\
             3 copies, size {load}  {load_tree}\n  a.py:Importer.load\n  a2.py:Importer.load\n  \
             b.py:Other.load\n\
             2 groups, 5 definitions, {} items duplicated\n",
            class + load
        )
    );
}

#[test]
fn modules_are_not_reported() {
    let r = TestRepo::new();
    r.write("a.py", func("parse_row", 3));
    r.write("b.py", func("parse_row", 3));
    r.commit("twin files");
    let (size, tree) = size_and_tree(&r, "a.py:parse_row");
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!(
            "2 copies, size {size}  {tree}\n  a.py:parse_row\n  b.py:parse_row\n\
             1 group, 2 definitions, {size} items duplicated\n"
        )
    );
}

#[test]
fn the_path_filter_keeps_groups_touching_it() {
    let r = copies_repo();
    r.write("docs/x.py", func("merge_rows", 8));
    r.commit("more");
    let (small, small_tree) = size_and_tree(&r, "src/north.py:parse_row");
    let (big, big_tree) = size_and_tree(&r, "src/east.py:merge_rows");
    let small_group = format!(
        "3 copies, size {small}  {small_tree}\n  src/north.py:parse_row\n  \
         src/south.py:parse_row\n  src/west.py:parse_row\n"
    );
    let big_group = format!(
        "3 copies, size {big}  {big_tree}\n  docs/x.py:merge_rows\n  src/east.py:merge_rows\n  \
         src/far.py:merge_rows\n"
    );
    let line = |groups: u64, defs: u64, items: u64| {
        let g = if groups == 1 { "group" } else { "groups" };
        format!("{groups} {g}, {defs} definitions, {items} items duplicated\n")
    };
    // Group size is size * (members - 1): 2 * big against 2 * small.
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        format!(
            "{big_group}{small_group}{}",
            line(2, 6, 2 * big + 2 * small)
        )
    );
    assert_eq!(
        run(&r, &["dupes", "src/north.py"]).stdout,
        format!("{small_group}{}", line(1, 3, 2 * small))
    );
    assert_eq!(
        run(&r, &["dupes", "docs"]).stdout,
        format!("{big_group}{}", line(1, 3, 2 * big))
    );
    let none = run(&r, &["dupes", "nowhere"]);
    assert_eq!(none.stdout, "0 groups, 0 definitions, 0 items duplicated\n");
    assert!(
        none.stderr
            .contains("montjoie: no indexed file matches nowhere\n"),
        "{}",
        none.stderr
    );
    let v: Value = serde_json::from_str(&run(&r, &["dupes", "nowhere", "--json"]).stdout).unwrap();
    assert_eq!(v["groups"], serde_json::json!([]));
}

#[test]
fn dupes_json_matches_the_contract() {
    let r = copies_repo();
    let out = run(&r, &["dupes", "--json"]).stdout;
    let v: Value = serde_json::from_str(&out).unwrap();
    let at = |key: &str| out.find(&format!("\n  \"{key}\":")).unwrap();
    assert!(
        at("commit") < at("groups") && at("groups") < at("items_duplicated"),
        "{out}"
    );
    assert_eq!(v["commit"], r.git(&["rev-parse", "HEAD"]).trim());
    let g = v["groups"].as_array().unwrap();
    assert_eq!(g.len(), 2);
    let first = &out[out.find("\"groups\"").unwrap()..];
    let in_group = |key: &str| first.find(&format!("\n      \"{key}\":")).unwrap();
    assert!(
        in_group("tree") < in_group("size") && in_group("size") < in_group("definitions"),
        "{out}"
    );
    assert_eq!(g[0]["tree"].as_str().unwrap().len(), 64);
    assert_eq!(
        g[0]["definitions"],
        serde_json::json!(["src/east.py:merge_rows", "src/far.py:merge_rows"])
    );
    assert_eq!(g[1]["definitions"].as_array().unwrap().len(), 3);
    let total: u64 = g
        .iter()
        .map(|g| {
            g["size"].as_u64().unwrap() * (g["definitions"].as_array().unwrap().len() as u64 - 1)
        })
        .sum();
    assert_eq!(v["items_duplicated"], total);
    assert!(out.starts_with("{\n  \"commit\""), "{out}");
}

#[test]
fn the_summary_line_is_always_printed() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.commit("nothing");
    assert_eq!(
        run(&r, &["dupes"]).stdout,
        "0 groups, 0 definitions, 0 items duplicated\n"
    );
    let v: Value = serde_json::from_str(&run(&r, &["dupes", "--json"]).stdout).unwrap();
    assert_eq!(v["items_duplicated"], 0);
}

#[test]
fn the_readme_dupes_example_is_real_output() {
    let r = copies_repo();
    let out = run(&r, &["dupes"]);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    let block = format!("$ montjoie dupes\n{}{}```", out.stderr, out.stdout);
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

    let out = run_in(&store, &r, &["diff", &c1, &c2, "--json"], 0).stdout;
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
