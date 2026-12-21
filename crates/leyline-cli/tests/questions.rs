//! The question commands (design 6.3). `users`, `uses` and `reach`: scripted histories
//! whose commits each name their index in `.fake-index.pyi`, and the stand-in indexers
//! found through the child's environment. `changed`, `changes`, `origin` and `copies`:
//! scripted histories, with no indexer.

mod common;

use common::{History, Out, after_progress};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};

fn python() -> &'static sorcerer_leyline_lang::Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

/// Writes `files`, gives the fake indexer `index` and commits.
fn commit(h: &mut History, files: &[(&str, &str)], index: FakeIndex) {
    for (path, text) in files {
        h.write(path, text);
    }
    h.fake("one", index.scip());
    h.commit("one");
}

/// The full id of `HEAD`.
fn head(h: &History) -> String {
    h.r.git(&["rev-parse", "HEAD"])
}

fn parsed(out: &Out) -> Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

/// `a.py:f` is written by `g` and `h` of `b.py`; `c.py` has an `f` of its own, which its
/// `m` writes; `g` also calls `len` twice.
const CALLS: [(&str, &str); 3] = [
    ("a.py", "def f(x):\n    return x\n\ndef k():\n    pass\n"),
    (
        "b.py",
        "from a import f\n\ndef g():\n    return f(1) + len([]) + len([])\n\ndef h():\n    f(2)\n",
    ),
    ("c.py", "def f():\n    pass\n\n\ndef m():\n    f()\n"),
];

/// [`CALLS`], every name of `g` and `m` resolved, and the `f` of `h` when `settled`.
fn calls(settled: bool) -> History {
    let mut index = FakeIndex::new(python(), &CALLS)
        .refer(At("b.py", "f", 2), "a.py:f")
        .outside(At("b.py", "len", 1), "builtins/len().")
        .outside(At("b.py", "len", 2), "builtins/len().")
        .refer(At("c.py", "f", 2), "c.py:f");
    if settled {
        index = index.refer(At("b.py", "f", 3), "a.py:f");
    }
    let mut h = History::new();
    commit(&mut h, &CALLS, index);
    h
}

/// What every answer ends with.
const TAIL: &str = r#"  "not_covered": [
    "names not written (getattr, a value bound to another name by assignment)",
    "calls that reach an override at run time"
  ],
  "notes": []
}
"#;

/// The remainder of nothing.
const NO_REMAINDER: &str = r#"  "remainder": {
    "count": 0,
    "files": 0,
    "by_directory": {},
    "items": []
  },
"#;

/// The remainder of the `f` of `b.py:h`, not settled.
const REMAINDER_OF_H: &str = r#"  "remainder": {
    "count": 1,
    "files": 1,
    "by_directory": {
      ".": 1
    },
    "items": [
      {
        "in": "b.py:h",
        "line": 7,
        "text": "f",
        "why": "unresolved"
      }
    ]
  },
"#;

const NOTHING_ELSE: &str = r#"  "implied": [],
  "within": null,
  "files_not_read": 0,
  "files_not_covered": [],
"#;

#[test]
fn users_complete() {
    let h = calls(true);
    let out = h.run_fake(&["users", "a.py:f", "--json"], 0);
    let expected = format!(
        r#"{{
  "question": "users",
  "target": "a.py:f",
  "at": "{}",
  "answer": [
    "b.py:g",
    "b.py:h"
  ],
  "complete": true,
{NO_REMAINDER}  "elsewhere": {{
    "count": 1,
    "by": {{
      "c.py:f": 1
    }}
  }},
{NOTHING_ELSE}{TAIL}"#,
        head(&h)
    );
    assert_eq!(out.stdout, expected);
    let text = h.run_fake(&["users", "a.py:f"], 0).stdout;
    assert_eq!(
        text,
        "b.py:g\nb.py:h\ncomplete (1 resolved to other definitions of that name)\n"
    );
    // Nothing to list.
    let listed = h.run_fake(&["users", "a.py:f", "--remainder"], 0).stdout;
    assert_eq!(listed, text);
}

#[test]
fn users_with_a_remainder() {
    let h = calls(false);
    let out = h.run_fake(&["users", "a.py:f", "--json"], 0);
    let expected = format!(
        r#"{{
  "question": "users",
  "target": "a.py:f",
  "at": "{}",
  "answer": [
    "b.py:g"
  ],
  "complete": false,
{REMAINDER_OF_H}  "elsewhere": {{
    "count": 1,
    "by": {{
      "c.py:f": 1
    }}
  }},
{NOTHING_ELSE}{TAIL}"#,
        head(&h)
    );
    assert_eq!(out.stdout, expected);
    let status = "1 place not settled (--remainder lists it); 1 resolved to other definitions \
                  of that name\n";
    let text = h.run_fake(&["users", "a.py:f"], 0).stdout;
    assert_eq!(text, format!("b.py:g\n{status}"));
    let listed = h.run_fake(&["users", "a.py:f", "--remainder"], 0).stdout;
    assert_eq!(listed, format!("b.py:g\nb.py:h:7  f  unresolved\n{status}"));
}

/// `x.py` imports `a.py:f` as `g` and calls it; `y.py` imports that `g` from `x.py` and
/// calls it too.
const RE_EXPORTED: [(&str, &str); 3] = [
    ("a.py", "def f():\n    pass\n"),
    ("x.py", "from a import f as g\n\ndef inx():\n    g()\n"),
    ("y.py", "from x import g\n\ndef iny():\n    g()\n"),
];

#[test]
fn users_lists_a_use_under_a_re_exported_alias() {
    // The index gives both `g` to `a.py:f`; the one of `y.py` is turned away.
    let index = FakeIndex::new(python(), &RE_EXPORTED)
        .refer(At("x.py", "g", 2), "a.py:f")
        .refer(At("y.py", "g", 2), "a.py:f");
    let mut h = History::new();
    commit(&mut h, &RE_EXPORTED, index);
    let v = parsed(&h.run_fake(&["users", "a.py:f", "--json"], 0));
    assert_eq!(v["answer"], json!(["x.py:inx"]));
    assert_eq!(v["complete"], json!(false));
    let item = json!({"in": "y.py:iny", "line": 4, "text": "g", "why": "turned away"});
    assert_eq!(v["remainder"]["items"], json!([item]));
    assert_eq!(
        h.run_fake(&["users", "a.py:f", "--remainder"], 0).stdout,
        "x.py:inx\ny.py:iny:4  g  turned away\n1 place not settled (--remainder lists it)\n"
    );
}

#[test]
fn uses_complete() {
    let h = calls(true);
    let out = h.run_fake(&["uses", "b.py:g", "--json"], 0);
    let expected = format!(
        r#"{{
  "question": "uses",
  "target": "b.py:g",
  "at": "{}",
  "answer": [
    "a.py:f"
  ],
  "complete": true,
{NO_REMAINDER}  "elsewhere": {{
    "count": 2,
    "by": {{
      "outside": 2
    }}
  }},
{NOTHING_ELSE}{TAIL}"#,
        head(&h)
    );
    assert_eq!(out.stdout, expected);
    let text = h.run_fake(&["uses", "b.py:g"], 0).stdout;
    assert_eq!(
        text,
        "a.py:f\ncomplete (2 names are locals or outside the repository)\n"
    );
}

#[test]
fn uses_with_a_remainder() {
    let h = calls(false);
    let out = h.run_fake(&["uses", "b.py:h", "--json"], 0);
    let expected = format!(
        r#"{{
  "question": "uses",
  "target": "b.py:h",
  "at": "{}",
  "answer": [],
  "complete": false,
{REMAINDER_OF_H}  "elsewhere": {{
    "count": 0,
    "by": {{}}
  }},
{NOTHING_ELSE}{TAIL}"#,
        head(&h)
    );
    assert_eq!(out.stdout, expected);
    let status = "1 place not settled (--remainder lists it)\n";
    assert_eq!(
        h.run_fake(&["uses", "b.py:h"], 0).stdout,
        format!("-\n{status}")
    );
    assert_eq!(
        h.run_fake(&["uses", "b.py:h", "--remainder"], 0).stdout,
        format!("-\nb.py:h:7  f  unresolved\n{status}")
    );
}

/// The JSON of `reach`, whose answer, remainder and status are these.
fn reach_json(h: &History, target: &str, answer: &str, complete: bool, remainder: &str) -> String {
    format!(
        r#"{{
  "question": "reach",
  "target": "{target}",
  "at": "{}",
  "answer": {answer},
  "complete": {complete},
{remainder}  "elsewhere": {{
    "count": 0,
    "by": {{}}
  }},
{NOTHING_ELSE}{TAIL}"#,
        head(h)
    )
}

#[test]
fn reach_yes() {
    let h = calls(true);
    let out = h.run_fake(&["reach", "b.py:g", "a.py:f", "--json"], 0);
    // `g` itself, then `f`, where the search stops.
    let answer = r#"{
    "answer": "yes",
    "chain": [
      "b.py:g",
      "a.py:f"
    ],
    "reached": 2
  }"#;
    assert_eq!(
        out.stdout,
        reach_json(&h, "b.py:g -> a.py:f", answer, true, NO_REMAINDER)
    );
    assert_eq!(
        h.run_fake(&["reach", "b.py:g", "a.py:f"], 0).stdout,
        "yes\nb.py:g -> a.py:f\ncomplete\n"
    );
}

#[test]
fn reach_no_with_a_remainder() {
    let h = calls(false);
    let out = h.run_fake(&["reach", "b.py:h", "a.py:f", "--json"], 0);
    let answer = r#"{
    "answer": "no",
    "chain": [],
    "reached": 1
  }"#;
    assert_eq!(
        out.stdout,
        reach_json(&h, "b.py:h -> a.py:f", answer, false, REMAINDER_OF_H)
    );
    let status = "1 name not settled on the way, 1 of them might name the target (--remainder lists \
         those)\n";
    assert_eq!(
        h.run_fake(&["reach", "b.py:h", "a.py:f"], 0).stdout,
        format!("no\n{status}")
    );
    assert_eq!(
        h.run_fake(&["reach", "b.py:h", "a.py:f", "--remainder"], 0)
            .stdout,
        format!("no\nb.py:h:7  f  unresolved\n{status}")
    );
    // A "no" with nothing unsettled on the way is complete.
    let out = h.run_fake(&["reach", "a.py:k", "a.py:f"], 0);
    assert_eq!(out.stdout, "no\ncomplete\n");
    // A name on the way that cannot name the target is counted, and none is listed.
    let out = h.run_fake(&["reach", "b.py:h", "a.py:k", "--remainder"], 0);
    assert_eq!(
        out.stdout,
        "no\n1 name not settled on the way, none of them a name of the target\n"
    );
}

/// The note of `uses` of a target that holds other definitions.
const USES_WHOLE: &str = "the target holds other definitions: what they use is listed too, and \
                          nothing inside the target is listed";
/// The note of `reach` when a target holds other definitions.
const REACH_WHOLE: &str = "a target that holds other definitions stands for all of them";

#[test]
fn a_target_stands_for_everything_inside_it() {
    let tree = [
        ("a.py", "from b import g\n\ndef f():\n    g()\n"),
        ("b.py", "def g():\n    pass\n"),
        (
            "m.py",
            "def helper():\n    pass\n\n\
             class C:\n    def run(self):\n        helper()\n        self.other()\n\n    \
             def other(self):\n        pass\n",
        ),
    ];
    let index = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "b", 1), "b.py")
        .refer(At("a.py", "g", 2), "b.py:g")
        .refer(At("m.py", "helper", 2), "m.py:helper")
        .local(At("m.py", "self", 1), 1)
        .local(At("m.py", "self", 2), 1)
        .refer(At("m.py", "other", 1), "m.py:C.other")
        .local(At("m.py", "self", 3), 2);
    let mut h = History::new();
    commit(&mut h, &tree, index);
    for (a, b) in [("a.py", "b.py"), ("a.py", "b.py:g"), ("a.py:f", "b.py")] {
        let v = parsed(&h.run_fake(&["reach", a, b, "--json"], 0));
        assert_eq!(v["answer"]["answer"], json!("yes"), "{a} {b}");
        assert_eq!(v["answer"]["chain"], json!(["a.py:f", "b.py:g"]), "{a} {b}");
        assert_eq!(v["complete"], json!(true));
        assert_eq!(v["notes"], json!([REACH_WHOLE]), "{a} {b}");
    }
    assert_eq!(
        h.run_fake(&["reach", "a.py", "b.py"], 0).stdout,
        "yes\na.py:f -> b.py:g\ncomplete\n"
    );
    // Neither holds another definition: no note.
    let v = parsed(&h.run_fake(&["reach", "a.py:f", "b.py:g", "--json"], 0));
    assert_eq!(v["notes"], json!([]));
    let v = parsed(&h.run_fake(&["uses", "a.py", "--json"], 0));
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["notes"], json!([USES_WHOLE]));
    let v = parsed(&h.run_fake(&["uses", "a.py:f", "--json"], 0));
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["notes"], json!([]));
    // A class: its members' names are read, and no member is listed.
    let v = parsed(&h.run_fake(&["uses", "m.py:C", "--json"], 0));
    assert_eq!(v["answer"], json!(["m.py:helper"]));
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["notes"], json!([USES_WHOLE]));
    let v = parsed(&h.run_fake(&["reach", "m.py:C", "m.py:helper", "--json"], 0));
    assert_eq!(v["answer"]["chain"], json!(["m.py:C.run", "m.py:helper"]));
    assert_eq!(v["notes"], json!([REACH_WHOLE]));
}

#[test]
fn a_file_with_a_syntax_error_is_counted_as_not_read() {
    let tree = [
        ("a.py", "def g():\n    pass\n\ndef h():\n    pass\n"),
        ("p.py", "from a import g\n\ndef f():\n    g()\n\nx = (\n"),
    ];
    let index = FakeIndex::new(python(), &tree)
        .refer(At("p.py", "a", 1), "a.py")
        .refer(At("p.py", "g", 2), "a.py:g");
    let mut h = History::new();
    commit(&mut h, &tree, index);
    let v = parsed(&h.run_fake(&["reach", "p.py:f", "a.py:h", "--json"], 0));
    assert_eq!(v["answer"]["answer"], json!("no"));
    assert_eq!(v["files_not_read"], json!(1));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(
        h.run_fake(&["reach", "p.py:f", "a.py:h"], 0).stdout,
        "no\n1 file not read\n"
    );
    for args in [&["users", "a.py:g"][..], &["uses", "p.py:f"][..]] {
        let v = parsed(&h.run_fake(&[args, &["--json"]].concat(), 0));
        assert_eq!(v["files_not_read"], json!(1), "{args:?}");
        assert_eq!(v["complete"], json!(false), "{args:?}");
    }
    let v = parsed(&h.run_fake(&["users", "a.py:g", "a.py", "--json"], 0));
    assert_eq!(v["files_not_read"], json!(0));
    assert_eq!(v["complete"], json!(true));
}

/// `lib/a.py:f` is written in `app/x.py`, resolved; in `app/sub/y.py` and in
/// `tests/t.py`, not settled.
fn spread() -> History {
    let caller = "from lib.a import f\n\ndef g():\n    return f()\n";
    let files = [
        ("lib/a.py", "def f():\n    pass\n"),
        ("app/x.py", caller),
        ("app/sub/y.py", caller),
        ("tests/t.py", caller),
    ];
    let index = FakeIndex::new(python(), &files).refer(At("app/x.py", "f", 2), "lib/a.py:f");
    let mut h = History::new();
    commit(&mut h, &files, index);
    h
}

#[test]
fn users_with_a_path() {
    let h = spread();
    let whole = parsed(&h.run_fake(&["users", "lib/a.py:f", "--json"], 0));
    assert_eq!(whole["remainder"]["count"], json!(2));
    assert_eq!(whole["within"], Value::Null);
    assert_eq!(whole["notes"], json!([]));

    let v = parsed(&h.run_fake(&["users", "lib/a.py:f", "app", "--json"], 0));
    assert_eq!(v["answer"], json!(["app/x.py:g"]));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(v["remainder"]["count"], json!(1));
    assert_eq!(v["remainder"]["by_directory"], json!({ "app/sub": 1 }));
    assert_eq!(v["remainder"]["items"][0]["in"], json!("app/sub/y.py:g"));
    assert_eq!(v["within"], json!("app"));
    assert_eq!(v["notes"], json!(["only files under app"]));

    let v = parsed(&h.run_fake(&["users", "lib/a.py:f", "app/x.py", "--json"], 0));
    assert_eq!(v["answer"], json!(["app/x.py:g"]));
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["remainder"]["count"], json!(0));
    assert_eq!(v["within"], json!("app/x.py"));
    assert_eq!(v["notes"], json!(["only files under app/x.py"]));
    assert_eq!(
        h.run_fake(&["users", "lib/a.py:f", "app/x.py"], 0).stdout,
        "app/x.py:g\ncomplete\n"
    );

    for args in [
        &["users", "lib/a.py:f", "nowhere"][..],
        &["users", "lib/a.py:f", "nowhere", "--json"][..],
        &["users", "lib/a.py:f", "app/x", "--at", "HEAD^{commit}"][..],
    ] {
        let out = h.run_fake(args, 2);
        assert_eq!(out.stdout, "");
        assert_eq!(
            after_progress(&out),
            format!(
                "leyline: no file read at {} matches {}\n",
                args.get(4).unwrap_or(&"HEAD"),
                args[2]
            )
        );
    }
}

#[test]
fn the_remainder_is_counted_whole_and_listed_by_fifty() {
    let caller = "from a import f\n\ndef g():\n    return f()\n";
    let paths: Vec<String> = (0..60)
        .flat_map(|d| (0..2).map(move |u| format!("d{d:02}/u{u}.py")))
        .collect();
    let mut files: Vec<(&str, &str)> = vec![("a.py", "def f():\n    pass\n")];
    files.extend(paths.iter().map(|p| (p.as_str(), caller)));
    let mut h = History::new();
    commit(&mut h, &files, FakeIndex::new(python(), &files));

    let v = parsed(&h.run_fake(&["users", "a.py:f", "--json"], 0));
    let r = &v["remainder"];
    assert_eq!(r["count"], json!(120));
    assert_eq!(r["files"], json!(120));
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 50);
    assert_eq!(
        items[0],
        json!({ "in": "d00/u0.py:g", "line": 4, "text": "f", "why": "unresolved" })
    );
    assert_eq!(items[49]["in"], json!("d24/u1.py:g"));
    let by_directory: Vec<(String, u64)> = r["by_directory"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(d, n)| (d.clone(), n.as_u64().unwrap()))
        .collect();
    let expected: Vec<(String, u64)> = (0..50).map(|d| (format!("d{d:02}"), 2)).collect();
    assert_eq!(by_directory, expected);
    // In name order in the text as well, not only once parsed.
    let raw = h.run_fake(&["users", "a.py:f", "--json"], 0).stdout;
    let at = |d: &str| raw.find(&format!("\"{d}\": 2")).unwrap();
    assert!(at("d00") < at("d01") && at("d48") < at("d49"));

    let v = parsed(&h.run_fake(&["users", "a.py:f", "--json", "--all"], 0));
    assert_eq!(v["remainder"]["count"], json!(120));
    assert_eq!(v["remainder"]["items"].as_array().unwrap().len(), 120);
    assert_eq!(
        v["remainder"]["by_directory"].as_object().unwrap().len(),
        60
    );

    let status = "120 places not settled (--remainder lists them)\n";
    let text = h.run_fake(&["users", "a.py:f"], 0).stdout;
    assert_eq!(text, format!("-\n{status}"));
    let listed = h.run_fake(&["users", "a.py:f", "--remainder"], 0).stdout;
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(lines.len(), 1 + 50 + 1 + 1, "{listed}");
    assert_eq!(lines[1], "d00/u0.py:g:4  f  unresolved");
    assert_eq!(lines[50], "d24/u1.py:g:4  f  unresolved");
    assert_eq!(lines[51], "… 70 more (--all)");
    assert_eq!(format!("{}\n", lines[52]), status);
    let all = h
        .run_fake(&["users", "a.py:f", "--remainder", "--all"], 0)
        .stdout;
    assert_eq!(all.lines().count(), 1 + 120 + 1, "{all}");
    assert!(!all.contains("more (--all)"));
}

/// `C` has a constructor, which `D.__init__` and `both` write through `super()`; `D`
/// (by its base), `make` and `both` write `C`; `E` has no constructor of its own.
const CLASSES: [(&str, &str); 1] = [(
    "m.py",
    "class C:\n    def __init__(self):\n        pass\n\n\
     class D(C):\n    def __init__(self):\n        super().__init__()\n\n\
     class E:\n    pass\n\n\
     def make():\n    return C()\n\n\
     def both():\n    C()\n    super().__init__()\n\n\
     def make_e():\n    return E()\n",
)];

#[test]
fn implied_in_both_directions() {
    let index = FakeIndex::new(python(), &CLASSES)
        .refer(At("m.py", "C", 2), "m.py:C")
        .refer(At("m.py", "C", 3), "m.py:C")
        .refer(At("m.py", "C", 4), "m.py:C")
        .refer(At("m.py", "__init__", 3), "m.py:C.__init__")
        .refer(At("m.py", "__init__", 4), "m.py:C.__init__")
        .refer(At("m.py", "E", 2), "m.py:E");
    let mut h = History::new();
    commit(&mut h, &CLASSES, index);

    let v = parsed(&h.run_fake(&["users", "m.py:C.__init__", "--json"], 0));
    assert_eq!(v["answer"], json!(["m.py:D.__init__", "m.py:both"]));
    assert_eq!(v["implied"], json!(["m.py:D", "m.py:make"]));
    assert_eq!(
        v["notes"],
        json!([
            "implied lists the definitions that write the name of the target's container; \
             which of them call it is not known"
        ])
    );
    assert_eq!(
        h.run_fake(&["users", "m.py:C.__init__"], 0).stdout,
        "m.py:D.__init__\nm.py:both\nimplied:\n  m.py:D\n  m.py:make\ncomplete\n"
    );

    let v = parsed(&h.run_fake(&["uses", "m.py:make", "--json"], 0));
    assert_eq!(v["answer"], json!(["m.py:C"]));
    assert_eq!(v["implied"], json!(["m.py:C.__init__"]));
    assert_eq!(
        v["notes"],
        json!([
            "implied lists the members a mention of their container implies; whether it is \
             called is not known"
        ])
    );
    assert_eq!(
        h.run_fake(&["uses", "m.py:make"], 0).stdout,
        "m.py:C\nimplied:\n  m.py:C.__init__\ncomplete\n"
    );

    // A class with no constructor of its own implies none, and no note is written.
    let v = parsed(&h.run_fake(&["uses", "m.py:make_e", "--json"], 0));
    assert_eq!(v["answer"], json!(["m.py:E"]));
    assert_eq!(v["implied"], json!([]));
    assert_eq!(v["notes"], json!([]));
}

#[test]
fn a_file_not_covered() {
    let f = "def f():\n    return 1\n";
    let b = "from a import f\nimport bad\n\n\ndef g():\n    return f() + bad.k()\n";
    let bad = "from a import f\n\n\ndef k():\n    return f()\n";
    let covered = [("a.py", f), ("b.py", b)];
    let index = FakeIndex::new(python(), &covered)
        .refer(At("b.py", "f", 2), "a.py:f")
        .module(At("b.py", "bad", 2), "bad");
    let mut h = History::new();
    h.write("bad.py", bad).write(".fake-fails.pyi", "bad.py\n");
    commit(&mut h, &covered, index);
    let picky = h.picky();

    let v = parsed(&h.run_with(&picky, &["users", "a.py:f", "--json"], 0));
    assert_eq!(h.fake_runs(), 2);
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(
        v["remainder"]["items"],
        json!([{ "in": "bad.py:k", "line": 5, "text": "f", "why": "file not covered" }])
    );
    let not_covered = json!([{ "path": "bad.py", "why": sorcerer_leyline_testkit::PICKY_WHY }]);
    assert_eq!(v["files_not_covered"], not_covered);
    assert_eq!(v["notes"], json!([]));

    // A target defined in it: what uses it is had, and the answer is not complete.
    let v = parsed(&h.run_with(&picky, &["users", "bad.py:k", "--json"], 0));
    assert_eq!(h.fake_runs(), 2);
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(v["remainder"]["count"], json!(0));
    assert_eq!(v["files_not_covered"], not_covered);
    let note = "the target's file is not covered by the dependency half";
    assert_eq!(v["notes"], json!([note]));
    assert_eq!(
        h.run_with(&picky, &["users", "bad.py:k"], 0).stdout,
        format!("b.py:g\n{note}\n")
    );
    let v = parsed(&h.run_with(&picky, &["uses", "bad.py:k", "--json"], 0));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(
        v["remainder"]["items"],
        json!([{ "in": "bad.py:k", "line": 5, "text": "f", "why": "file not covered" }])
    );
    assert_eq!(v["notes"], json!([note]));
    assert_eq!(
        h.run_with(&picky, &["uses", "bad.py:k"], 0).stdout,
        format!("-\n1 place not settled (--remainder lists it); {note}\n")
    );
}

#[test]
fn the_second_question_runs_nothing() {
    let h = calls(false);
    let first = h.run_fake(&["users", "a.py:f", "--json"], 0);
    assert_eq!(h.fake_runs(), 1);
    assert!(
        first.stderr.contains("running scip-python on "),
        "{}",
        first.stderr
    );
    let uses = h.run_fake(&["uses", "b.py:h"], 0);
    assert_eq!(h.fake_runs(), 1);
    assert!(!uses.stderr.contains("running"), "{}", uses.stderr);
    let fresh = h.run_fake(&["users", "a.py:f", "--json", "--fresh"], 0);
    assert_eq!(h.fake_runs(), 1);
    assert_eq!(fresh.stdout, first.stdout);
}

#[test]
fn the_half_is_needed() {
    let h = calls(true);
    let failing = h.failing("cannot read the project");
    let cannot = |reason: &str, advice: &str| {
        format!(
            "leyline: the dependency half cannot be had for python at HEAD: {reason}.\n\
             {advice}\n"
        )
    };
    let retry = "Run `leyline index --deps --retry HEAD` to run it again.";
    // The second call is told of the failure the first remembered, without running.
    let reasons = [
        "scip-python failed: cannot read the project",
        "scip-python failed when it last ran on this tree: cannot read the project",
    ];
    for (args, reason) in [&["users", "a.py:f", "--json"][..], &["uses", "b.py:g"][..]]
        .into_iter()
        .zip(reasons)
    {
        let out = h.run_with(&failing, args, 1);
        assert_eq!(out.stdout, "");
        assert_eq!(after_progress(&out), cannot(reason, retry));
    }
    assert_eq!(h.fake_runs(), 1);
    let out = common::run_not_installed(&h.store(), &h.r, &["reach", "b.py:g", "a.py:f"], 1, &[]);
    assert_eq!(out.stdout, "");
    assert_eq!(
        after_progress(&out),
        cannot("scip-python is not installed", "Run `leyline setup`.")
    );
}

#[test]
fn a_target_that_is_not_one() {
    let mut h = calls(true);
    h.write("q.hs", "module Q where\n\nqq :: Int\nqq = 1\n");
    h.commit("haskell");
    let shape = {
        let v = parsed(&h.run_fake(&["show", "b.py:g", "--json"], 0));
        v["shape"].as_str().unwrap()[..8].to_string()
    };
    // `show` finds it by that prefix; a question never does.
    let v = parsed(&h.run_fake(&["show", &shape, "--json"], 0));
    assert_eq!(v["address"], json!("b.py:g"));
    let cases: [(&[&str], String); 6] = [
        (
            &["users", "nothing"],
            "no definition matches nothing\n".to_string(),
        ),
        (
            &["users", "f"],
            "f matches 2 definitions:\n  a.py:f\n  c.py:f\n".to_string(),
        ),
        (
            &["uses", &shape],
            format!("no definition matches {shape}\n"),
        ),
        (
            &["users", "qq"],
            "leyline: q.hs:qq is in a language with no indexer; this question needs the \
             dependency half\n"
                .to_string(),
        ),
        (
            &["reach", "b.py:g", "q.hs:qq"],
            "leyline: q.hs:qq is in a language with no indexer; this question needs the \
             dependency half\n"
                .to_string(),
        ),
        (
            &["users", "a.py", "--json"],
            "leyline: a.py is a module; users answers for a definition, not for a module\n"
                .to_string(),
        ),
    ];
    for (args, expected) in cases {
        let out = h.run_fake(args, 2);
        assert_eq!(out.stdout, "", "{args:?}");
        assert_eq!(after_progress(&out), expected, "{args:?}");
    }
    // `uses` and `reach` take a module.
    let v = parsed(&h.run_fake(&["uses", "b.py", "--json"], 0));
    assert_eq!(v["target"], json!("b.py"));
    let v = parsed(&h.run_fake(&["reach", "b.py", "a.py:f", "--json"], 0));
    assert_eq!(v["target"], json!("b.py -> a.py:f"));
}

/// `C.host` is a property and its setter, two parts of one definition; `use` writes the
/// first and `use2` the second. `D.host` is another definition of that name.
const PARTS: [(&str, &str); 1] = [(
    "m.py",
    "class C:\n    @property\n    def host(self):\n        return 1\n\n    \
     @host.setter\n    def host(self, v):\n        pass\n\n\
     class D:\n    def host(self):\n        return 2\n\n\
     def use(a):\n    return a.host\n\n\
     def use2(b):\n    return b.host\n",
)];

fn parts() -> History {
    let index = FakeIndex::new(python(), &PARTS)
        .refer(At("m.py", "host", 5), "m.py:C.host")
        .refer(At("m.py", "host", 6), "m.py:C.host#2");
    let mut h = History::new();
    commit(&mut h, &PARTS, index);
    h
}

/// The places resolve to `C.host` written twice, and its address is one key without its
/// ordinal. (The fake index gives both parts one symbol, so every place resolves to both;
/// two parts counted apart and added together are checked in `question.rs`.)
#[test]
fn two_parts_are_one_key_of_elsewhere() {
    let h = parts();
    let v = parsed(&h.run_fake(&["users", "m.py:D.host", "--json"], 0));
    assert_eq!(v["answer"], json!([]));
    assert_eq!(
        v["elsewhere"],
        json!({ "count": 2, "by": { "m.py:C.host": 2 } })
    );
    assert_eq!(v["complete"], json!(true));
}

#[test]
fn a_target_with_an_ordinal_is_the_whole_definition() {
    let h = parts();
    let whole = h.run_fake(&["users", "m.py:C.host", "--json"], 0).stdout;
    let second = h.run_fake(&["users", "m.py:C.host#2", "--json"], 0).stdout;
    assert_eq!(second, whole);
    let v: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(v["target"], json!("m.py:C.host"));
    assert_eq!(v["answer"], json!(["m.py:use", "m.py:use2"]));
}

// ---- the history questions: `changed`, `changes`, `origin`, `copies` ----

/// The four notes of `changed`.
const CHANGED_NOTES: [&str; 4] = [
    "added, removed, body_changed and identifiers_changed are changes to the definition's \
     code; references_updated differs only by names renamed between the two revisions; moved \
     changed nothing but its address; reordered has its members in another order",
    "a module is listed when code at its top level, outside every definition, changed",
    "a class or a module that only gained or lost members is not listed: its members are",
    "formatting, comments and docstrings alone are not changes",
];

/// The two notes of `changes`.
const CHANGES_NOTES: [&str; 2] = [
    "created, body_changed and identifiers_changed are changes to the definition's code; \
     references_updated differs only by names renamed in that commit; the other kinds change \
     its address, its members or their order",
    "a commit that only formats, comments or documents is not listed",
];

const SHALLOW_NOTE: &str =
    "the history is shallow: the definition may be older than its first event";

const A_FIRST: &str = "\
LIMIT = 10

setup()


def helper(x):
    y = x + 1
    return y * 2


def main():
    return helper(3)


def user():
    return helper(4)


def gone():
    return 0
";

const A_SECOND: &str = "\
LIMIT = 10

setup(1)


def assist(x):
    y = x + 1
    return y * 2


def main():
    return assist(3)
";

const Z_SECOND: &str = "\
from a import assist


def user():
    return assist(4)
";

const B_FIRST: &str = "\
class Ledger:
    def add(self, x):
        self.items.append(x)
        return len(self.items)


class Pair:
    def first(self):
        return self.a + 1

    def second(self):
        return self.b * 2


class Outer:
    class Inner:
        def ring(self, n):
            return n + 1


def compute(items):
    total = 0
    for item in items:
        total += item.price
    return total


def process(items):
    out = []
    for item in items:
        if not item:
            raise ValueError(item)
        out.append(item.strip())
    total = len(out)
    return out, total
";

const B_SECOND: &str = "\
class Ledger:
    def add(self, x):
        self.items.append(x)
        return len(self.items)

    def total(self):
        return sum(self.items)


class Pair:
    def second(self):
        return self.b * 2

    def first(self):
        return self.a + 1


class Outer:
    class Inner:
        def ring(self, n):
            return n + 2


def compute(items):
    amount = 0
    for item in items:
        amount += item.price
    return amount


def handle(items):
    out = []
    for item in items:
        if not item:
            raise TypeError(item.name)
        out.append(item.strip())
    total = len(out)
    return out, total
";

/// Two commits whose second gives each of the seven changes: top-level code of `a.py`
/// changed, `helper` renamed, `main` updated to the new name, `user` moved to `z.py`
/// with it, `gone` removed; `Ledger` gains `total`, `Pair` swaps its members, the
/// nested `Outer.Inner.ring` is edited, a local of `compute` renamed, and `process`
/// renamed and edited, a guess.
fn seven_changes() -> History {
    let mut h = History::new();
    h.write("a.py", A_FIRST).write("b.py", B_FIRST);
    h.commit("first");
    h.write("a.py", A_SECOND)
        .write("z.py", Z_SECOND)
        .write("b.py", B_SECOND);
    h.commit("second");
    h
}

/// The answer of a history question whose `remainder` is `remainder` (already written),
/// with `files_not_read` and `notes`.
#[allow(clippy::too_many_arguments)]
fn history_json(
    question: &str,
    target: &str,
    at: &str,
    answer: &str,
    complete: bool,
    remainder: &str,
    within: &str,
    files_not_read: u32,
    notes: &[&str],
) -> String {
    let notes = serde_json::to_string_pretty(&json!({ "notes": notes })).unwrap();
    let notes = notes
        .strip_prefix("{\n")
        .and_then(|n| n.strip_suffix("\n}"))
        .unwrap();
    format!(
        r#"{{
  "question": "{question}",
  "target": "{target}",
  "at": "{at}",
  "answer": {answer},
  "complete": {complete},
{remainder}  "elsewhere": {{
    "count": 0,
    "by": {{}}
  }},
  "implied": [],
  "within": {within},
  "files_not_read": {files_not_read},
  "files_not_covered": [],
  "not_covered": [
    "names not written (getattr, a value bound to another name by assignment)",
    "calls that reach an override at run time"
  ],
{notes}
}}
"#
    )
}

#[test]
fn changed_names_what_each_item_is_and_how_it_changed() {
    let h = seven_changes();
    let (a, b) = (h.c[0].as_str(), h.c[1].as_str());
    // The guess, as `diff` gives it.
    let diff: Value =
        serde_json::from_str(&h.run(&["diff", a, b, "--json", "--no-deps"]).stdout).unwrap();
    let guess = diff["changed"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["address"] == "b.py:handle")
        .unwrap()["guess"]
        .clone();
    // An item, its keys in their order.
    let item = |address: &str, from: Option<&str>, kind: &str, change: &str, guess: &Value| {
        let from = from.map_or("null".to_string(), |f| format!("\"{f}\""));
        format!(
            "    {{\n      \"address\": \"{address}\",\n      \"from\": {from},\n      \
             \"kind\": \"{kind}\",\n      \"change\": \"{change}\",\n      \
             \"guess\": {guess}\n    }}"
        )
    };
    let none = Value::Null;
    let items = [
        item("a.py", None, "module", "body_changed", &none),
        item(
            "a.py:assist",
            Some("a.py:helper"),
            "function",
            "moved",
            &none,
        ),
        item("a.py:gone", None, "function", "removed", &none),
        item("a.py:main", None, "function", "references_updated", &none),
        item("b.py:Ledger.total", None, "function", "added", &none),
        item(
            "b.py:Outer.Inner.ring",
            None,
            "function",
            "body_changed",
            &none,
        ),
        item("b.py:Pair", None, "class", "reordered", &none),
        item(
            "b.py:compute",
            None,
            "function",
            "identifiers_changed",
            &none,
        ),
        item(
            "b.py:handle",
            Some("b.py:process"),
            "function",
            "body_changed",
            &guess,
        ),
        item("z.py", None, "module", "added", &none),
        item(
            "z.py:user",
            Some("a.py:user"),
            "function",
            "references_updated",
            &none,
        ),
    ];
    let answer = format!("[\n{}\n  ]", items.join(",\n"));
    let out = h.run(&["changed", a, b, "--json"]);
    assert_eq!(
        out.stdout,
        history_json(
            "changed",
            &format!("{a}..{b}"),
            b,
            &answer,
            true,
            NO_REMAINDER,
            "null",
            0,
            &CHANGED_NOTES,
        )
    );
    let score = format!("{:.2}", guess.as_f64().unwrap());
    assert_eq!(
        h.run(&["changed", "HEAD~1", "HEAD"]).stdout,
        format!(
            "body_changed  a.py (module)\n\
             moved  a.py:assist (was a.py:helper)\n\
             removed  a.py:gone\n\
             references_updated  a.py:main\n\
             added  b.py:Ledger.total\n\
             body_changed  b.py:Outer.Inner.ring\n\
             reordered  b.py:Pair\n\
             identifiers_changed  b.py:compute\n\
             body_changed  b.py:handle (was b.py:process)  (guess {score})\n\
             added  z.py (module)\n\
             references_updated  z.py:user (was a.py:user)\n\
             complete\n"
        )
    );
    // The target is the revisions as written.
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "--json"]));
    assert_eq!(v["target"], json!("HEAD~1..HEAD"));
    assert_eq!(v["at"], json!(b));
}

#[test]
fn changed_under_a_path_takes_either_address() {
    let h = seven_changes();
    // `z.py:user` was `a.py:user`: it is under `a.py` by its first address.
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "a.py", "--json"]));
    let addresses: Vec<&str> = v["answer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["address"].as_str().unwrap())
        .collect();
    assert_eq!(
        addresses,
        ["a.py", "a.py:assist", "a.py:gone", "a.py:main", "z.py:user"]
    );
    assert_eq!(v["target"], json!("a.py HEAD~1..HEAD"));
    assert_eq!(v["within"], json!("a.py"));
    assert_eq!(v["complete"], json!(true));
    // Under `z.py`, by its second.
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "z.py", "--json"]));
    let addresses: Vec<&str> = v["answer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["address"].as_str().unwrap())
        .collect();
    assert_eq!(addresses, ["z.py", "z.py:user"]);

    for args in [
        &["changed", "HEAD~1", "HEAD", "nowhere"][..],
        &["changed", "HEAD~1", "HEAD", "nowhere", "--json"][..],
    ] {
        let out = common::run_in(&h.store(), &h.r, args, 2);
        assert_eq!(out.stdout, "");
        assert_eq!(
            after_progress(&out),
            "leyline: no file read at HEAD~1 or HEAD matches nowhere\n"
        );
    }
}

#[test]
fn a_path_is_written_from_the_root_and_the_root_is_no_path() {
    let mut h = History::new();
    h.write("lib/a.py", "def f():\n    return 1\n")
        .write("b.py", "def g():\n    return 1\n");
    h.commit("first");
    h.write("lib/a.py", "def f():\n    return 2\n");
    h.commit("second");
    // An absolute path typed reaches no output.
    let dir = h.r.path().join("lib");
    let out = h.run(&["changed", "HEAD~1", "HEAD", dir.to_str().unwrap(), "--json"]);
    let root = h.r.path().to_str().unwrap().to_string();
    let canonical = sorcerer_leyline_platform::paths::canonical(h.r.path()).unwrap();
    for absolute in [root.as_str(), canonical.to_str().unwrap()] {
        assert!(!out.stdout.contains(absolute), "{}", out.stdout);
    }
    let v = parsed(&out);
    assert_eq!(v["target"], json!("lib HEAD~1..HEAD"));
    assert_eq!(v["within"], json!("lib"));
    assert_eq!(v["notes"].as_array().unwrap().len(), CHANGED_NOTES.len());
    // The root is as no path.
    for args in [&["--json"][..], &[][..]] {
        let with = |path: &[&str]| {
            let mut all = vec!["changed", "HEAD~1", "HEAD"];
            all.extend(path);
            all.extend(args);
            h.run(&all).stdout
        };
        assert_eq!(with(&["."]), with(&[]));
    }
}

#[test]
fn users_under_the_root_is_users_without_a_path() {
    let h = spread();
    for args in [&["--json"][..], &[][..]] {
        let with = |path: &[&str]| {
            let mut all = vec!["users", "lib/a.py:f"];
            all.extend(path);
            all.extend(args);
            h.run_fake(&all, 0).stdout
        };
        assert_eq!(with(&["."]), with(&[]));
    }
}

#[test]
fn changed_with_an_unread_file_is_not_complete() {
    let mut h = History::new();
    h.write("a.py", "def f():\n    return 1\n")
        .write("skip/x.py", "def g():\n    return 1\n");
    h.commit("first");
    h.write("a.py", "def f():\n    return 2\n");
    h.commit("second");
    h.write(".leyline/ignore", "skip/\n");
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "--json"]));
    assert_eq!(
        v["answer"],
        json!([{ "address": "a.py:f", "from": null, "kind": "function",
                 "change": "body_changed", "guess": null }])
    );
    // Unread at both revisions, counted once.
    assert_eq!(v["files_not_read"], json!(1));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(
        h.run(&["changed", "HEAD~1", "HEAD"]).stdout,
        "body_changed  a.py:f\n1 file not read\n"
    );
    // Only those under the path count.
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "a.py", "--json"]));
    assert_eq!(v["files_not_read"], json!(0));
    assert_eq!(v["complete"], json!(true));
}

const PROCESS: &str = "\
def process(items):
    out = []
    for item in items:
        if not item:
            raise ValueError(item)
        out.append(item.strip())
    total = len(out)
    return out, total
";

const KEEP: &str = "def keep(a, b):\n    return a - b\n";

/// `process` is created in `lib/a.py`, edited, renamed to `handle` and edited (a guess),
/// and moved with its file to `src/a.py`. Returns the history.
fn changes_history() -> History {
    let mut h = History::new();
    h.write("lib/a.py", format!("{KEEP}\n\n{PROCESS}"));
    h.commit("create");
    let edited = PROCESS.replace("return out, total", "return out, total, 0");
    h.write("lib/a.py", format!("{KEEP}\n\n{edited}"));
    h.commit("edit");
    let renamed = edited
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    h.write("lib/a.py", format!("{KEEP}\n\n{renamed}"));
    h.commit("rename and edit");
    h.r.mv("lib/a.py", "src/a.py");
    h.commit("move the file");
    h
}

#[test]
fn changes_is_by_commit_with_its_kinds() {
    let h = changes_history();
    let guess = assert_changes_json_by_commit(&h);
    assert_changes_text_with_the_guess(&h, &guess);
    assert_changes_since_leaves_out_earlier_commits(&h);
    assert_changes_item_keys_in_order(&h);
    // At an older revision.
    let v = parsed(&h.run(&["changes", "process", "--at", &h.c[1], "--json"]));
    assert_eq!(v["answer"].as_array().unwrap().len(), 2);
    assert_eq!(v["complete"], json!(true));
}

// One line of the text answer of `changes`: the date, the commit `n`, its kinds.
fn changes_line(c: &[String], n: usize, kinds: &str) -> String {
    format!("2026-01-01  {}  {kinds}\n", &c[n][..12])
}

// The JSON answer of `changes` on the handler: its steps, the guessed step as the remainder,
// the answer not complete. Returns the guess of the renamed step.
fn assert_changes_json_by_commit(h: &History) -> Value {
    let c = &h.c;
    let v = parsed(&h.run(&["changes", "src/a.py:handle", "--json"]));
    assert_eq!(v["question"], json!("changes"));
    assert_eq!(v["target"], json!("src/a.py:handle"));
    assert_eq!(v["at"], json!(c[3]));
    let guess = v["answer"][2]["guess"].clone();
    assert!(guess.as_f64().is_some_and(|g| g > 0.0 && g <= 1.0), "{v}");
    let item = |n: usize, kinds: &[&str], address: &str, from: Option<&str>, guess: &Value| {
        json!({
            "commit": c[n],
            "time": format!("2026-01-01T{n:02}:00:00Z"),
            "kinds": kinds,
            "address": address,
            "from": from,
            "guess": guess,
        })
    };
    let none = Value::Null;
    let renamed = item(
        2,
        &["renamed", "body_changed"],
        "lib/a.py:handle",
        Some("lib/a.py:process"),
        &guess,
    );
    assert_eq!(
        v["answer"],
        json!([
            item(0, &["created"], "lib/a.py:process", None, &none),
            item(1, &["body_changed"], "lib/a.py:process", None, &none),
            renamed,
            item(
                3,
                &["moved_with_parent"],
                "src/a.py:handle",
                Some("lib/a.py:handle"),
                &none
            ),
        ])
    );
    // The guessed step is the remainder, and the answer is not complete.
    assert_eq!(v["complete"], json!(false));
    assert_eq!(
        v["remainder"],
        json!({ "count": 1, "files": 0, "by_directory": {}, "items": [renamed] })
    );
    assert_eq!(v["within"], Value::Null);
    assert_eq!(v["files_not_read"], json!(0));
    assert_eq!(v["notes"], json!(CHANGES_NOTES));
    guess
}

// The text answer of `changes`: a line per step, the guess scored, and the count of guesses.
fn assert_changes_text_with_the_guess(h: &History, guess: &Value) {
    let c = &h.c;
    let score = format!("{:.2}", guess.as_f64().unwrap());
    let line = |n: usize, kinds: &str| changes_line(c, n, kinds);
    assert_eq!(
        h.run(&["changes", "handle"]).stdout,
        format!(
            "{}{}{}{}1 step is a guess\n",
            line(0, "created"),
            line(1, "body_changed"),
            line(2, &format!("renamed, body_changed  (guess {score})")),
            line(3, "moved_with_parent"),
        )
    );
}

// `--since` leaves out the commits of the lineage at that revision.
fn assert_changes_since_leaves_out_earlier_commits(h: &History) {
    let c = &h.c;
    let v = parsed(&h.run(&["changes", "handle", "--since", &c[1], "--json"]));
    let commits: Vec<&str> = v["answer"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["commit"].as_str().unwrap())
        .collect();
    assert_eq!(commits, [c[2].as_str(), c[3].as_str()]);
    assert_eq!(v["complete"], json!(false));
    let v = parsed(&h.run(&["changes", "handle", "--since", &c[2], "--json"]));
    assert_eq!(v["answer"].as_array().unwrap().len(), 1);
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["remainder"]["count"], json!(0));
    assert_eq!(
        h.run(&["changes", "handle", "--since", &c[2]]).stdout,
        format!("{}complete\n", changes_line(c, 3, "moved_with_parent"))
    );
}

// The keys of an item, in their order.
fn assert_changes_item_keys_in_order(h: &History) {
    let c = &h.c;
    let answer = format!(
        r#"[
    {{
      "commit": "{}",
      "time": "2026-01-01T03:00:00Z",
      "kinds": [
        "moved_with_parent"
      ],
      "address": "src/a.py:handle",
      "from": "lib/a.py:handle",
      "guess": null
    }}
  ]"#,
        c[3]
    );
    assert_eq!(
        h.run(&["changes", "handle", "--since", &c[2], "--json"])
            .stdout,
        history_json(
            "changes",
            "src/a.py:handle",
            &c[3],
            &answer,
            true,
            NO_REMAINDER,
            "null",
            0,
            &CHANGES_NOTES,
        )
    );
}

const V1: &str =
    "def void_invoice(inv):\n    total = inv.amount\n    inv.status = \"void\"\n    return total\n";
const V2: &str = "def void_invoice(inv):\n    total = inv.amount\n    inv.status = \"void\"\n    log(inv)\n    return total\n";
const V3: &str = "def cancel_invoice(inv):\n    total = inv.amount\n    inv.status = \"void\"\n    log(inv)\n    return total\n";
const V4: &str = "def cancel_invoice(inv):\n    amount = inv.amount\n    inv.status = \"void\"\n    log(inv)\n    return amount\n";
const OTHER: &str = "def other():\n    return 1\n";
const OTHER2: &str = "def charge(card, cents):\n    return card.send(cents * 100)\n";

#[test]
fn origin_gives_the_first_event_and_each_move() {
    assert_origin_of_a_moved_and_renamed_function();
    assert_origin_of_a_copy();
    assert_origin_of_a_rename_then_a_move();
    assert_origin_guessed_step_is_the_remainder();
}

// The history of `void_invoice`: created, logged, then moved and renamed in one commit,
// then its identifiers changed.
fn assert_origin_of_a_moved_and_renamed_function() {
    let mut h = History::new();
    h.write("src/invoices/service.py", format!("{OTHER}\n{V1}"))
        .write("src/billing/commands.py", OTHER2);
    h.commit("create");
    h.write("src/invoices/service.py", format!("{OTHER}\n{V2}"));
    h.commit("log it");
    h.write("src/invoices/service.py", OTHER)
        .write("src/billing/commands.py", format!("{OTHER2}\n{V3}"));
    h.commit("move and rename");
    h.write("src/billing/commands.py", format!("{OTHER2}\n{V4}"));
    h.commit("identifiers");
    let c = &h.c;

    // The commit that moved and renamed it records both, each from where it was before
    // the commit to where it is after.
    let step = |kind: &str| {
        format!(
            r#"      {{
        "commit": "{}",
        "time": "2026-01-01T02:00:00Z",
        "kind": "{kind}",
        "address": "src/billing/commands.py:cancel_invoice",
        "from": "src/invoices/service.py:void_invoice",
        "guess": null
      }}"#,
            c[2]
        )
    };
    let answer = format!(
        r#"{{
    "address": "src/invoices/service.py:void_invoice",
    "commit": "{}",
    "time": "2026-01-01T00:00:00Z",
    "kind": "created",
    "copied_from": null,
    "moves": [
{},
{}
    ]
  }}"#,
        c[0],
        step("moved"),
        step("renamed")
    );
    let answer = answer.as_str();
    let out = h.run(&["origin", "cancel_invoice", "--json"]);
    assert_eq!(
        out.stdout,
        history_json(
            "origin",
            "src/billing/commands.py:cancel_invoice",
            &c[3],
            answer,
            true,
            NO_REMAINDER,
            "null",
            0,
            &[],
        )
    );
    let s = |n: usize| &c[n][..12];
    assert_eq!(
        h.run(&["origin", "cancel_invoice"]).stdout,
        format!(
            "2026-01-01  {}  created at src/invoices/service.py:void_invoice\n\
             2026-01-01  {}  moved to src/billing/commands.py:cancel_invoice \
             (was src/invoices/service.py:void_invoice)\n\
             2026-01-01  {}  renamed to src/billing/commands.py:cancel_invoice \
             (was src/invoices/service.py:void_invoice)\n\
             complete\n",
            s(0),
            s(2),
            s(2)
        )
    );
}

// A copy says what it was copied from, where that was then.
fn assert_origin_of_a_copy() {
    let mut h = History::new();
    let body = "(x):\n    y = x + 1\n    for i in range(y):\n        y += i\n    return y * 2\n";
    h.write("a.py", format!("def f{body}"));
    h.commit("create f");
    h.write("b.py", format!("def f{body}"));
    h.commit("copy f to b.py");
    let v = parsed(&h.run(&["origin", "b.py:f", "--json"]));
    assert_eq!(v["answer"]["copied_from"], json!("a.py:f"));
    assert_eq!(v["answer"]["moves"], json!([]));
    assert_eq!(
        h.run(&["origin", "b.py:f"]).stdout,
        format!(
            "2026-01-01  {}  created at b.py:f, copied from a.py:f\ncomplete\n",
            &h.c[1][..12]
        )
    );
}

// A rename and a move in two commits are two lines of `moves`.
fn assert_origin_of_a_rename_then_a_move() {
    let body = "(x):\n    y = x + 1\n    for i in range(y):\n        y += i\n    return y * 2\n";
    let mut h = History::new();
    h.write("a.py", format!("{OTHER}\n\ndef f{body}"));
    h.commit("create f");
    h.write("a.py", format!("{OTHER}\n\ndef g{body}"));
    h.commit("rename f to g");
    h.write("a.py", OTHER).write("b.py", format!("def g{body}"));
    h.commit("move g to b.py");
    let v = parsed(&h.run(&["origin", "b.py:g", "--json"]));
    assert_eq!(v["answer"]["address"], json!("a.py:f"));
    let moves: Vec<(&str, &str, &str, &str)> = v["answer"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let field = |k: &str| m[k].as_str().unwrap();
            (
                field("commit"),
                field("kind"),
                field("address"),
                field("from"),
            )
        })
        .collect();
    assert_eq!(
        moves,
        [
            (h.c[1].as_str(), "renamed", "a.py:g", "a.py:f"),
            (h.c[2].as_str(), "moved", "b.py:g", "a.py:g"),
        ]
    );
    assert_eq!(v["complete"], json!(true));
    assert_eq!(
        h.run(&["origin", "b.py:g"]).stdout,
        format!(
            "2026-01-01  {}  created at a.py:f\n\
             2026-01-01  {}  renamed to a.py:g (was a.py:f)\n\
             2026-01-01  {}  moved to b.py:g (was a.py:g)\n\
             complete\n",
            &h.c[0][..12],
            &h.c[1][..12],
            &h.c[2][..12]
        )
    );
}

// A guessed step anywhere in the list is the remainder, in the shape of a move.
fn assert_origin_guessed_step_is_the_remainder() {
    let h = changes_history();
    let v = parsed(&h.run(&["origin", "handle", "--json"]));
    let renamed = &v["answer"]["moves"][0];
    assert_eq!(renamed["kind"], json!("renamed"));
    assert!(renamed["guess"].is_number(), "{v}");
    assert_eq!(v["answer"]["moves"][1]["kind"], json!("moved_with_parent"));
    let body_changed = json!({
        "commit": h.c[2],
        "time": "2026-01-01T02:00:00Z",
        "kind": "body_changed",
        "address": "lib/a.py:handle",
        "from": null,
        "guess": renamed["guess"],
    });
    assert_eq!(
        v["remainder"],
        json!({ "count": 2, "files": 0, "by_directory": {},
                "items": [renamed, body_changed] })
    );
    assert_eq!(v["complete"], json!(false));
    let text = h.run(&["origin", "handle"]).stdout;
    assert!(text.ends_with("\n2 steps are guesses\n"), "{text}");
}

/// Runs the binary in `dir` with the store `store`, expecting success.
fn run_at(dir: &std::path::Path, store: &std::path::Path, args: &[&str]) -> String {
    let home = common::empty_home();
    let out = assert_cmd::Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .env("LEYLINE_SCIP_PYTHON", common::NO_INDEXER)
        .arg("-C")
        .arg(dir)
        .arg("--store")
        .arg(store)
        .args(args)
        .assert()
        .success()
        .get_output()
        .clone();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_shallow_history_is_not_complete() {
    let mut h = History::new();
    for n in 0..4 {
        h.write("a.py", format!("def f():\n    return {n}\n"));
        h.commit(&format!("c{n}"));
    }
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    h.r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", h.r.path().display()),
        clone.to_str().unwrap(),
    ]);
    let store = dest.path().join("s.db");
    let json_of =
        |args: &[&str]| -> Value { serde_json::from_str(&run_at(&clone, &store, args)).unwrap() };

    let v = json_of(&["origin", "f", "--json"]);
    assert_eq!(v["answer"]["commit"], json!(h.c[2]));
    assert_eq!(v["complete"], json!(false));
    assert_eq!(v["remainder"]["count"], json!(0));
    assert_eq!(v["notes"], json!([SHALLOW_NOTE]));
    assert_eq!(
        run_at(&clone, &store, &["origin", "f"]),
        format!(
            "2026-01-01  {}  created at a.py:f\nthe history is shallow\n",
            &h.c[2][..12]
        )
    );

    let v = json_of(&["changes", "f", "--json"]);
    assert_eq!(v["answer"].as_array().unwrap().len(), 2);
    assert_eq!(v["complete"], json!(false));
    let mut notes = CHANGES_NOTES.to_vec();
    notes.push(SHALLOW_NOTE);
    assert_eq!(v["notes"], json!(notes));
    let text = run_at(&clone, &store, &["changes", "f"]);
    assert!(text.ends_with("\nthe history is shallow\n"), "{text}");

    // With `--since`, how far back the history goes does not matter.
    let v = json_of(&["changes", "f", "--since", &h.c[2], "--json"]);
    assert_eq!(v["answer"].as_array().unwrap().len(), 1);
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["notes"], json!(CHANGES_NOTES));
}

#[test]
fn changes_since_on_a_shallow_history_with_a_creation_is_not_complete() {
    let mut h = History::new();
    for n in 0..3 {
        h.write("a.py", format!("def f():\n    return {n}\n"));
        h.commit(&format!("c{n}"));
    }
    h.write("a.py", "def f():\n    return 3\n")
        .write("b.py", "def g():\n    return 1\n");
    h.commit("c3");
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    h.r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", h.r.path().display()),
        clone.to_str().unwrap(),
    ]);
    let store = dest.path().join("s.db");
    let json_of =
        |args: &[&str]| -> Value { serde_json::from_str(&run_at(&clone, &store, args)).unwrap() };
    // A listed commit creates the definition: it may be older than the history goes.
    let v = json_of(&["changes", "g", "--since", &h.c[2], "--json"]);
    assert_eq!(v["answer"][0]["kinds"], json!(["created"]));
    assert_eq!(v["complete"], json!(false));
    let mut notes = CHANGES_NOTES.to_vec();
    notes.push(SHALLOW_NOTE);
    assert_eq!(v["notes"], json!(notes));
    let text = run_at(&clone, &store, &["changes", "g", "--since", &h.c[2]]);
    assert!(text.ends_with("\nthe history is shallow\n"), "{text}");
    // None does: complete.
    let v = json_of(&["changes", "f", "--since", &h.c[2], "--json"]);
    assert_eq!(v["answer"].as_array().unwrap().len(), 1);
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["notes"], json!(CHANGES_NOTES));
}

#[test]
fn copies_are_by_shape_with_no_floor() {
    let mut h = History::new();
    h.write(
        "a.py",
        "def add_tax(price):\n    rate = price * 2\n    return rate + 1\n\n\n\
         def other(price):\n    rate = price * 3\n    return rate + 1\n",
    )
    .write(
        "b.py",
        "def with_tax(price):  # the same\n    rate = price*2\n\n    return rate + 1\n",
    );
    h.commit("three small functions");
    let out = h.run(&["copies", "a.py:add_tax", "--json"]);
    assert_eq!(
        out.stdout,
        history_json(
            "copies",
            "a.py:add_tax",
            &h.c[0],
            "[\n    \"b.py:with_tax\"\n  ]",
            true,
            NO_REMAINDER,
            "null",
            0,
            &["the same apart from formatting, comments, docstrings and the definition's own name"],
        )
    );
    assert_eq!(
        h.run(&["copies", "with_tax"]).stdout,
        "a.py:add_tax\ncomplete\n"
    );
    // One that differs by a value is no copy.
    assert_eq!(h.run(&["copies", "other"]).stdout, "-\ncomplete\n");

    // A file left unread makes the answer incomplete.
    h.write("skip/x.py", "def g():\n    return 1\n");
    h.commit("one more");
    h.write(".leyline/ignore", "skip/\n");
    let v = parsed(&h.run(&["copies", "add_tax", "--json"]));
    assert_eq!(v["answer"], json!(["b.py:with_tax"]));
    assert_eq!(v["files_not_read"], json!(1));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn copies_counts_the_unread_files_of_its_own_language() {
    let mut h = History::new();
    h.write("a.py", "def f(x):\n    return x + 1\n")
        .write("skip/m.hs", "module M where\n\ng x = x\n");
    h.commit("one of each");
    h.write(".leyline/ignore", "skip/\n");
    // A copy is in the language of the target: an unread file of another does not count.
    let v = parsed(&h.run(&["copies", "a.py:f", "--json"]));
    assert_eq!(v["files_not_read"], json!(0));
    assert_eq!(v["complete"], json!(true));
    h.write("skip/n.py", "def g():\n    return 1\n");
    h.commit("one more");
    let v = parsed(&h.run(&["copies", "a.py:f", "--json"]));
    assert_eq!(v["files_not_read"], json!(1));
    assert_eq!(v["complete"], json!(false));
}

// ---------------------------------------------------------------------------------------
// Rust: the history questions on a small Rust repository

/// The method of `impl fmt::Display for Foo`: an address with a path in the trait and
/// spaces, taken whole by `changes` and `origin`.
const RUST_FMT: &str = "src/shapes.rs:impl fmt::Display for Foo.fmt";

#[test]
fn rust_changes_and_origin_take_an_address_with_a_trait_path_and_spaces() {
    let h = common::rust_history();
    let s = |i: usize| &h.c[i][..12];
    assert_eq!(
        h.run(&["changes", RUST_FMT]).stdout,
        format!(
            "2026-01-01  {}  created\n2026-01-01  {}  body_changed\ncomplete\n",
            s(0),
            s(1)
        )
    );
    assert_eq!(
        h.run(&["origin", RUST_FMT]).stdout,
        format!("2026-01-01  {}  created at {RUST_FMT}\ncomplete\n", s(0))
    );
    for question in ["changes", "origin"] {
        let v = parsed(&h.run(&[question, RUST_FMT, "--json"]));
        assert_eq!(v["target"], json!(RUST_FMT), "{question}");
        assert_eq!(v["complete"], json!(true), "{question}");
    }
    // A method moved between two `impl` blocks of one file, and a function moved
    // between files.
    assert_eq!(
        h.run(&["origin", "src/shapes.rs:impl Bar.area"]).stdout,
        format!(
            "2026-01-01  {}  created at src/shapes.rs:impl Foo.area\n\
             2026-01-01  {}  moved to src/shapes.rs:impl Bar.area (was \
             src/shapes.rs:impl Foo.area)\ncomplete\n",
            s(0),
            s(3)
        )
    );
    assert_eq!(
        h.run(&["origin", "clamp_value"]).stdout,
        format!(
            "2026-01-01  {}  created at src/util.rs:clamp_value\n\
             2026-01-01  {}  moved to src/shapes.rs:clamp_value (was \
             src/util.rs:clamp_value)\ncomplete\n",
            s(0),
            s(2)
        )
    );
}

#[test]
fn rust_a_bare_name_lists_its_candidates() {
    let h = common::rust_history();
    let expected = format!(
        "fmt matches 2 definitions:\n  {RUST_FMT}\n  \
         src/shapes.rs:impl fmt::Display for Bar.fmt\n"
    );
    for question in ["changes", "origin", "copies"] {
        let out = common::run_in(&h.store(), &h.r, &[question, "fmt"], 2);
        assert_eq!(out.stdout, "", "{question}");
        assert_eq!(after_progress(&out), expected, "{question}");
    }
    // A bare name that matches one definition is that definition.
    assert_eq!(
        h.run(&["origin", "new"]).stdout,
        format!(
            "2026-01-01  {}  created at src/shapes.rs:impl Foo.new\ncomplete\n",
            &h.c[0][..12]
        )
    );
}

#[test]
fn rust_changed_names_each_item_and_how_it_changed() {
    let h = common::rust_history();
    assert_eq!(
        h.run(&["changed", "HEAD~3", "HEAD"]).stdout,
        "moved  src/shapes.rs:clamp_value (was src/util.rs:clamp_value)\n\
         moved  src/shapes.rs:impl Bar.area (was src/shapes.rs:impl Foo.area)\n\
         body_changed  src/shapes.rs:impl fmt::Display for Foo.fmt\n\
         moved  src/shapes.rs:resize (was src/shapes.rs:scale)\n\
         complete\n"
    );
}

/// Known behaviour, kept: an inline `mod` is a module, and `changed` marks it so, as
/// it marks a file.
#[test]
fn rust_changed_marks_an_inline_module_as_a_module() {
    let module = "mod helpers {\n    pub fn one() -> u32 {\n        1\n    }\n}\n";
    let mut h = History::new();
    h.write("src/a.rs", module);
    h.commit("an inline module");
    h.write(
        "src/a.rs",
        module.replace("mod helpers {\n", "mod helpers {\n    use std::fmt;\n\n"),
    );
    h.commit("a use inside it");
    assert_eq!(
        h.run(&["changed", "HEAD~1", "HEAD"]).stdout,
        "body_changed  src/a.rs:helpers (module)\ncomplete\n"
    );
    let v = parsed(&h.run(&["changed", "HEAD~1", "HEAD", "--json"]));
    assert_eq!(v["answer"][0]["kind"], json!("module"));
}

#[test]
fn rust_copies_are_by_shape() {
    let mut h = History::new();
    h.write(
        "src/a.rs",
        "pub fn add_tax(price: u32) -> u32 {\n    let rate = price * 2;\n    rate + 1\n}\n\n\
         pub fn other(price: u32) -> u32 {\n    let rate = price * 3;\n    rate + 1\n}\n",
    )
    .write(
        "src/b.rs",
        "// the same\npub fn with_tax(price: u32) -> u32 {\n    let rate = price*2;\n\n    \
         rate + 1 // plus one\n}\n",
    );
    h.commit("three small functions");
    assert_eq!(
        h.run(&["copies", "src/a.rs:add_tax"]).stdout,
        "src/b.rs:with_tax\ncomplete\n"
    );
    assert_eq!(
        h.run(&["copies", "with_tax"]).stdout,
        "src/a.rs:add_tax\ncomplete\n"
    );
    assert_eq!(h.run(&["copies", "other"]).stdout, "-\ncomplete\n");
}

/// `users`, `uses` and `reach` on a Rust definition answer as on a Haskell one: the
/// language has no indexer, exit 2.
#[test]
fn rust_users_uses_and_reach_say_the_language_has_no_indexer() {
    let mut h = common::rust_history();
    h.write("q.hs", "module Q where\n\nqq :: Int\nqq = 1\n");
    h.commit("haskell");
    let refusal = |address: &str| {
        format!(
            "leyline: {address} is in a language with no indexer; this question needs the \
             dependency half\n"
        )
    };
    for (target, address) in [
        ("q.hs:qq", "q.hs:qq"),
        (RUST_FMT, RUST_FMT),
        ("new", "src/shapes.rs:impl Foo.new"),
    ] {
        for args in [
            vec!["users", target],
            vec!["uses", target],
            vec!["reach", target, "src/util.rs:twice"],
        ] {
            let out = h.run_fake(&args, 2);
            assert_eq!(out.stdout, "", "{args:?}");
            assert_eq!(after_progress(&out), refusal(address), "{args:?}");
        }
    }
}
