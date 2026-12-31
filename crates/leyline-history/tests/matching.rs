//! Matching one commit's definitions: each test states its sources inline and asserts
//! what became of the named definitions.

use std::collections::BTreeMap;
use std::time::Instant;

use sorcerer_leyline_history::{
    GivenPair, MatchError, MatchWork, Matching, Origin, Side, SideFile, match_commit, match_with,
    match_work_on_this_thread,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::{Budget, Grammars, Renames, for_path, parse_file};
use sorcerer_leyline_store::{EventKind, LineageId};

use EventKind::*;

/// The files of one side, owned, so that a [`Side`] can borrow them.
struct Files(Vec<(String, Vec<u8>)>);

impl Files {
    fn of(files: &[(&str, &str)]) -> Files {
        Files(
            files
                .iter()
                .map(|&(p, s)| (p.to_string(), s.as_bytes().to_vec()))
                .collect(),
        )
    }

    /// The side these files make; old definitions get made-up lineage ids.
    fn side(&self, old: bool) -> Side<'_> {
        Side {
            files: self
                .0
                .iter()
                .enumerate()
                .map(|(f, (path, source))| {
                    let lang = for_path(path).unwrap_or_else(|| panic!("no language for {path}"));
                    let parsed =
                        parse_file(grammars().ready(lang).unwrap(), source, Budget::unlimited())
                            .unwrap();
                    let lineages = if old {
                        (0..parsed.defs().defs.len())
                            .map(|i| {
                                let mut id = [0u8; 16];
                                id[..8].copy_from_slice(&(f as u64).to_le_bytes());
                                id[8..].copy_from_slice(&(i as u64).to_le_bytes());
                                LineageId(id)
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    SideFile {
                        path: path.clone(),
                        parsed,
                        lineages,
                    }
                })
                .collect(),
        }
    }

    /// `path:name` of definition `index` of file `file`.
    fn address(&self, side: &Side, file: usize, index: usize) -> String {
        format!(
            "{}:{}",
            self.0[file].0,
            side.files[file].parsed.defs().defs[index].name
        )
    }
}

type Events = Vec<(EventKind, Vec<(String, String)>)>;
type Sources = Vec<(String, String)>;

#[derive(Clone, PartialEq, Debug)]
enum From {
    Old(String, Option<f64>),
    Created(Option<String>),
}

/// A matching, by address.
#[derive(Clone, PartialEq, Debug)]
struct Run {
    outcomes: BTreeMap<String, (From, Events)>,
    deleted: Vec<String>,
    names: BTreeMap<String, String>,
    modules: Vec<(String, String)>,
}

impl Run {
    fn origin(&self, addr: &str) -> &From {
        &self.outcome(addr).0
    }

    fn events(&self, addr: &str) -> Vec<EventKind> {
        self.outcome(addr).1.iter().map(|e| e.0).collect()
    }

    fn renaming(&self, addr: &str, kind: EventKind) -> Vec<(String, String)> {
        let e = self.outcome(addr).1.iter().find(|e| e.0 == kind);
        e.unwrap_or_else(|| panic!("{addr} has no {kind:?}"))
            .1
            .clone()
    }

    fn outcome(&self, addr: &str) -> &(From, Events) {
        self.outcomes
            .get(addr)
            .unwrap_or_else(|| panic!("no new definition {addr}; have {:#?}", self.outcomes))
    }

    fn continues(&self, addr: &str, from: &str) {
        assert_eq!(
            self.origin(addr),
            &From::Old(from.to_string(), None),
            "{addr}: {self:#?}"
        );
    }

    fn guess(&self, addr: &str, from: &str) -> f64 {
        match self.origin(addr) {
            From::Old(f, Some(s)) if f == from => *s,
            other => panic!("{addr}: expected a guess from {from}, got {other:?}"),
        }
    }

    fn created(&self, addr: &str) {
        assert_eq!(self.origin(addr), &From::Created(None), "{addr}: {self:#?}");
    }

    fn is_deleted(&self, addr: &str) -> bool {
        self.deleted.iter().any(|d| d == addr)
    }
}

fn summarise(old: &Files, new: &Files, os: &Side, ns: &Side, m: &Matching) -> Run {
    let mut outcomes = BTreeMap::new();
    let mut last = None;
    for o in &m.outcomes {
        // One per new definition, in (file, index) order.
        assert!(last < Some((o.file, o.index)), "outcomes out of order");
        last = Some((o.file, o.index));
        let from = match o.origin {
            Origin::Continues {
                old_file,
                old_index,
                guess,
            } => From::Old(old.address(os, old_file, old_index), guess),
            Origin::Created { copied_from } => {
                From::Created(copied_from.map(|(f, i)| old.address(os, f, i)))
            }
        };
        let events = o
            .events
            .iter()
            .map(|e| (e.kind, e.renaming.clone()))
            .collect();
        outcomes.insert(new.address(ns, o.file, o.index), (from, events));
    }
    let total: usize = ns.files.iter().map(|f| f.parsed.defs().defs.len()).sum();
    assert_eq!(m.outcomes.len(), total, "one outcome per new definition");
    let mut sorted = m.deleted.clone();
    sorted.sort();
    assert_eq!(sorted, m.deleted, "deleted in order");
    Run {
        outcomes,
        deleted: m
            .deleted
            .iter()
            .map(|&(f, i)| old.address(os, f, i))
            .collect(),
        names: m.renames.names.clone(),
        modules: m.renames.modules.clone(),
    }
}

fn run(old: &[(&str, &str)], new: &[(&str, &str)]) -> Run {
    let (old, new) = (Files::of(old), Files::of(new));
    let (os, ns) = (old.side(true), new.side(false));
    let m = match_commit(&os, &ns).unwrap();
    summarise(&old, &new, &os, &ns, &m)
}

// ---- step 1 ----

#[test]
fn an_untouched_definition_in_an_edited_file_continues_with_no_events() {
    let r = run(
        &[(
            "a.py",
            "def f(x):\n    return x + 1\n\ndef g(y):\n    return y * 2\n",
        )],
        &[(
            "a.py",
            "def f(x):\n    return x + 1\n\ndef g(y):\n    return y * 3\n",
        )],
    );
    r.continues("a.py:f", "a.py:f");
    assert_eq!(r.events("a.py:f"), []);
    r.continues("a.py:", "a.py:");
    assert_eq!(r.events("a.py:"), []);
    assert!(r.deleted.is_empty());
}

#[test]
fn an_edited_body_is_body_changed() {
    let r = run(
        &[("a.py", "def g(y):\n    return y * 2\n")],
        &[(
            "a.py",
            "def g(y):\n    if y:\n        return str(y)\n    return None\n",
        )],
    );
    r.continues("a.py:g", "a.py:g");
    assert_eq!(r.events("a.py:g"), [BodyChanged]);
}

#[test]
fn a_consistent_local_rename_is_identifiers_changed_with_the_pairs() {
    let r = run(
        &[(
            "a.py",
            "def add(items):\n    total = 0\n    for i in items:\n        total += i\n    return total\n",
        )],
        &[(
            "a.py",
            "def add(items):\n    amount = 0\n    for i in items:\n        amount += i\n    return amount\n",
        )],
    );
    r.continues("a.py:add", "a.py:add");
    assert_eq!(r.events("a.py:add"), [IdentifiersChanged]);
    assert_eq!(
        r.renaming("a.py:add", IdentifiersChanged),
        [("total".to_string(), "amount".to_string())]
    );
}

#[test]
fn a_kind_changed_at_the_same_address_is_kept_and_body_changed() {
    let r = run(
        &[("a.py", "def X(a, b):\n    return a + b\n")],
        &[("a.py", "class X:\n    limit = 10\n")],
    );
    r.continues("a.py:X", "a.py:X");
    assert_eq!(r.events("a.py:X"), [BodyChanged]);
}

// ---- steps 2 and 3 ----

const F: &str = "def f(x):\n    y = x + 1\n    return y * 2\n";
const KEEP: &str = "def keep(a, b):\n    return a - b\n";
const OTHER: &str = "def other(s):\n    return s.strip()\n";

#[test]
fn a_renamed_function_with_the_same_body_is_renamed() {
    let r = run(
        &[("a.py", F)],
        &[("a.py", "def g(x):\n    y = x + 1\n    return y * 2\n")],
    );
    r.continues("a.py:g", "a.py:f");
    assert_eq!(r.events("a.py:g"), [Renamed]);
    assert_eq!(r.names.get("f").map(String::as_str), Some("g"));
}

#[test]
fn a_function_moved_to_another_file_is_moved() {
    let r = run(
        &[("a.py", &format!("{KEEP}\n{F}")), ("b.py", OTHER)],
        &[("a.py", KEEP), ("b.py", &format!("{OTHER}\n{F}"))],
    );
    r.continues("b.py:f", "a.py:f");
    assert_eq!(r.events("b.py:f"), [Moved]);
    assert_eq!(r.events("a.py:keep"), []);
    assert!(r.deleted.is_empty());
}

#[test]
fn moved_and_renamed_gives_both_events_in_that_order() {
    let g = F.replace("def f", "def g");
    let r = run(
        &[("a.py", &format!("{KEEP}\n{F}")), ("b.py", OTHER)],
        &[("a.py", KEEP), ("b.py", &format!("{OTHER}\n{g}"))],
    );
    r.continues("b.py:g", "a.py:f");
    assert_eq!(r.events("b.py:g"), [Moved, Renamed]);
}

#[test]
fn a_moved_file_carries_its_definitions_as_moved_with_parent() {
    let src = format!("import os\n\n{F}\n{KEEP}");
    let r = run(&[("a.py", &src)], &[("b.py", &src)]);
    r.continues("b.py:", "a.py:");
    assert_eq!(r.events("b.py:"), [Moved]);
    r.continues("b.py:f", "a.py:f");
    assert_eq!(r.events("b.py:f"), [MovedWithParent]);
    r.continues("b.py:keep", "a.py:keep");
    assert_eq!(r.events("b.py:keep"), [MovedWithParent]);
    assert!(r.deleted.is_empty());
    assert_eq!(r.modules, [("a".to_string(), "b".to_string())]);
}

#[test]
fn a_renamed_class_carries_its_methods() {
    let a = "class A:\n    def m(self):\n        return self.x + 1\n";
    let r = run(
        &[("a.py", a)],
        &[("a.py", &a.replace("class A", "class B"))],
    );
    r.continues("a.py:B", "a.py:A");
    assert_eq!(r.events("a.py:B"), [Renamed]);
    r.continues("a.py:B.m", "a.py:A.m");
    assert_eq!(r.events("a.py:B.m"), [MovedWithParent]);
}

#[test]
fn a_class_moved_with_one_method_edited_reports_the_edit() {
    let b = "class B:\n    def m(self):\n        return self.x + 1\n\n    def n(self):\n        return self.y * 2\n";
    let edited = b.replace(
        "return self.x + 1",
        "if self.x:\n            return 0\n        return self.x",
    );
    let r = run(
        &[("a.py", &format!("{KEEP}\n{b}"))],
        &[("a.py", KEEP), ("b.py", &edited)],
    );
    // Its tree differs and its shell alone links nothing: it continues by its members,
    // n shared and m of the same name, 1 / (2 + 2 - 1 - 1), as a guess.
    assert_eq!(r.guess("b.py:B", "a.py:B"), 0.5);
    assert_eq!(r.events("b.py:B"), [Moved]);
    assert_eq!(r.guess("b.py:B.m", "a.py:B.m"), 0.5);
    assert_eq!(r.events("b.py:B.m"), [MovedWithParent, BodyChanged]);
    r.continues("b.py:B.n", "a.py:B.n");
    assert_eq!(r.events("b.py:B.n"), [MovedWithParent]);
    r.created("b.py:");
}

// ---- steps 4 and 5 ----

#[test]
fn callers_of_a_renamed_function_are_references_updated() {
    let old =
        "def helper(x):\n    y = x + 1\n    return y * 2\n\ndef main():\n    return helper(3)\n";
    let r = run(
        &[("a.py", old)],
        &[("a.py", &old.replace("helper", "assist"))],
    );
    r.continues("a.py:assist", "a.py:helper");
    assert_eq!(r.events("a.py:assist"), [Renamed]);
    r.continues("a.py:main", "a.py:main");
    assert_eq!(r.events("a.py:main"), [ReferencesUpdated]);
}

#[test]
fn a_renamed_recursive_function_is_found() {
    let old = "def fact(n):\n    return 1 if n == 0 else n * fact(n - 1)\n";
    let r = run(
        &[("a.py", old)],
        &[("a.py", &old.replace("fact", "factorial"))],
    );
    r.continues("a.py:factorial", "a.py:fact");
    assert_eq!(r.events("a.py:factorial"), [Renamed]);
    assert_eq!(r.names.get("fact").map(String::as_str), Some("factorial"));
}

#[test]
fn importers_of_a_moved_module_are_references_updated() {
    let x = "def x(v):\n    w = v + 1\n    return w * 2\n";
    let b = "from a.old import x\n\ndef use(v):\n    return x(v) * 2\n";
    let r = run(
        &[("a/old.py", x), ("b.py", b)],
        &[("a/new.py", x), ("b.py", &b.replace("a.old", "a.new"))],
    );
    r.continues("a/new.py:", "a/old.py:");
    assert_eq!(r.events("a/new.py:"), [Moved]);
    assert_eq!(r.events("a/new.py:x"), [MovedWithParent]);
    r.continues("b.py:", "b.py:");
    assert_eq!(r.events("b.py:"), [ReferencesUpdated]);
    assert_eq!(r.events("b.py:use"), []);
}

#[test]
fn a_rename_found_in_pass_5_explains_another() {
    // `run` is recursive: its own rename explains it, in the first round. `wrapper` calls
    // it: only `run -> go`, found in that round, explains it, in the second. (Two
    // mutually recursive functions both renamed cannot be found this way: each needs the
    // other's rename first. See the report.)
    let old = "def run(n):\n    return 0 if n == 0 else run(n - 1) + 1\n\n\
               def wrapper(n):\n    return run(n) * 2\n\n\
               def main():\n    return wrapper(3)\n";
    let new = old.replace("run", "go").replace("wrapper", "wrap");
    let r = run(&[("a.py", old)], &[("a.py", &new)]);
    r.continues("a.py:go", "a.py:run");
    assert_eq!(r.events("a.py:go"), [Renamed]);
    r.continues("a.py:wrap", "a.py:wrapper");
    assert_eq!(r.events("a.py:wrap"), [Renamed, ReferencesUpdated]);
    r.continues("a.py:main", "a.py:main");
    assert_eq!(r.events("a.py:main"), [ReferencesUpdated]);
}

#[test]
fn two_mutually_recursive_functions_both_renamed_are_guesses() {
    // Neither rename can be found before the other, so pass 5 finds neither; their
    // skeletons are equal, so pass 6 links both as guesses.
    let old = "def is_even(n):\n    if n == 0:\n        return True\n    return is_odd(n - 1)\n\n\
               def is_odd(n):\n    if n == 0:\n        return False\n    return is_even(n - 1)\n";
    let new = old.replace("is_even", "even").replace("is_odd", "odd");
    let r = run(&[("a.py", old)], &[("a.py", &new)]);
    assert!(r.guess("a.py:even", "a.py:is_even") >= 0.8);
    assert!(r.guess("a.py:odd", "a.py:is_odd") >= 0.8);
    assert_eq!(r.events("a.py:even"), [Renamed, IdentifiersChanged]);
}

// ---- step 6 ----

const TWENTY: &str = "def process(items, limit):
    total = 0
    count = 0
    seen = set()
    for item in items:
        if item in seen:
            continue
        seen.add(item)
        if item.weight > limit:
            raise ValueError(item)
        total += item.weight
        count += 1
    if count == 0:
        return None
    average = total / count
    report = {'total': total, 'count': count}
    report['average'] = average
    log.info('processed %d items', count)
    cache[limit] = report
    return report
";

const RENDER: &str = "def render(page, width=80):
    lines = []
    for block in page.blocks:
        text = block.text.strip()
        while len(text) > width:
            lines.append(text[:width])
            text = text[width:]
        lines.append(text)
    return '\\n'.join(lines)
";

#[test]
fn renamed_and_edited_is_a_guess_with_its_score() {
    let new = TWENTY
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    let r = run(&[("a.py", TWENTY)], &[("a.py", &new)]);
    let s = r.guess("a.py:handle", "a.py:process");
    assert!((0.6..1.0).contains(&s), "{s}");
    assert_eq!(r.events("a.py:handle"), [Renamed, BodyChanged]);
}

#[test]
fn equal_skeletons_score_at_least_the_floor() {
    let old = "def scale(values, factor):\n    out = []\n    for v in values:\n        out.append(v * factor)\n    return out\n";
    let new = "def stretch(xs, k):\n    res = []\n    for x in xs:\n        res.append(x * k)\n    return res\n";
    let r = run(&[("a.py", old)], &[("a.py", new)]);
    let s = r.guess("a.py:stretch", "a.py:scale");
    assert!(s >= 0.8, "{s}");
    assert_eq!(r.events("a.py:stretch"), [Renamed, IdentifiersChanged]);
}

#[test]
fn unrelated_functions_are_created_and_deleted_not_linked() {
    let r = run(&[("a.py", TWENTY)], &[("a.py", RENDER)]);
    r.created("a.py:render");
    assert!(r.is_deleted("a.py:process"));
}

#[test]
fn a_file_moved_and_half_rewritten_continues_by_member_overlap() {
    let f1 = "def f1(a):\n    return a + 1\n";
    let f2 = "def f2(a, b):\n    return a * b\n";
    let f3 = "def f3(s):\n    return s.strip().lower()\n";
    let f4 = "def f4(xs):\n    return sorted(xs)[0]\n";
    let f5 = "def f5(d):\n    return list(d.keys())\n";
    // f4 and f5 keep their names with other bodies: 3 shared of 5 by relative name.
    let g4 = "def f4(path):\n    with open(path) as fh:\n        return fh.read()\n";
    let g5 = "def f5(n):\n    while n > 1:\n        n //= 2\n    return n\n";
    let old = [f1, f2, f3, f4, f5].join("\n");
    let new = [f1, f2, f3, g4, g5].join("\n");
    let r = run(&[("a.py", &old)], &[("b.py", &new)]);
    assert_eq!(r.guess("b.py:", "a.py:"), 0.6);
    assert_eq!(r.events("b.py:"), [Moved]);
    for f in ["f1", "f2", "f3"] {
        r.continues(&format!("b.py:{f}"), &format!("a.py:{f}"));
        assert_eq!(r.events(&format!("b.py:{f}")), [MovedWithParent]);
    }
    for f in ["f4", "f5"] {
        let at = format!("b.py:{f}");
        assert_eq!(r.guess(&at, &format!("a.py:{f}")), 0.6);
        assert_eq!(r.events(&at), [MovedWithParent, BodyChanged]);
    }
    assert!(r.deleted.is_empty());
    // A guess explains nothing else: no module renames from it.
    assert!(r.modules.is_empty());
}

#[test]
fn members_carried_by_a_guessed_container_are_guesses_too() {
    let old = "import os\nimport sys\n\ndef f1(a):\n    return a + 1\n\ndef f2(a, b):\n    return a * b\n\ndef f3(s):\n    return s.strip()\n";
    let new = "import os\nimport sys\n\ndef f1(a):\n    return a + 1\n\ndef f2(a, b):\n    return a * b\n\ndef f3(s):\n    return s.upper() + '!'\n";
    let r = run(&[("a.py", old)], &[("b.py", new)]);
    let s = r.guess("b.py:", "a.py:");
    assert!(s >= 0.5, "{s}");
    assert_eq!(r.guess("b.py:f3", "a.py:f3"), s);
    assert_eq!(r.events("b.py:f3"), [MovedWithParent, BodyChanged]);
    r.continues("b.py:f1", "a.py:f1");
}

// ---- containers match by members ----

/// `class Test{x}(T)` holding one method `test_{x}` that calls `{x}()`.
fn one_method_class(x: &str) -> String {
    format!("class Test{x}(T):\n    def test_{x}(self):\n        {x}()\n")
}

#[test]
fn two_one_method_classes_with_the_same_base_are_not_linked() {
    let r = run(
        &[("a.py", &format!("{KEEP}\n{}", one_method_class("a")))],
        &[("a.py", &format!("{KEEP}\n{}", one_method_class("b")))],
    );
    r.created("a.py:Testb");
    assert!(r.is_deleted("a.py:Testa"));
}

#[test]
fn two_one_method_classes_in_two_files_are_not_linked() {
    let r = run(
        &[
            ("a.py", &format!("{KEEP}\n{}", one_method_class("a"))),
            ("b.py", OTHER),
        ],
        &[
            ("a.py", KEEP),
            ("b.py", &format!("{OTHER}\n{}", one_method_class("b"))),
        ],
    );
    r.created("b.py:Testb");
    assert!(r.is_deleted("a.py:Testa"));
}

#[test]
fn five_one_method_classes_replaced_by_five_others_are_not_linked() {
    let old: Vec<String> = ["a", "b", "c", "d", "e"]
        .iter()
        .map(|x| one_method_class(x))
        .collect();
    let new: Vec<String> = ["p", "q", "r", "s", "t"]
        .iter()
        .map(|x| one_method_class(x))
        .collect();
    let r = run(
        &[("a.py", &format!("{KEEP}\n{}", old.join("\n")))],
        &[("a.py", &format!("{KEEP}\n{}", new.join("\n")))],
    );
    for x in ["p", "q", "r", "s", "t"] {
        r.created(&format!("a.py:Test{x}"));
    }
    for x in ["a", "b", "c", "d", "e"] {
        assert!(r.is_deleted(&format!("a.py:Test{x}")), "{x}");
    }
}

#[test]
fn two_files_with_the_same_imports_and_unrelated_functions_are_not_linked() {
    let imports = "import os\nimport sys\nimport json\nfrom typing import Any\n\n";
    let r = run(
        &[(
            "a.py",
            &format!(
                "{imports}def f(x):\n    return os.path.join(x, 'a')\n\ndef g(y):\n    return sys.argv[y]\n"
            ),
        )],
        &[(
            "b.py",
            &format!(
                "{imports}def h(z):\n    return json.dumps(z)\n\ndef k(w: Any):\n    return w is None\n"
            ),
        )],
    );
    r.created("b.py:");
    assert!(r.is_deleted("a.py:"));
}

#[test]
fn a_renamed_class_whose_methods_name_it_is_found_with_certainty() {
    let old = "class Old:\n    def make(self):\n        return Old()\n";
    let r = run(&[("a.py", old)], &[("a.py", &old.replace("Old", "New"))]);
    r.continues("a.py:New", "a.py:Old");
    assert_eq!(r.events("a.py:New"), [Renamed]);
    r.continues("a.py:New.make", "a.py:Old.make");
    // `make` changed only by the class's own rename, found in this commit.
    assert_eq!(
        r.events("a.py:New.make"),
        [MovedWithParent, ReferencesUpdated]
    );
}

const M1: &str = "    def m1(self, a):\n        return self.base + a\n";
const M2: &str = "    def m2(self, items):\n        return [i * 2 for i in items]\n";
const M3: &str = "    def m3(self):\n        self.count += 1\n        return self.count\n";
const M4: &str = "    def m4(self, key):\n        return self.table.get(key, None)\n";
const M5: &str =
    "    def m5(self, path):\n        with open(path) as fh:\n            return fh.read()\n";

#[test]
fn a_renamed_class_with_one_method_rewritten_is_a_guess_by_member_overlap() {
    let m3 = "    def m3(self):\n        raise NotImplementedError('later')\n";
    let r = run(
        &[("a.py", &format!("class A(Base):\n{M1}\n{M2}\n{M3}"))],
        &[("a.py", &format!("class B(Base):\n{M1}\n{M2}\n{m3}"))],
    );
    let s = r.guess("a.py:B", "a.py:A");
    assert_eq!(s, 2.0 / 3.0);
    assert_eq!(r.events("a.py:B"), [Renamed]);
    assert_eq!(r.guess("a.py:B.m3", "a.py:A.m3"), s);
    assert_eq!(r.events("a.py:B.m3"), [MovedWithParent, BodyChanged]);
    r.continues("a.py:B.m1", "a.py:A.m1");
    assert_eq!(r.events("a.py:B.m1"), [MovedWithParent]);
}

#[test]
fn a_class_keeping_one_of_five_methods_is_not_linked() {
    let r = run(
        &[(
            "a.py",
            &format!("class A(Base):\n{M1}\n{M2}\n{M3}\n{M4}\n{M5}"),
        )],
        &[("a.py", &format!("class B(Base):\n{M1}"))],
    );
    r.created("a.py:B");
    assert!(r.is_deleted("a.py:A"));
    // The method itself still continues, from a container that did not.
    r.continues("a.py:B.m1", "a.py:A.m1");
    assert_eq!(r.events("a.py:B.m1"), [Moved]);
}

#[test]
fn a_moved_file_with_all_its_definitions_is_certain() {
    let src = format!("import os\n\nclass C(Base):\n{M1}\n{M2}\n\n{F}");
    let r = run(&[("a.py", &src)], &[("b.py", &src)]);
    r.continues("b.py:", "a.py:");
    r.continues("b.py:C", "a.py:C");
    r.continues("b.py:C.m1", "a.py:C.m1");
    assert_eq!(r.events("b.py:C.m1"), [MovedWithParent]);
}

#[test]
fn a_copied_class_needs_the_same_members() {
    let a = format!("class A(Base):\n{M1}\n{M2}");
    let b = format!("class B(Base):\n{M1}\n{M2}");
    let c = format!("class C(Base):\n{M3}\n{M4}");
    let r = run(&[("a.py", &a)], &[("a.py", &format!("{a}\n{b}\n{c}"))]);
    r.continues("a.py:A", "a.py:A");
    assert_eq!(
        r.origin("a.py:B"),
        &From::Created(Some("a.py:A".to_string()))
    );
    // The same shell, other members: not a copy.
    r.created("a.py:C");
}

// ---- fix round 1: shells one level up ----

/// Every new definition is created and every old one deleted: nothing links.
fn nothing_links(r: &Run) {
    for (addr, (from, _)) in &r.outcomes {
        assert!(matches!(from, From::Created(_)), "{addr} links: {from:?}");
    }
}

#[test]
fn a_file_whose_classes_were_all_rewritten_is_not_linked() {
    let old = "import json\n\nclass Config:\n    def load(self):\n        return json.load(open(self.path))\n\n\
               class Runner:\n    def go(self, x):\n        return [y * 2 for y in x if y]\n";
    let new = "import yaml\nimport sys\n\nclass Config:\n    def load(self):\n        return yaml.safe_load(sys.stdin.read())\n\n\
               class Runner:\n    def go(self, n):\n        while n > 1:\n            n = n // 3\n        return n\n";
    let r = run(&[("a.py", old)], &[("b.py", new)]);
    nothing_links(&r);
    assert_eq!(r.deleted.len(), 5, "{:?}", r.deleted);
}

#[test]
fn a_moved_class_with_its_methods_rewritten_is_not_linked() {
    let old = "import base\n\nclass Handler(base.Base):\n    def run(self, job):\n        return self.queue.put(job, block=False)\n\n    def stop(self):\n        self.alive = False\n        self.queue.close()\n";
    let new = "import base\n\nclass Handler(base.Base):\n    def run(self, path):\n        with open(path) as fh:\n            return len(fh.read())\n\n    def stop(self):\n        raise SystemExit(3)\n";
    let r = run(&[("old/handlers.py", old)], &[("new/handlers.py", new)]);
    nothing_links(&r);
}

// ---- fix round 1: tiny members ----

#[test]
fn a_tiny_method_does_not_link_across_unrelated_classes() {
    let r = run(
        &[(
            "a.py",
            "class Alpha(Base):\n    def __init__(self):\n        pass\n\n    def go(self, x):\n        return self.fetch(x) + compute(x, 3)\n",
        )],
        &[(
            "b.py",
            "class Beta(Other):\n    def __init__(self):\n        pass\n\n    def run(self, path):\n        return open(path).read().split()\n",
        )],
    );
    r.created("b.py:Beta.__init__");
    assert!(r.is_deleted("a.py:Alpha.__init__"));
}

#[test]
fn a_tiny_method_follows_its_class_when_it_is_moved_and_renamed() {
    let class = "class A(Base):\n    def __init__(self):\n        pass\n\n    def go(self, x):\n        return self.fetch(x) + compute(x, 3)\n";
    let r = run(
        &[("a.py", &format!("{KEEP}\n{class}"))],
        &[
            ("a.py", KEEP),
            ("b.py", &class.replace("class A", "class B")),
        ],
    );
    r.continues("b.py:B", "a.py:A");
    r.continues("b.py:B.__init__", "a.py:A.__init__");
    assert_eq!(r.events("b.py:B.__init__"), [MovedWithParent]);
}

#[test]
fn one_shared_tiny_member_is_not_evidence() {
    let r = run(
        &[(
            "a.py",
            "class P(B):\n    alpha = compute_alpha(1, 2, 3)\n\n    def __init__(self):\n        pass\n",
        )],
        &[(
            "a.py",
            "class Q(C, D):\n    beta = something_else('x', y=2)\n\n    def __init__(self):\n        pass\n",
        )],
    );
    r.created("a.py:Q");
    assert!(r.is_deleted("a.py:P"));
}

#[test]
fn a_file_of_constants_still_links() {
    // (In Python, class attributes are not definitions; a file's constants are.) Three
    // tiny members shared, 3 + 3 + 3 items: enough evidence together.
    let r = run(
        &[("a.py", "A = 1\nB = 2\nC = 3\n")],
        &[("b.py", "A = 1\nB = 2\nC = 3\nD = 4\n")],
    );
    assert_eq!(r.guess("b.py:", "a.py:"), 0.75);
    r.continues("b.py:A", "a.py:A");
}

// ---- fix round 1: following a container to where its members went ----

/// A method of `n` lines, its own constant `k` in each, so that methods differ.
fn method(name: &str, k: usize) -> String {
    format!(
        "    def {name}(self, items, limit):\n        total = {k}\n        for item in items:\n            if item.weight > limit:\n                total += item.weight * {k}\n        self.log.info('done %d', total)\n        return total\n"
    )
}

fn edited(m: &str) -> String {
    m.replace(
        "self.log.info('done %d', total)",
        "self.log.warning('done %s', total)",
    )
}

#[test]
fn a_moved_file_whose_only_class_was_renamed_and_edited_continues_as_a_guess() {
    let (a, b, c) = (method("a", 1), method("b", 2), method("c", 3));
    let old = format!("import log\n\nclass Dispatcher(Base):\n{a}\n{b}\n{c}");
    let new = format!(
        "import log\n\nclass Transport(Base):\n{a}\n{b}\n{}",
        edited(&c)
    );
    let r = run(&[("x/dispatch.py", &old)], &[("y/transport.py", &new)]);
    let class = r.guess("y/transport.py:Transport", "x/dispatch.py:Dispatcher");
    assert_eq!(class, 2.0 / 3.0);
    // The file follows its one member, all of them: an overlap of 1. But that member's
    // own link is a guess at 2/3, and the file's link is no surer than it.
    let file = r.guess("y/transport.py:", "x/dispatch.py:");
    assert_eq!(file, class);
    assert_eq!(r.events("y/transport.py:"), [Moved]);
}

#[test]
fn a_moved_file_whose_classes_were_each_edited_continues_as_a_guess() {
    let class = |name: &str, k: usize, edit: bool| {
        let (m, n) = (method("m", k), method("n", k + 1));
        let n = if edit { edited(&n) } else { n };
        format!("class {name}(Base):\n{m}\n{n}")
    };
    let old = ["P", "Q", "R"]
        .iter()
        .enumerate()
        .map(|(i, c)| class(c, i * 10, false))
        .collect::<Vec<_>>()
        .join("\n");
    let new = ["P", "Q", "R"]
        .iter()
        .enumerate()
        .map(|(i, c)| class(c, i * 10, true))
        .collect::<Vec<_>>()
        .join("\n");
    let r = run(&[("a.py", &old)], &[("b.py", &new)]);
    let mut lowest = 1.0f64;
    for c in ["P", "Q", "R"] {
        let s = r.guess(&format!("b.py:{c}"), &format!("a.py:{c}"));
        assert!(s >= 0.5, "{c}: {s}");
        lowest = lowest.min(s);
    }
    // Every class went along (an overlap of 1), each by a guess: the file's score is
    // the lowest of theirs.
    assert!(lowest < 1.0);
    assert_eq!(r.guess("b.py:", "a.py:"), lowest);
}

#[test]
fn two_files_whose_members_went_to_one_file_give_it_to_one() {
    let f = |name: &str, k: usize, edit: bool| {
        // As a top-level function: one level of indentation less.
        let m: String = method(name, k)
            .lines()
            .map(|l| l.strip_prefix("    ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        if edit { edited(&m) } else { m }
    };
    let x = format!("{}\n{}", f("f1", 1, false), f("f2", 2, false));
    let y = format!("{}\n{}", f("f3", 3, false), f("f4", 4, false));
    let z = [
        f("f1", 1, true),
        f("f2", 2, true),
        f("f3", 3, true),
        f("f4", 4, true),
    ]
    .join("\n");
    let old = [("p/x.py", x.as_str()), ("p/y.py", y.as_str())];
    let new = [("q/z.py", z.as_str())];
    let r = run(&old, &new);
    // A tie at 2 / (2 + 4 - 2): the candidate order gives it to the first address.
    assert_eq!(r.guess("q/z.py:", "p/x.py:"), 0.5);
    assert!(r.is_deleted("p/y.py:"));
    let mut reversed = old.to_vec();
    reversed.reverse();
    let again = run(&reversed, &new);
    assert_eq!(again.outcomes, r.outcomes);
    assert_eq!(again.deleted, r.deleted);
}

#[test]
fn a_file_one_of_whose_functions_moved_does_not_follow_it() {
    let f = |name: &str, k: usize| {
        let m = method(name, k);
        m.lines()
            .map(|l| l.strip_prefix("    ").unwrap_or(l))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    };
    let old: Vec<String> = (1..=5).map(|i| f(&format!("f{i}"), i)).collect();
    let r = run(
        &[("a.py", &old.join("\n"))],
        &[("b.py", &format!("{}\n{}", edited(&old[0]), f("other", 9)))],
    );
    r.created("b.py:");
    assert!(r.is_deleted("a.py:"));
}

// ---- fix round 1: small items ----

#[test]
fn a_module_and_a_definition_do_not_pair_at_the_floor() {
    // A file with no definitions and a function of the same statements.
    let body = "total = compute(alpha, beta)\nreport(total, gamma)\n";
    let func = format!(
        "def run():\n{}",
        body.lines()
            .map(|l| format!("    {l}\n"))
            .collect::<String>()
    );
    let r = run(
        &[("a.py", body), ("b.py", KEEP)],
        &[("b.py", &format!("{KEEP}\n{func}"))],
    );
    r.created("b.py:run");
    assert!(r.is_deleted("a.py:"));
}

#[test]
fn a_budget_failure_names_the_file() {
    let (old, new) = (Files::of(&[("a.py", F)]), Files::of(&[("b.py", RENDER)]));
    let (mut os, ns) = (old.side(true), new.side(false));
    os.files[0].parsed.set_budget(Budget::seconds(0.0));
    let err = match_commit(&os, &ns).unwrap_err();
    assert_eq!(
        err,
        MatchError::OverBudget {
            path: "a.py".to_string()
        }
    );
}

// ---- step 7 ----

#[test]
fn a_copy_is_created_copied_from_and_the_original_continues() {
    let r = run(
        &[("a.py", &format!("{KEEP}\n{F}"))],
        &[("a.py", &format!("{KEEP}\n{F}")), ("b.py", F)],
    );
    r.continues("a.py:f", "a.py:f");
    assert_eq!(r.events("a.py:f"), []);
    assert_eq!(
        r.origin("b.py:f"),
        &From::Created(Some("a.py:f".to_string()))
    );
    assert_eq!(r.events("b.py:f"), []);
}

// ---- choosing ----

#[test]
fn the_same_name_wins_a_tie() {
    let f = F;
    let g = F.replace("def f", "def g");
    let r = run(
        &[("a.py", &format!("{KEEP}\n{f}\n{g}"))],
        &[("a.py", KEEP), ("b.py", &g)],
    );
    r.continues("b.py:g", "a.py:g");
    assert!(r.is_deleted("a.py:f"));
}

#[test]
fn the_same_path_wins_next() {
    let g = F.replace("def f", "def g");
    let h = F.replace("def f", "def h");
    let r = run(
        &[
            ("a.py", &format!("{KEEP}\n{F}")),
            ("b.py", &format!("{OTHER}\n{g}")),
        ],
        &[("a.py", &format!("{KEEP}\n{h}")), ("b.py", OTHER)],
    );
    r.continues("a.py:h", "a.py:f");
    assert!(r.is_deleted("b.py:g"));
}

#[test]
fn the_longest_common_leading_path_wins_after_that() {
    let g = F.replace("def f", "def g");
    let h = F.replace("def f", "def h");
    let r = run(
        &[
            ("p/q/a.py", &format!("{KEEP}\n{F}")),
            ("p/r/b.py", &format!("{OTHER}\n{g}")),
        ],
        &[("p/q/a.py", KEEP), ("p/r/b.py", OTHER), ("p/r/c.py", &h)],
    );
    r.continues("p/r/c.py:h", "p/r/b.py:g");
    assert!(r.is_deleted("p/q/a.py:f"));
}

#[test]
fn ties_fall_back_to_address_order_and_are_stable() {
    let g = F.replace("def f", "def g");
    let h = F.replace("def f", "def h");
    let p = format!("{KEEP}\n{F}");
    let q = format!("{OTHER}\n{g}");
    let old = [("x/p.py", p.as_str()), ("x/q.py", q.as_str())];
    let new = [("x/p.py", KEEP), ("x/q.py", OTHER), ("y/r.py", h.as_str())];
    let first = run(&old, &new);
    first.continues("y/r.py:h", "x/p.py:f");
    assert!(first.is_deleted("x/q.py:g"));
    assert_eq!(run(&old, &new), first);
    let (mut old_rev, mut new_rev) = (old.to_vec(), new.to_vec());
    old_rev.reverse();
    new_rev.reverse();
    let reversed = run(&old_rev, &new_rev);
    // The same pairing, with deletions listed in the caller's order.
    assert_eq!(reversed.outcomes, first.outcomes);
    assert_eq!(reversed.deleted, first.deleted);
    assert_eq!(reversed.names, first.names);
    assert_eq!(reversed.modules, first.modules);
}

#[test]
fn indices_are_reported_in_the_callers_order() {
    let old = Files::of(&[("b.py", KEEP), ("a.py", F)]);
    let new = Files::of(&[("b.py", KEEP), ("c.py", F)]);
    let (os, ns) = (old.side(true), new.side(false));
    let m = match_commit(&os, &ns).unwrap();
    let f = m
        .outcomes
        .iter()
        .find(|o| o.file == 1 && o.index == 1)
        .unwrap();
    assert_eq!(
        f.origin,
        Origin::Continues {
            old_file: 1,
            old_index: 1,
            guess: None
        }
    );
    assert_eq!(m.outcomes[0].file, 0);
}

// ---- honesty ----

#[test]
fn tiny_definitions_do_not_link_across_a_rename_and_a_move() {
    let r = run(
        &[("a.py", &format!("X = 0\n\n{KEEP}")), ("b.py", OTHER)],
        &[("a.py", KEEP), ("b.py", &format!("{OTHER}\nY = 0\n"))],
    );
    r.created("b.py:Y");
    assert!(r.is_deleted("a.py:X"));
}

#[test]
fn a_tiny_definition_renamed_in_place_is_renamed() {
    let r = run(
        &[("a.py", &format!("X = 0\n\n{KEEP}"))],
        &[("a.py", &format!("Y = 0\n\n{KEEP}"))],
    );
    r.continues("a.py:Y", "a.py:X");
    assert_eq!(r.events("a.py:Y"), [Renamed]);
}

#[test]
fn kinds_never_cross() {
    let body =
        "    a = compute(1)\n    b = compute(2)\n    c = a + b\n    d = a * b\n    log(c, d)\n";
    let r = run(
        &[("a.py", &format!("def build():\n{body}"))],
        &[("a.py", &format!("class Build:\n{body}"))],
    );
    r.created("a.py:Build");
    assert!(r.is_deleted("a.py:build"));
}

#[test]
fn a_rename_is_not_used_where_its_target_already_occurs() {
    // `a` is renamed `b` beside an existing `b` (so it is `b#2`): `a -> b` is a rename
    // of this commit. `f` used both, so under it `a(x) - b(x)` would look like
    // `b(x) - b(x)`. f really changed: body_changed, not references_updated.
    let b = "def b(x):\n    return x\n";
    let body = "(x):\n    y = x + 1\n    return y * 2\n";
    let old = format!("def a{body}\n{b}\ndef f(x):\n    return a(x) - b(x)\n");
    let new = format!("{b}\ndef b{body}\ndef f(x):\n    return b(x) - b(x)\n");
    let r = run(&[("a.py", &old)], &[("a.py", &new)]);
    r.continues("a.py:b#2", "a.py:a");
    assert_eq!(r.names.get("a").map(String::as_str), Some("b"));
    r.continues("a.py:f", "a.py:f");
    assert_eq!(r.events("a.py:f"), [BodyChanged]);
}

// ---- reordered ----

#[test]
fn swapping_two_methods_is_reordered_on_the_class() {
    let m = "    def m(self):\n        return self.x + 1\n";
    let n = "    def n(self):\n        return self.y * 2\n";
    let r = run(
        &[("a.py", &format!("class C:\n{m}\n{n}"))],
        &[("a.py", &format!("class C:\n{n}\n{m}"))],
    );
    assert_eq!(r.events("a.py:C"), [Reordered]);
    assert_eq!(r.events("a.py:C.m"), []);
    assert_eq!(r.events("a.py:C.n"), []);
    assert_eq!(r.events("a.py:"), []);
}

#[test]
fn adding_a_method_is_not_a_reorder() {
    let m = "    def m(self):\n        return self.x + 1\n";
    let n = "    def n(self):\n        return self.y * 2\n";
    let r = run(
        &[("a.py", &format!("class C:\n{m}"))],
        &[("a.py", &format!("class C:\n{n}\n{m}"))],
    );
    // A hole more changes the class's shape, but nothing that continues moved.
    assert!(
        !r.events("a.py:C").contains(&Reordered),
        "{:?}",
        r.events("a.py:C")
    );
    assert_eq!(r.events("a.py:C.m"), []);
    r.created("a.py:C.n");
}

#[test]
fn swapping_two_top_level_functions_is_reordered_on_the_module() {
    let r = run(
        &[("a.py", &format!("{F}\n{KEEP}"))],
        &[("a.py", &format!("{KEEP}\n{F}"))],
    );
    assert_eq!(r.events("a.py:"), [Reordered]);
    assert_eq!(r.events("a.py:f"), []);
    assert_eq!(r.events("a.py:keep"), []);
}

// ---- both languages ----

#[test]
fn a_haskell_function_renamed_across_signature_and_equations() {
    let old = "module M where\n\nfact :: Int -> Int\nfact 0 = 1\nfact n = n * fact (n - 1)\n";
    let r = run(
        &[("M.hs", old)],
        &[("M.hs", &old.replace("fact", "factorial"))],
    );
    r.continues("M.hs:factorial", "M.hs:fact");
    assert_eq!(r.events("M.hs:factorial"), [Renamed]);
}

#[test]
fn a_haskell_module_move_updates_qualified_imports() {
    let draft = "module Server.Draft where\n\nimport Data.List (sort)\nimport Data.Maybe (fromMaybe)\n\nrun :: [Int] -> [Int]\nrun xs = sort (map (+ 1) xs)\n";
    let main = "module Main where\n\nimport qualified Server.Draft\n\nmain :: IO ()\nmain = print (Server.Draft.run [3, 1, 2])\n";
    let r = run(
        &[("Server/Draft.hs", draft), ("Main.hs", main)],
        &[
            (
                "Server/Conjure.hs",
                &draft.replace("Server.Draft", "Server.Conjure"),
            ),
            ("Main.hs", &main.replace("Server.Draft", "Server.Conjure")),
        ],
    );
    r.continues("Server/Conjure.hs:", "Server/Draft.hs:");
    assert_eq!(r.events("Server/Conjure.hs:"), [Moved]);
    r.continues("Server/Conjure.hs:run", "Server/Draft.hs:run");
    assert_eq!(r.events("Server/Conjure.hs:run"), [MovedWithParent]);
    r.continues("Main.hs:", "Main.hs:");
    assert_eq!(r.events("Main.hs:"), [ReferencesUpdated]);
    assert_eq!(r.events("Main.hs:main"), [ReferencesUpdated]);
}

// ---- match_with ----

fn given(old: (usize, usize), new: (usize, usize), guess: Option<f64>) -> GivenPair {
    GivenPair { old, new, guess }
}

fn run_with(old: &[(&str, &str)], new: &[(&str, &str)], paired: &[GivenPair]) -> Run {
    let (old, new) = (Files::of(old), Files::of(new));
    let (os, ns) = (old.side(true), new.side(false));
    let m = match_with(&os, &ns, paired, Renames::default()).unwrap();
    summarise(&old, &new, &os, &ns, &m)
}

/// `total` renamed `net_total` and edited in one commit, and a caller that reads
/// `obj.total`, now `obj.net_total`: definitions 1 and 2 of `a.py`.
const TOTAL_OLD: &str =
    "def total(obj):\n    return obj.a + obj.b\n\n\ndef show(obj):\n    print(obj.total)\n";
const TOTAL_NEW: &str = "def net_total(obj):\n    return obj.a + obj.b - obj.c\n\n\ndef show(obj):\n    print(obj.net_total)\n";

#[test]
fn a_guessed_given_pair_records_no_rename() {
    let r = run_with(
        &[("a.py", TOTAL_OLD)],
        &[("a.py", TOTAL_NEW)],
        &[given((0, 1), (0, 1), Some(0.7))],
    );
    assert_eq!(r.guess("a.py:net_total", "a.py:total"), 0.7);
    assert_eq!(r.events("a.py:net_total"), [Renamed, BodyChanged]);
    assert!(r.names.is_empty(), "{:?}", r.names);
    assert_eq!(r.events("a.py:show"), [IdentifiersChanged]);
    assert_eq!(
        r.renaming("a.py:show", IdentifiersChanged),
        [("total".to_string(), "net_total".to_string())]
    );
}

#[test]
fn a_certain_given_pair_still_records_its_rename() {
    let r = run_with(
        &[("a.py", TOTAL_OLD)],
        &[("a.py", TOTAL_NEW)],
        &[given((0, 1), (0, 1), None)],
    );
    r.continues("a.py:net_total", "a.py:total");
    assert_eq!(
        r.names,
        [("total".to_string(), "net_total".to_string())]
            .into_iter()
            .collect()
    );
    assert_eq!(r.events("a.py:show"), [ReferencesUpdated]);
}

#[test]
fn match_with_starts_from_the_given_pairs_and_renames() {
    let old = Files::of(&[("a.py", &format!("{F}\ndef main():\n    return f(1)\n"))]);
    let new = Files::of(&[(
        "a.py",
        &format!("{}\ndef main():\n    return zz(1)\n", RENDER),
    )]);
    let (os, ns) = (old.side(true), new.side(false));
    // f is paired with render although they are unrelated, and f -> zz is known.
    let renames = Renames {
        names: [("f".to_string(), "zz".to_string())].into_iter().collect(),
        modules: Vec::new(),
    };
    let m = match_with(&os, &ns, &[given((0, 1), (0, 1), None)], renames).unwrap();
    let r = summarise(&old, &new, &os, &ns, &m);
    r.continues("a.py:render", "a.py:f");
    assert_eq!(r.events("a.py:render"), [Renamed, BodyChanged]);
    assert_eq!(r.events("a.py:main"), [ReferencesUpdated]);
    // Pairs out of range, or naming a definition twice, are ignored.
    let m = match_with(
        &os,
        &ns,
        &[
            given((0, 1), (0, 1), None),
            given((0, 1), (0, 2), None),
            given((9, 9), (0, 0), None),
            given((0, 0), (5, 0), None),
        ],
        Renames::default(),
    )
    .unwrap();
    let r = summarise(&old, &new, &os, &ns, &m);
    r.continues("a.py:render", "a.py:f");
    r.continues("a.py:main", "a.py:main");
}

#[test]
fn an_empty_comparison_is_empty() {
    let (old, new) = (Files::of(&[]), Files::of(&[]));
    let m = match_commit(&old.side(true), &new.side(false)).unwrap();
    assert!(m.outcomes.is_empty() && m.deleted.is_empty() && m.renames.is_empty());
}

#[test]
fn pairs_at_the_floor_are_linked_in_candidate_order() {
    // Definitions of one skeleton, unlike in their shingles: every pair scores exactly
    // the floor. They are linked without being listed; the result must be that of
    // sorting every pair in candidate order and linking greedily.
    let paths_old = ["a/x.py", "a/y.py", "b/x.py", "c/d/e.py", "c/g.py"];
    let paths_new = ["a/x.py", "a/z.py", "b/y.py", "c/d/f.py", "q.py"];
    let mut seed = 12345u64;
    let mut next = |m: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % m
    };
    for round in 0..20 {
        let mut uniq = 0;
        let old = floor_side(&paths_old, &[], &mut uniq, &mut next);
        let taken: Vec<(String, String)> = old
            .iter()
            .flat_map(|(p, ns, _)| ns.iter().map(move |n| (p.clone(), n.clone())))
            .collect();
        let new = floor_side(&paths_new, &taken, &mut uniq, &mut next);
        let expected = greedy_links_in_candidate_order(&old, &new);
        let got = links_the_matcher_makes(&old, &new);
        assert!(expected.len() >= 5, "round {round}: {expected:?}");
        assert_eq!(got, expected, "round {round}");
    }
}

/// One side of a round: the files at `paths`, each with a few of the function names
/// (none of `avoid`), as (path, names, source). The draws come from `next`.
fn floor_side(
    paths: &[&str],
    avoid: &[(String, String)],
    uniq: &mut usize,
    next: &mut dyn FnMut(usize) -> usize,
) -> Vec<(String, Vec<String>, String)> {
    let names = ["get", "put", "run", "load", "save"];
    let mut files: Vec<(String, Vec<String>)> =
        paths.iter().map(|p| (p.to_string(), vec![])).collect();
    for _ in 0..12 {
        let f = next(paths.len());
        let name = names[next(names.len())].to_string();
        if files[f].1.contains(&name) || avoid.contains(&(paths[f].to_string(), name.clone())) {
            continue;
        }
        files[f].1.push(name);
    }
    files
        .into_iter()
        .map(|(p, ns)| {
            let src: Vec<String> = ns
                .iter()
                .map(|n| {
                    *uniq += 1;
                    format!("def {n}(self, a{uniq}):\n    return self.f{uniq}(a{uniq}).g{uniq}\n")
                })
                .collect();
            (p, ns, src.join("\n"))
        })
        .collect::<Vec<_>>()
}

/// Brute force: (path, index, name) of each definition, every pair sorted in candidate
/// order and linked greedily, as new address to old address.
fn greedy_links_in_candidate_order(
    old: &[(String, Vec<String>, String)],
    new: &[(String, Vec<String>, String)],
) -> BTreeMap<String, String> {
    let defs = |side: &[(String, Vec<String>, String)]| -> Vec<(String, usize, String)> {
        side.iter()
            .flat_map(|(p, ns, _)| {
                ns.iter()
                    .enumerate()
                    .map(move |(i, n)| (p.clone(), i + 1, n.clone()))
            })
            .collect()
    };
    let (od, nd) = (defs(old), defs(new));
    let mut pairs = Vec::new();
    for o in &od {
        for n in &nd {
            let common =
                o.0.split('/')
                    .zip(n.0.split('/'))
                    .take_while(|(a, b)| a == b)
                    .count();
            pairs.push((
                (
                    o.2 != n.2,
                    o.0 != n.0,
                    std::cmp::Reverse(common),
                    (o.0.clone(), o.1),
                    (n.0.clone(), n.1),
                ),
                o,
                n,
            ));
        }
    }
    pairs.sort();
    let mut expected = BTreeMap::new();
    let (mut used_o, mut used_n) = (Vec::new(), Vec::new());
    for (_, o, n) in pairs {
        if !used_o.contains(o) && !used_n.contains(n) {
            used_o.push(o.clone());
            used_n.push(n.clone());
            expected.insert(format!("{}:{}", n.0, n.2), format!("{}:{}", o.0, o.2));
        }
    }
    expected
}

/// What the matcher links between the two sides, as new address to old address: the
/// functions it paired by a score, each checked to score the floor.
fn links_the_matcher_makes(
    old: &[(String, Vec<String>, String)],
    new: &[(String, Vec<String>, String)],
) -> BTreeMap<String, String> {
    let as_refs = |side: &[(String, Vec<String>, String)]| -> Vec<(String, String)> {
        side.iter()
            .map(|(p, _, s)| (p.clone(), s.clone()))
            .collect()
    };
    let (o2, n2) = (as_refs(old), as_refs(new));
    let o3: Vec<(&str, &str)> = o2.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let n3: Vec<(&str, &str)> = n2.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let r = run(&o3, &n3);
    let mut got = BTreeMap::new();
    for (addr, (from, _)) in &r.outcomes {
        // Files follow their members (the last pass); here only the functions count.
        if addr.ends_with(':') {
            continue;
        }
        if let From::Old(o, Some(score)) = from {
            assert_eq!(*score, 0.8, "{addr}");
            got.insert(addr.clone(), o.clone());
        }
    }
    got
}

// ---- scale ----

/// `n` gone and `n` came functions of a few lines, in files of 50; half of the came
/// ones are near-copies of a gone one under another name and path, the rest unrelated.
fn reorganisation(n: usize) -> (Sources, Sources) {
    let gone = |i: usize| {
        format!(
            "def old_{i}(a{i}, b):\n    total_{i} = a{i} + {i}\n    for item in b.items_{i}:\n        total_{i} += item * {}\n    if total_{i} > {}:\n        return str(total_{i})\n    return log_{i}(total_{i}, b)\n",
            i % 7,
            i * 3
        )
    };
    let came = |i: usize| {
        if i.is_multiple_of(2) {
            // A near-copy: renamed, and one line edited.
            gone(i)
                .replace(&format!("def old_{i}"), &format!("def new_{i}"))
                .replace(
                    &format!("return str(total_{i})"),
                    &format!("return repr(total_{i}) + 'x'"),
                )
        } else {
            format!(
                "def fresh_{i}(path_{i}, mode='r'):\n    with open(path_{i}, mode) as fh_{i}:\n        data_{i} = fh_{i}.read().split()\n    while len(data_{i}) > {}:\n        data_{i}.pop()\n    return {{'n': len(data_{i}), 'k': {i}}}\n",
                i % 11
            )
        }
    };
    let files = |prefix: &str, f: &dyn Fn(usize) -> String| {
        (0..n.div_ceil(50))
            .map(|k| {
                let body: Vec<String> = (k * 50..((k + 1) * 50).min(n)).map(f).collect();
                (format!("{prefix}/m{k}.py"), body.join("\n"))
            })
            .collect::<Vec<_>>()
    };
    (files("old", &gone), files("new", &came))
}

fn time_reorganisation(n: usize) -> (f64, Run) {
    time(reorganisation(n))
}

#[test]
fn a_large_reorganisation_is_matched_quickly() {
    let n = 3000;
    let (_, work, r) = measure(reorganisation(n));
    assert!(work.walks <= 8 * 2 * n as u64, "{work:?}");
    for i in 0..n {
        let k = i / 50;
        if i.is_multiple_of(2) {
            let s = r.guess(
                &format!("new/m{k}.py:new_{i}"),
                &format!("old/m{k}.py:old_{i}"),
            );
            assert!((0.6..1.0).contains(&s), "{i}: {s}");
        } else {
            r.created(&format!("new/m{k}.py:fresh_{i}"));
        }
    }
}

/// `n` gone and `n` came getters of one skeleton, under other names and paths: every
/// pair scores the floor.
fn getters(n: usize) -> (Sources, Sources) {
    let side = |prefix: &str, verb: &str| {
        (0..n.div_ceil(50))
            .map(|k| {
                let body: Vec<String> = (k * 50..((k + 1) * 50).min(n))
                    .map(|i| format!("def {verb}_{i}(self):\n    return self._{verb}{i}.value\n"))
                    .collect();
                (format!("{prefix}/g{k}.py"), body.join("\n"))
            })
            .collect::<Vec<_>>()
    };
    (side("old", "get"), side("new", "fetch"))
}

fn time(sources: (Sources, Sources)) -> (f64, Run) {
    let (seconds, _, r) = measure(sources);
    (seconds, r)
}

/// The matching of these sources, how long it took, and the work it did.
fn measure(sources: (Sources, Sources)) -> (f64, MatchWork, Run) {
    let (old, new) = sources;
    let old: Vec<(&str, &str)> = old.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let new: Vec<(&str, &str)> = new.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let (old, new) = (Files::of(&old), Files::of(&new));
    let (os, ns) = (old.side(true), new.side(false));
    let before = match_work_on_this_thread();
    let start = Instant::now();
    let m = match_commit(&os, &ns).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    let after = match_work_on_this_thread();
    let work = MatchWork {
        walks: after.walks - before.walks,
        shape_walks: after.shape_walks - before.shape_walks,
        probes: after.probes - before.probes,
        scored: after.scored - before.scored,
        kept: after.kept - before.kept,
        referenced: after.referenced - before.referenced,
    };
    (seconds, work, summarise(&old, &new, &os, &ns, &m))
}

/// The work at `n` and at `2n`: each at most `per` times its size, and doubling the
/// size at most a little more than doubles it.
fn grows_linearly(
    label: &str,
    at: impl Fn(usize) -> (Sources, Sources),
    n: usize,
    per: u64,
    of: impl Fn(&MatchWork) -> u64,
) {
    let (_, small, _) = measure(at(n));
    let (_, large, _) = measure(at(2 * n));
    let (a, b) = (of(&small), of(&large));
    eprintln!("{label}: {a} at {n}, {b} at {}", 2 * n);
    assert!(a <= per * n as u64, "{label}: {a} at {n}");
    assert!(b <= per * 2 * n as u64, "{label}: {b} at {}", 2 * n);
    assert!(b * 10 <= a * 22, "{label}: {a} at {n}, {b} at {}", 2 * n);
}

/// `n` unrelated functions that call their own name on another object, deleted, and
/// `n` others added.
fn self_delegating(n: usize) -> (Sources, Sources) {
    let mut old = String::new();
    let mut new = String::new();
    for i in 0..n {
        old.push_str(&format!(
            "def op_{i}(self, value, extra):\n    return self.inner.op_{i}(value, extra) + {i}\n\n"
        ));
        new.push_str(&format!(
            "def act_{i}(self, data, more):\n    return self.other.act_{i}(more, data) - {}\n\n",
            i * 7
        ));
    }
    (
        vec![("a.py".to_string(), old)],
        vec![("b.py".to_string(), new)],
    )
}

/// `n` files of a package moved and changed, each importing its own package.
fn package_importing_itself(n: usize) -> (Sources, Sources) {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for i in 0..n {
        old.push((
            format!("pkg/old/m{i}.py"),
            format!("from pkg.old import base\n\ndef f{i}(x):\n    return base.run(x, {i}) * 2 + 1\n\ndef g{i}(y):\n    return base.walk(y, {i}) - 3\n"),
        ));
        new.push((
            format!("pkg/new/n{i}.py"),
            format!("from pkg.new import base\n\ndef h{i}(x):\n    return base.jump(x, {i}) * 5 + 9\n\ndef k{i}(y):\n    return base.fly(y, {i}) - 30\n"),
        ));
    }
    (old, new)
}

/// `n` constants `A{i} = None` renamed `B{i}`, in one file or into another.
fn constants(n: usize, other_file: bool) -> (Sources, Sources) {
    let old: String = (0..n).map(|i| format!("A{i} = None\n")).collect();
    let new: String = (0..n).map(|i| format!("B{i} = None\n")).collect();
    let to = if other_file { "b.py" } else { "a.py" };
    (vec![("a.py".to_string(), old)], vec![(to.to_string(), new)])
}

/// An identical helper in each of `n` files, all moved.
fn helpers(n: usize) -> (Sources, Sources) {
    let helper = "def helper(items, limit):\n    return [x for x in items if x < limit]\n";
    let old = (0..n)
        .map(|i| (format!("a/c{i}.py"), format!("{helper}\nK{i} = {i}\n")))
        .collect();
    let new = (0..n)
        .map(|i| (format!("b/d{i}.py"), format!("{helper}\nJ{i} = {i}\n")))
        .collect();
    (old, new)
}

#[test]
fn self_delegating_functions_cost_a_few_walks_each() {
    grows_linearly("self-delegating walks", self_delegating, 150, 8, |w| {
        w.walks
    });
    grows_linearly(
        "self-delegating shape walks",
        self_delegating,
        150,
        4,
        |w| w.shape_walks,
    );
}

#[test]
fn a_package_importing_itself_costs_a_few_walks_per_definition() {
    // Three definitions a file.
    grows_linearly("package walks", package_importing_itself, 40, 3 * 8, |w| {
        w.walks
    });
}

#[test]
fn twenty_thousand_constants_renamed_look_at_few_candidates_each() {
    grows_linearly(
        "constants in place",
        |n| constants(n, false),
        10_000,
        40,
        |w| w.probes,
    );
    grows_linearly(
        "constants moved",
        |n| constants(n, true),
        10_000,
        40,
        |w| w.probes,
    );
    let (_, _, r) = measure(constants(20_000, false));
    r.continues("a.py:B19999", "a.py:A19999");
    let (_, _, r) = measure(constants(2_000, true));
    r.created("b.py:B0");
}

/// A file of `n` lines `a = 1` that gains `n` more: the new ones are created, and each
/// has every old one as a possible source of a copy.
fn appended_constants(n: usize) -> (Sources, Sources) {
    let lines = |k: usize| "a = 1\n".repeat(k);
    (
        vec![("a.py".to_string(), lines(n))],
        vec![("a.py".to_string(), lines(2 * n))],
    )
}

/// `n` identical functions under `n` names that stay, and `n` more copies under other
/// names in a new file: each copy has every old one as a possible source.
fn copied_functions(n: usize) -> (Sources, Sources) {
    let f = |name: String| {
        format!("def {name}(items, limit):\n    return [x for x in items if x < limit]\n\n")
    };
    let old: String = (0..n).map(|i| f(format!("keep_{i}"))).collect();
    let new: String = (0..n).map(|i| f(format!("copy_{i}"))).collect();
    (
        vec![("lib/a.py".to_string(), old.clone())],
        vec![
            ("lib/a.py".to_string(), format!("{old}\nEXTRA = 1\n")),
            ("lib/b.py".to_string(), new),
        ],
    )
}

/// `n` near-identical functions, moved to another file, renamed, and each edited by
/// one line: every old one resembles every new one, and each new one resembles its
/// own old self a little more (its own string).
fn near_identical(n: usize) -> (Sources, Sources) {
    let body = "    total = 0\n    count = 0\n    for item in items:\n        if item.weight > limit:\n            raise ValueError(item)\n        total += item.weight\n        count += 1\n    if count == 0:\n        return None\n    report = {'total': total, 'count': count}\n";
    let old: String = (0..n)
        .map(|i| format!("def f_{i}(items, limit):\n{body}    return report, \"k_{i}\"\n\n"))
        .collect();
    let new: String = (0..n)
        .map(|i| {
            format!(
                "def g_{i}(items, limit):\n{body}    log.info(\"done\")\n    return report, \"k_{i}\"\n\n"
            )
        })
        .collect();
    (
        vec![("a.py".to_string(), old)],
        vec![("b.py".to_string(), new)],
    )
}

#[test]
fn near_identical_definitions_keep_a_bounded_number_of_candidates_each() {
    let n = 250;
    let (_, small, r) = measure(near_identical(n));
    let (_, large, _) = measure(near_identical(2 * n));
    let (a, b) = (small.kept, large.kept);
    eprintln!("similar pairs kept: {a} at {n}, {b} at {}", 2 * n);
    // Of the `n * n` pairs, all at or above the threshold, twice 64 a definition at
    // most are kept: its own best, and those that keep it.
    assert!(a <= 128 * n as u64 && b <= 128 * 2 * n as u64, "{a}, {b}");
    assert!(b * 10 <= a * 22, "{a} at {n}, {b} at {}", 2 * n);
    // Each is still linked to its own old self, which is its best candidate.
    let first = r.guess("b.py:g_0", "a.py:f_0");
    assert!((0.55..1.0).contains(&first), "{first}");
    for i in 0..n {
        assert_eq!(
            r.guess(&format!("b.py:g_{i}"), &format!("a.py:f_{i}")),
            first
        );
    }
}

#[test]
fn a_copy_among_thousands_of_possible_sources_looks_at_few_of_them() {
    grows_linearly("appended constants", appended_constants, 2_000, 40, |w| {
        w.probes
    });
    grows_linearly("copied functions", copied_functions, 1_000, 40, |w| {
        w.probes
    });
    // The source is the first in candidate order: the same name if there is one, then
    // the same path, then the earliest.
    let (old, new) = appended_constants(50);
    let old: Vec<(&str, &str)> = old.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let new: Vec<(&str, &str)> = new.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let r = run(&old, &new);
    assert_eq!(
        r.origin("a.py:a#51"),
        &From::Created(Some("a.py:a".to_string()))
    );
    let (old, new) = copied_functions(50);
    let old: Vec<(&str, &str)> = old.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let new: Vec<(&str, &str)> = new.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let r = run(&old, &new);
    assert_eq!(
        r.origin("lib/b.py:copy_7"),
        &From::Created(Some("lib/a.py:keep_0".to_string()))
    );
}

#[test]
fn a_helper_in_each_of_thousands_of_moved_files_looks_at_few_candidates_each() {
    grows_linearly("helpers", helpers, 1_500, 60, |w| w.probes);
}

#[test]
fn thousands_of_one_skeleton_are_matched_quickly() {
    let n = 3000;
    let (_, work, r) = measure(getters(n));
    assert!(work.walks <= 8 * 2 * n as u64, "{work:?}");
    // All at the floor, in candidate order: the same leading path, then address order.
    let s = r.guess("new/g0.py:fetch_0", "old/g0.py:get_0");
    assert_eq!(s, 0.8);
    assert!(
        r.deleted.iter().all(|d| d.ends_with(':')),
        "{:?}",
        &r.deleted[..3]
    );
}

/// `n` gone and `n` came classes of three methods, one base, other names and paths:
/// half keep two methods and rewrite the third, half are unrelated.
fn classes(n: usize) -> (Sources, Sources) {
    let method = |c: &str, i: usize, m: usize| {
        format!("    def m{m}(self, a):\n        return self.{c}{i}_{m}(a) + {m}\n")
    };
    let side = |prefix: &str, f: &dyn Fn(usize) -> String| {
        (0..n.div_ceil(50))
            .map(|k| {
                let body: Vec<String> = (k * 50..((k + 1) * 50).min(n)).map(f).collect();
                (format!("{prefix}/c{k}.py"), body.join("\n"))
            })
            .collect::<Vec<_>>()
    };
    let old = side("old", &|i| {
        format!(
            "class Old{i}(Base):\n{}\n{}\n{}",
            method("o", i, 1),
            method("o", i, 2),
            method("o", i, 3)
        )
    });
    let new = side("new", &|i| {
        if i.is_multiple_of(2) {
            format!(
                "class New{i}(Base):\n{}\n{}\n    def m3(self):\n        raise ValueError({i})\n",
                method("o", i, 1),
                method("o", i, 2)
            )
        } else {
            // Unrelated: another skeleton, other text.
            let other = |m: usize| {
                format!(
                    "    def m{m}(self, path):\n        with open(path) as fh:\n            return fh.read().split()[{m}:{i}]\n"
                )
            };
            format!(
                "class New{i}(Base):\n{}\n{}\n{}",
                other(1),
                other(2),
                other(3)
            )
        }
    });
    (old, new)
}

#[test]
fn thousands_of_classes_are_matched_by_members_quickly() {
    let n = 2000;
    let (_, work, r) = measure(classes(n));
    assert!(work.walks <= 8 * 8 * n as u64, "{work:?}");
    for i in 0..n {
        let k = i / 50;
        if i.is_multiple_of(2) {
            let s = r.guess(
                &format!("new/c{k}.py:New{i}"),
                &format!("old/c{k}.py:Old{i}"),
            );
            assert_eq!(s, 2.0 / 3.0, "{i}");
        } else {
            r.created(&format!("new/c{k}.py:New{i}"));
        }
    }
}

/// Release timings (the same command).
#[test]
#[ignore]
fn class_timings() {
    for n in [1000, 2000, 4000] {
        let (seconds, _) = time(classes(n));
        println!("{n} classes of three methods: {seconds:.3} s");
    }
}

/// Release timings: `cargo test --release -p sorcerer-leyline-history --test matching -- --ignored --nocapture`.
#[test]
#[ignore]
fn reorganisation_timings() {
    for n in [1000, 3000, 6000] {
        let (seconds, _) = time_reorganisation(n);
        println!("{n} gone and {n} came: {seconds:.3} s");
        let (seconds, _) = time(getters(n));
        println!("{n} getters of one skeleton: {seconds:.3} s");
    }
}

// ---- references updated, identifier by identifier ----

/// `total` renamed `net_total` and `fmt` renamed `format_amount`, both unchanged
/// otherwise: two renames this commit records.
const RENAMED_TWO_OLD: &str = "def total(items):\n    s = 0\n    for i in items:\n        s += i.price\n    return s\n\n\ndef fmt(value):\n    text = str(value)\n    return text.rjust(12)\n";

fn renamed_two_new() -> String {
    RENAMED_TWO_OLD
        .replace("def total", "def net_total")
        .replace("def fmt", "def format_amount")
}

#[test]
fn an_unrelated_identifier_of_the_same_name_does_not_defeat_references_updated() {
    let caller = "def show(invoice):\n    print(fmt(invoice.total))\n";
    let r = run(
        &[("a.py", RENAMED_TWO_OLD), ("b.py", caller)],
        &[
            ("a.py", &renamed_two_new()),
            ("b.py", &caller.replace("fmt", "format_amount")),
        ],
    );
    r.continues("a.py:net_total", "a.py:total");
    r.continues("a.py:format_amount", "a.py:fmt");
    assert_eq!(r.names.get("total").map(String::as_str), Some("net_total"));
    assert_eq!(r.events("b.py:show"), [ReferencesUpdated]);
}

#[test]
fn a_renamed_reference_beside_a_real_identifier_change_is_identifiers_changed() {
    let caller = "def show(invoice):\n    print(fmt(invoice.amount))\n";
    let r = run(
        &[("a.py", RENAMED_TWO_OLD), ("b.py", caller)],
        &[
            ("a.py", &renamed_two_new()),
            (
                "b.py",
                &caller
                    .replace("fmt", "format_amount")
                    .replace("amount)", "price)"),
            ),
        ],
    );
    assert_eq!(r.events("b.py:show"), [IdentifiersChanged]);
    assert_eq!(
        r.renaming("b.py:show", IdentifiersChanged),
        [("amount".to_string(), "price".to_string())]
    );
}

// ---- members changed ----

const CLASS_ONE: &str = "class Ledger:\n    \"\"\"Entries.\"\"\"\n\n    def add(self, x):\n        self.items.append(x)\n        return len(self.items)\n";
const METHOD_TWO: &str =
    "\n    def total(self):\n        return sum(i.amount for i in self.items)\n";

#[test]
fn adding_a_method_is_members_changed_on_the_class() {
    let r = run(
        &[("a.py", CLASS_ONE)],
        &[("a.py", &format!("{CLASS_ONE}{METHOD_TWO}"))],
    );
    r.continues("a.py:Ledger", "a.py:Ledger");
    assert_eq!(r.events("a.py:Ledger"), [MembersChanged]);
    assert_eq!(r.events("a.py:Ledger.add"), []);
    r.created("a.py:Ledger.total");
    assert_eq!(r.events("a.py:"), []);
}

#[test]
fn removing_a_member_is_members_changed() {
    let r = run(
        &[("a.py", &format!("{CLASS_ONE}{METHOD_TWO}"))],
        &[("a.py", CLASS_ONE)],
    );
    assert_eq!(r.events("a.py:Ledger"), [MembersChanged]);
    assert!(r.is_deleted("a.py:Ledger.total"));
}

const MODULE_ONE: &str = "import os\n\n\ndef home():\n    return os.environ.get(\"HOME\", \"/\")\n";
const FUNCTION_TWO: &str = "\n\ndef user():\n    return os.environ.get(\"USER\", \"nobody\")\n";

#[test]
fn adding_a_function_is_members_changed_on_the_module() {
    let r = run(
        &[("a.py", MODULE_ONE)],
        &[("a.py", &format!("{MODULE_ONE}{FUNCTION_TWO}"))],
    );
    assert_eq!(r.events("a.py:"), [MembersChanged]);
    r.created("a.py:user");
}

#[test]
fn adding_a_function_and_an_import_is_body_changed_on_the_module() {
    let r = run(
        &[("a.py", MODULE_ONE)],
        &[("a.py", &format!("import sys\n{MODULE_ONE}{FUNCTION_TWO}"))],
    );
    assert_eq!(r.events("a.py:"), [BodyChanged]);
}

// ---- members changed: the members that came and went left out ----

const REGISTRY_OLD: &str = "import registry\ndef first(): return registry.lookup(\"first\") + 1\ndef second(): return registry.lookup(\"second\") + 2\nregistry.register(second)\ndef third(): return registry.lookup(\"third\") + 3\n";
/// `registry.register(second)` moved above `def second`.
const REGISTRY_NEW: &str = "import registry\ndef first(): return registry.lookup(\"first\") + 1\nregistry.register(second)\ndef second(): return registry.lookup(\"second\") + 2\ndef third(): return registry.lookup(\"third\") + 3\n";

#[test]
fn a_statement_moved_across_a_member_is_body_changed() {
    let r = run(&[("a.py", REGISTRY_OLD)], &[("a.py", REGISTRY_NEW)]);
    assert_eq!(r.events("a.py:"), [BodyChanged]);
    assert_eq!(r.events("a.py:second"), []);
}

#[test]
fn a_statement_moved_across_a_member_while_a_member_is_added_is_body_changed() {
    let new = format!("{REGISTRY_NEW}def fourth(): return registry.lookup(\"fourth\") + 4\n");
    let r = run(&[("a.py", REGISTRY_OLD)], &[("a.py", &new)]);
    r.created("a.py:fourth");
    assert_eq!(r.events("a.py:"), [BodyChanged]);
}

#[test]
fn a_class_attribute_moved_across_a_method_is_body_changed() {
    let get = "    def get(self, key):\n        return self.store[key]\n";
    let post = "    def post(self, key, value):\n        self.store[key] = value\n";
    let put = "    def put(self, key, value):\n        self.store.setdefault(key, value)\n";
    let wrap = "    get = cache(get)\n";
    // Moved from after `post` to before it; a member stands on each side either way.
    let old = format!("class Handler:\n{get}\n{post}\n{wrap}\n{put}");
    let new = format!("class Handler:\n{get}\n{wrap}\n{post}\n{put}");
    let (old, new) = (old.as_str(), new.as_str());
    let r = run(&[("a.py", old)], &[("a.py", new)]);
    assert_eq!(r.events("a.py:Handler"), [BodyChanged]);
    // With a method added as well.
    let added = format!("{new}\n    def delete(self, key):\n        del self.store[key]\n");
    let r = run(&[("a.py", old)], &[("a.py", &added)]);
    assert_eq!(r.events("a.py:Handler"), [BodyChanged]);
}

#[test]
fn adding_a_function_between_two_statements_is_members_changed() {
    let old = "import os\nprint(os.sep)\nprint(os.name)\n";
    let new = "import os\nprint(os.sep)\n\n\ndef home():\n    return os.environ.get(\"HOME\", \"/\")\n\n\nprint(os.name)\n";
    let r = run(&[("a.py", old)], &[("a.py", new)]);
    r.created("a.py:home");
    assert_eq!(r.events("a.py:"), [MembersChanged]);
}

#[test]
fn adding_a_constant_beside_others_is_members_changed() {
    let old = "import os\n\nHOME = os.environ.get(\"HOME\", \"/\")\nUSER = os.environ.get(\"USER\", \"nobody\")\n";
    let new = format!("{old}SHELL = os.environ.get(\"SHELL\", \"/bin/sh\")\n");
    let r = run(&[("a.py", old)], &[("a.py", &new)]);
    r.created("a.py:SHELL");
    assert_eq!(r.events("a.py:"), [MembersChanged]);
}

#[test]
fn a_member_that_moved_to_another_class_is_gone_from_this_one() {
    let method = "    def total(self):\n        result = 0\n        for entry in self.entries:\n            result += entry.amount\n        return result\n";
    let keep_a =
        "    def add(self, x):\n        self.entries.append(x)\n        return len(self.entries)\n";
    let keep_b = "    def clear(self):\n        self.entries = []\n        return None\n";
    let old = format!("class A:\n{keep_a}\n{method}\n\nclass B:\n{keep_b}");
    let new = format!("class A:\n{keep_a}\n\nclass B:\n{keep_b}\n{method}");
    let r = run(&[("a.py", &old)], &[("a.py", &new)]);
    r.continues("a.py:B.total", "a.py:A.total");
    assert_eq!(r.events("a.py:B.total"), [Moved]);
    assert_eq!(r.events("a.py:A"), [MembersChanged]);
    assert_eq!(r.events("a.py:B"), [MembersChanged]);
}

#[test]
fn a_moved_statement_with_a_renamed_reference_is_not_references_updated() {
    // `lookup` renamed `find` (its body unchanged), the moved statement calls it, and a
    // member is added, so the members that came and went are left out and compared.
    let lookup = "def lookup(key):\n    value = KEYS.get(key)\n    return value or key.lower()\n";
    let old = format!(
        "{lookup}def first(): return lookup(\"first\") + 1\ndef second(): return lookup(\"second\") + 2\nprint(lookup(second))\ndef third(): return 3\n"
    );
    let new = format!(
        "{}def first(): return find(\"first\") + 1\nprint(find(second))\ndef second(): return find(\"second\") + 2\ndef third(): return 3\ndef fourth(): return 4\n",
        lookup.replace("def lookup", "def find")
    );
    let r = run(&[("a.py", &old)], &[("a.py", &new)]);
    r.continues("a.py:find", "a.py:lookup");
    r.created("a.py:fourth");
    assert_eq!(r.events("a.py:first"), [ReferencesUpdated]);
    assert_eq!(r.events("a.py:"), [BodyChanged]);
}

#[test]
fn a_member_added_beside_a_renamed_reference_is_references_updated() {
    // The statement stays in place; its only change is the renamed call.
    let lookup = "def lookup(key):\n    value = KEYS.get(key)\n    return value or key.lower()\n";
    let old = format!("{lookup}print(lookup(\"x\"))\ndef third(): return 3\n");
    let new = format!(
        "{}print(find(\"x\"))\ndef third(): return 3\ndef fourth(): return 4\n",
        lookup.replace("def lookup", "def find")
    );
    let r = run(&[("a.py", &old)], &[("a.py", &new)]);
    r.continues("a.py:find", "a.py:lookup");
    r.created("a.py:fourth");
    assert_eq!(r.events("a.py:"), [ReferencesUpdated]);
}

#[test]
fn a_class_that_gained_a_member_and_changed_its_own_code_is_body_changed() {
    let old = "class Ledger(Base):\n    def add(self, x):\n        self.items.append(x)\n        return len(self.items)\n";
    let new = format!(
        "{}\n    def total(self):\n        return sum(i.amount for i in self.items)\n",
        old.replace("Ledger(Base)", "Ledger(Other)")
    );
    let r = run(&[("a.py", old)], &[("a.py", &new)]);
    assert_eq!(r.events("a.py:Ledger"), [BodyChanged]);
}

#[test]
fn a_guessed_given_module_pair_supplies_no_module_rename() {
    let x = "def x(v):\n    w = v + 1\n    return w * 2\n";
    let b = "from a.old import x\n\ndef use(v):\n    return x(v) * 2\n";
    let old = [("a/old.py", x), ("b.py", b)];
    let b2 = b.replace("a.old", "a.new");
    let new = [("a/new.py", x), ("b.py", b2.as_str())];
    let r = run_with(&old, &new, &[given((0, 0), (0, 0), Some(0.9))]);
    assert_eq!(r.guess("a/new.py:", "a/old.py:"), 0.9);
    assert!(r.modules.is_empty(), "{:?}", r.modules);
    assert_eq!(r.events("b.py:"), [IdentifiersChanged]);
    // The same pair, certain, supplies it.
    let r = run_with(&old, &new, &[given((0, 0), (0, 0), None)]);
    assert!(!r.modules.is_empty());
    assert_eq!(r.events("b.py:"), [ReferencesUpdated]);
}

// ---- uses of a moved module through its name ----

const UTIL: &str = "def helper(r):\n    value = r.strip()\n    return value.lower()\n";

#[test]
fn a_use_of_a_moved_module_through_its_dotted_name_is_references_updated() {
    let user = "import pkg.util\n\n\ndef run(r):\n    return pkg.util.helper(r)\n";
    let r = run(
        &[("pkg/util.py", UTIL), ("app.py", user)],
        &[
            ("pkg/tools.py", UTIL),
            ("app.py", &user.replace("pkg.util", "pkg.tools")),
        ],
    );
    r.continues("pkg/tools.py:", "pkg/util.py:");
    assert_eq!(r.events("app.py:"), [ReferencesUpdated]);
    assert_eq!(r.events("app.py:run"), [ReferencesUpdated]);
}

#[test]
fn a_use_of_a_moved_module_through_its_imported_name_is_references_updated() {
    let user = "from pkg import util\n\n\ndef run(r):\n    return util.helper(r)\n";
    let r = run(
        &[("pkg/util.py", UTIL), ("app.py", user)],
        &[
            ("pkg/tools.py", UTIL),
            ("app.py", &user.replace("util", "tools")),
        ],
    );
    r.continues("pkg/tools.py:", "pkg/util.py:");
    assert_eq!(r.events("app.py:run"), [ReferencesUpdated]);
}

#[test]
fn a_use_of_a_moved_module_beside_another_change_is_identifiers_changed() {
    let user = "from pkg import util\n\n\ndef run(r):\n    return util.helper(r)\n";
    let r = run(
        &[("pkg/util.py", UTIL), ("app.py", user)],
        &[
            ("pkg/tools.py", UTIL),
            (
                "app.py",
                &user.replace("util", "tools").replace("(r)", "(rec)"),
            ),
        ],
    );
    assert_eq!(r.events("app.py:run"), [IdentifiersChanged]);
    assert_eq!(
        r.renaming("app.py:run", IdentifiersChanged),
        [("r".to_string(), "rec".to_string())]
    );
}

#[test]
fn a_module_moved_between_packages_used_through_its_dotted_name_is_references_updated() {
    let user = "import a.util\n\n\ndef run(r):\n    return a.util.helper(r)\n";
    let r = run(
        &[("a/util.py", UTIL), ("app.py", user)],
        &[
            ("b/util.py", UTIL),
            ("app.py", &user.replace("a.util", "b.util")),
        ],
    );
    r.continues("b/util.py:", "a/util.py:");
    assert_eq!(r.events("app.py:run"), [ReferencesUpdated]);
}

// ---- the last pass: what the users of a name did ----

/// Read rows from a database. Renamed `load_table` below and rewritten: the two keep
/// their parameters and their last lines, too little for the similarity pass.
const FETCH_ROWS: &str = "def fetch_rows(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    cursor.close()\n    if limit:\n        rows = rows[:limit]\n    return rows\n";
const LOAD_TABLE: &str = "def load_table(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(table)\n    rows = []\n    for line in cursor:\n        if line:\n            rows.append(line.split(\",\"))\n    if limit:\n        rows = rows[:limit]\n    return rows\n";
/// Counts the lines of a table.
const COUNT_ROWS: &str = "def count_rows(conn, table):\n    total = 0\n    for line in open(table):\n        if line.strip():\n            total += 1\n    conn.log(total)\n    return total\n";
/// A body that shares nothing with `fetch_rows`.
const SEND_MAIL: &str = "def send_mail(host, to, text):\n    server = smtp.connect(host)\n    server.login(USER, PASSWORD)\n    server.send(to, text.encode(\"utf-8\"))\n    server.quit()\n";

/// A user of `callee`, named `name`.
fn user_of(name: &str, callee: &str) -> String {
    format!(
        "def {name}(conn):\n    rows = {callee}(conn, \"orders\", 10)\n    print(len(rows), \"rows\")\n    return rows\n"
    )
}

/// The definitions given, then the users given, as one file.
fn file_of(defs: &[&str], users: &[String]) -> String {
    let mut all: Vec<&str> = defs.to_vec();
    all.extend(users.iter().map(String::as_str));
    all.join("\n\n")
}

#[test]
fn renamed_and_rewritten_with_its_user_updated_is_a_guess() {
    let r = run(
        &[(
            "a.py",
            &file_of(&[FETCH_ROWS], &[user_of("report", "fetch_rows")]),
        )],
        &[(
            "a.py",
            &file_of(&[LOAD_TABLE], &[user_of("report", "load_table")]),
        )],
    );
    let g = r.guess("a.py:load_table", "a.py:fetch_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    assert_eq!(r.events("a.py:load_table"), [Renamed, BodyChanged]);
    // The guess explains nothing: the user is not `references_updated`, and no rename
    // is recorded.
    r.continues("a.py:report", "a.py:report");
    assert_ne!(r.events("a.py:report"), [ReferencesUpdated]);
    assert_eq!(r.events("a.py:report"), [IdentifiersChanged]);
    assert_eq!(
        r.renaming("a.py:report", IdentifiersChanged),
        [("fetch_rows".to_string(), "load_table".to_string())]
    );
    assert!(r.names.is_empty(), "{:?}", r.names);
    assert!(r.deleted.is_empty(), "{:?}", r.deleted);
}

#[test]
fn the_same_pair_without_a_user_is_not_linked() {
    let r = run(&[("a.py", FETCH_ROWS)], &[("a.py", LOAD_TABLE)]);
    r.created("a.py:load_table");
    assert!(r.is_deleted("a.py:fetch_rows"));
}

#[test]
fn under_the_floor_it_is_not_linked_whatever_the_votes() {
    let users = |callee: &str| {
        ["report", "summary", "export"]
            .map(|name| user_of(name, callee))
            .to_vec()
    };
    let r = run(
        &[("a.py", &file_of(&[FETCH_ROWS], &users("fetch_rows")))],
        &[("a.py", &file_of(&[SEND_MAIL], &users("send_mail")))],
    );
    r.created("a.py:send_mail");
    assert!(r.is_deleted("a.py:fetch_rows"));
    assert_eq!(r.events("a.py:report"), [IdentifiersChanged]);
}

/// Two other ways to write `load_table`: nearer `fetch_rows` than `count_rows`, and
/// the other way round. Each scores at least the floor against both.
const LOAD_BY_CURSOR: &str = "def load_table(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    total = 0\n    for line in rows:\n        if line.strip():\n            total += 1\n    return total\n";
const LOAD_BY_COUNT: &str = "def load_table(conn, table, limit):\n    total = 0\n    for line in open(table):\n        total += 1\n    conn.log(total)\n    if limit:\n        rows = rows[:limit]\n    return rows\n";

#[test]
fn a_split_vote_is_decided_by_score() {
    // The user dropped two gone names and gained one new one: half a vote to each
    // pair. The likelier old definition is linked and the other deleted.
    let user = |callees: &[&str]| {
        let calls: Vec<String> = callees
            .iter()
            .map(|c| format!("{c}(conn, \"orders\", 10)"))
            .collect();
        format!("def report(conn):\n    return [{}]\n", calls.join(", "))
    };
    let old = file_of(
        &[FETCH_ROWS, COUNT_ROWS],
        &[user(&["fetch_rows", "count_rows"])],
    );
    let r = run(
        &[("a.py", &old)],
        &[(
            "a.py",
            &file_of(&[LOAD_BY_CURSOR], &[user(&["load_table"])]),
        )],
    );
    let g = r.guess("a.py:load_table", "a.py:fetch_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    assert!(r.is_deleted("a.py:count_rows"));
    assert!(!r.is_deleted("a.py:fetch_rows"));
    // A new body nearer `count_rows` turns the answer round.
    let r = run(
        &[("a.py", &old)],
        &[("a.py", &file_of(&[LOAD_BY_COUNT], &[user(&["load_table"])]))],
    );
    let g = r.guess("a.py:load_table", "a.py:count_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    assert!(r.is_deleted("a.py:fetch_rows"));
}

/// A class `name` that keeps a `close` method and has a method `method`, whose body
/// is the old or the new way of making a semaphore.
fn semaphore_class(name: &str, method: &str, new: bool) -> String {
    let field = name.to_lowercase();
    let body = if new {
        format!(
            "        if self._semaphore is None:\n            self._semaphore = asyncio.Semaphore(limit)\n            self._{field}_limit = limit\n        self._{field}_waiters.append(self._semaphore)\n        return self._semaphore\n"
        )
    } else {
        format!(
            "        if self._semaphore is None:\n            self._semaphore = threading.Semaphore(limit)\n            self._{field}_count = limit\n        return self._semaphore\n"
        )
    };
    format!(
        "class {name}:\n    def close(self):\n        self.closed = True\n        self.items.clear()\n        self.log(\"closed\", \"{name}\")\n\n    def {method}(self, limit):\n{body}"
    )
}

#[test]
fn four_classes_renaming_one_method_pair_by_place() {
    let classes = ["Reader", "Writer", "Pool", "Queue"];
    let side = |method: &str, new: bool| {
        let mut parts: Vec<String> = classes
            .iter()
            .map(|c| semaphore_class(c, method, new))
            .collect();
        parts.push(format!(
            "def open_all(a, b, c, d):\n    return [a.{method}(1), b.{method}(2), c.{method}(3), d.{method}(4)]\n"
        ));
        parts.join("\n\n")
    };
    let r = run(
        &[("a.py", &side("get_semaphore", false))],
        &[("a.py", &side("create_semaphore", true))],
    );
    for c in classes {
        r.continues(&format!("a.py:{c}"), &format!("a.py:{c}"));
        let g = r.guess(
            &format!("a.py:{c}.create_semaphore"),
            &format!("a.py:{c}.get_semaphore"),
        );
        assert!((0.25..0.55).contains(&g), "{c}: {g}");
        assert_eq!(
            r.events(&format!("a.py:{c}.create_semaphore")),
            [Renamed, BodyChanged]
        );
    }
    assert!(r.deleted.is_empty(), "{:?}", r.deleted);
}

/// A tiny exception class named `name` with base `base`, and a function that raises
/// it.
fn tiny_class(name: &str, base: &str) -> String {
    format!("class {name}({base}):\n    \"\"\"The body cannot be sent again.\"\"\"\n")
}

fn raiser(name: &str, also: &str) -> String {
    format!(
        "def send(request, body):\n    if not body.seekable():\n        raise {name}(request.url)\n{also}    return request.send(body)\n"
    )
}

#[test]
fn an_unscored_pair_is_never_linked() {
    // A tiny class renamed, its base changed, and its one user updated: the names have a
    // whole vote and the classes are in the same place, but pass 3 has nothing to
    // compare, so the pair is one deletion and one creation (design 14).
    let old = format!(
        "__all__ = [\"RedirectBodyUnavailable\", \"send\"]\n\n{}\n\n{}",
        tiny_class("RedirectBodyUnavailable", "RedirectError"),
        raiser("RedirectBodyUnavailable", "")
    );
    let new = format!(
        "__all__ = [\"RequestBodyUnavailable\", \"send\"]\n\n{}\n\n{}",
        tiny_class("RequestBodyUnavailable", "StreamError"),
        raiser("RequestBodyUnavailable", "")
    );
    let (_, work, r) = measure((
        vec![("a.py".to_string(), old)],
        vec![("a.py".to_string(), new)],
    ));
    r.created("a.py:RequestBodyUnavailable");
    assert!(r.is_deleted("a.py:RedirectBodyUnavailable"));
    assert_eq!(work.referenced, 0);
}

#[test]
fn a_tiny_definition_is_not_linked_elsewhere() {
    let old = format!(
        "{}\n\n{}",
        tiny_class("RedirectBodyUnavailable", "RedirectError"),
        raiser("RedirectBodyUnavailable", "")
    );
    let new = format!(
        "from b import RequestBodyUnavailable\n\n{}",
        raiser("RequestBodyUnavailable", "")
    );
    let r = run(
        &[("a.py", &old)],
        &[
            ("a.py", &new),
            ("b.py", &tiny_class("RequestBodyUnavailable", "StreamError")),
        ],
    );
    r.continues("a.py:send", "a.py:send");
    r.created("b.py:");
    r.created("b.py:RequestBodyUnavailable");
    assert!(r.is_deleted("a.py:RedirectBodyUnavailable"));
}

#[test]
fn moved_renamed_and_rewritten_links_when_each_name_has_one_definition() {
    let r = run(
        &[(
            "a.py",
            &file_of(&[FETCH_ROWS], &[user_of("report", "fetch_rows")]),
        )],
        &[
            (
                "a.py",
                &format!(
                    "from b import load_table\n\n\n{}",
                    user_of("report", "load_table")
                ),
            ),
            ("b.py", LOAD_TABLE),
        ],
    );
    let g = r.guess("b.py:load_table", "a.py:fetch_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    assert_eq!(r.events("b.py:load_table"), [Moved, Renamed, BodyChanged]);
    r.created("b.py:");
    assert!(r.deleted.is_empty(), "{:?}", r.deleted);
}

#[test]
fn a_class_linked_here_makes_its_methods_same_place() {
    // `Shop` becomes `Store`, keeping `__init__` and `reset` and rewriting `size`; its `fetch`
    // becomes `load`, a scored pair that pass 3 does not link. An unrelated `Legacy`,
    // deleted, also has a `fetch`, so `fetch` is not the only definition of its name
    // and `load` is never linked "elsewhere": only the same-place rule can link it, and
    // `Store` is `load`'s place only once this pass has linked the class, at the depth
    // above. One user names the class, the other the method.
    let indent = |s: &str| s.lines().map(|l| format!("    {l}\n")).collect::<String>();
    let fetch = indent(&FETCH_ROWS.replace(
        "fetch_rows(conn, table, limit)",
        "fetch(self, conn, table, limit)",
    ));
    let load = indent(&LOAD_TABLE.replace(
        "load_table(conn, table, limit)",
        "load(self, conn, table, limit)",
    ));
    let class = |name: &str, size: &str, method: &str| {
        format!(
            "class {name}:\n    def __init__(self, conn):\n        self.conn = conn\n        self.cache = {{}}\n        self.hits = 0\n\n    def reset(self):\n        self.cache.clear()\n        self.hits = 0\n        self.misses = 0\n\n    def size(self):\n{size}\n{method}"
        )
    };
    let users = |name: &str, method: &str| {
        format!(
            "def make(conn):\n    return {name}(conn)\n\n\ndef use(shop):\n    return shop.{method}(None, \"orders\", 10)\n"
        )
    };
    let legacy = "class Legacy:\n    def fetch(self, mail):\n        server = smtp.connect(mail.host)\n        server.login(USER, PASSWORD)\n        server.send(mail.to, mail.text.encode(\"utf-8\"))\n        server.quit()\n";
    let old_size = "        return len(self.cache) + self.hits\n";
    let new_size = "        total = 0\n        for key in self.cache:\n            total += 1\n        return total\n";
    let old = format!(
        "{}\n\n{legacy}\n\n{}",
        class("Shop", old_size, &fetch),
        users("Shop", "fetch")
    );
    let new = format!(
        "{}\n\n{}",
        class("Store", new_size, &load),
        users("Store", "load")
    );
    let (_, work, r) = measure((
        vec![("a.py".to_string(), old)],
        vec![("a.py".to_string(), new)],
    ));
    let class_guess = r.guess("a.py:Store", "a.py:Shop");
    assert!((0.25..0.5).contains(&class_guess), "{class_guess}");
    r.continues("a.py:Store.__init__", "a.py:Shop.__init__");
    // `size` is carried by the class link, at its score.
    assert_eq!(r.guess("a.py:Store.size", "a.py:Shop.size"), class_guess);
    // `load` is scored, so linked at its own score, in the same place the class made.
    let g = r.guess("a.py:Store.load", "a.py:Shop.fetch");
    assert!((0.25..0.55).contains(&g), "{g}");
    assert!(r.is_deleted("a.py:Legacy"));
    assert!(r.is_deleted("a.py:Legacy.fetch"));
    // Two links made, the class and `load`; the member carried is not counted.
    assert_eq!(work.referenced, 2);
}

#[test]
fn two_of_one_name_in_one_place_take_source_order() {
    // `load_table` is defined twice in one file. The first, in source order, is the
    // candidate, though the second is nearer; the second is not linked elsewhere.
    let r = run(
        &[(
            "a.py",
            &file_of(&[FETCH_ROWS], &[user_of("report", "fetch_rows")]),
        )],
        &[(
            "a.py",
            &file_of(
                &[LOAD_TABLE, LOAD_BY_CURSOR],
                &[user_of("report", "load_table")],
            ),
        )],
    );
    let g = r.guess("a.py:load_table", "a.py:fetch_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    r.created("a.py:load_table#2");
    assert!(r.deleted.is_empty(), "{:?}", r.deleted);
}

#[test]
fn given_pairs_are_respected_and_guessed_ones_are_no_witness() {
    // Definitions 1 and 2 of each side: `fetch_rows` or `load_table`, and `report`.
    let old = file_of(&[FETCH_ROWS], &[user_of("report", "fetch_rows")]);
    let new = file_of(&[LOAD_TABLE], &[user_of("report", "load_table")]);
    // The only user given as a certain pair is a witness.
    let r = run_with(
        &[("a.py", &old)],
        &[("a.py", &new)],
        &[given((0, 2), (0, 2), None)],
    );
    let g = r.guess("a.py:load_table", "a.py:fetch_rows");
    assert!((0.25..0.55).contains(&g), "{g}");
    // Given as a guess, it is no witness.
    let r = run_with(
        &[("a.py", &old)],
        &[("a.py", &new)],
        &[given((0, 2), (0, 2), Some(0.9))],
    );
    assert_eq!(r.guess("a.py:report", "a.py:report"), 0.9);
    r.created("a.py:load_table");
    assert!(r.is_deleted("a.py:fetch_rows"));
    // An end a given pair holds is not taken: `fetch_rows` is given to `archive`.
    let archive = "def archive(path):\n    with open(path, \"a\") as fh:\n        fh.write(\"done\")\n    return path\n";
    let new = file_of(&[archive, LOAD_TABLE], &[user_of("report", "load_table")]);
    let r = run_with(
        &[("a.py", &old)],
        &[("a.py", &new)],
        &[given((0, 1), (0, 1), Some(0.4))],
    );
    assert_eq!(r.guess("a.py:archive", "a.py:fetch_rows"), 0.4);
    r.created("a.py:load_table");
    r.continues("a.py:report", "a.py:report");
}

#[test]
fn a_function_is_never_linked_to_a_class() {
    // The class body is the function's, so the pair scores well above the floor: only
    // the kinds keep them apart.
    let class = "class LoadTable:\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    cursor.close()\n    if limit:\n        rows = rows[:limit]\n";
    let r = run(
        &[(
            "a.py",
            &file_of(&[FETCH_ROWS], &[user_of("report", "fetch_rows")]),
        )],
        &[(
            "a.py",
            &file_of(&[class], &[user_of("report", "LoadTable")]),
        )],
    );
    r.created("a.py:LoadTable");
    assert!(r.is_deleted("a.py:fetch_rows"));
}

#[test]
fn the_last_pass_takes_nothing_another_pass_linked() {
    // `process` becomes `handle`, linked by the similarity pass. A user that stopped
    // calling `prepare`, gone, and now calls `handle` votes for `prepare -> handle`.
    let handle = TWENTY
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    let prepare = "def prepare(items, limit):\n    chosen = sorted(items, key=len)\n    while len(chosen) > limit:\n        chosen.pop()\n    log(chosen)\n    return chosen\n";
    let caller = |callee: &str| format!("def run_all(items):\n    return {callee}(items, 10)\n");
    let alone = run(&[("a.py", TWENTY)], &[("a.py", &handle)]);
    let score = alone.guess("a.py:handle", "a.py:process");
    let r = run(
        &[("a.py", &file_of(&[TWENTY, prepare], &[caller("prepare")]))],
        &[("a.py", &file_of(&[&handle], &[caller("handle")]))],
    );
    assert_eq!(r.guess("a.py:handle", "a.py:process"), score);
    assert!((0.55..1.0).contains(&score), "{score}");
    assert!(r.is_deleted("a.py:prepare"));
}

/// `n` classes, each keeping a `close` and renaming `get_value` to `make_value` with a
/// new body, and one user each that calls it.
fn renamed_methods(n: usize) -> (Sources, Sources) {
    let side = |prefix: &str, new: bool| {
        (0..n.div_ceil(50))
            .map(|k| {
                let body: Vec<String> = (k * 50..((k + 1) * 50).min(n))
                    .map(|i| {
                        let (method, body) = if new {
                            (
                                "make_value",
                                format!(
                                    "        if key in self.cache:\n            return self.cache[key]\n        self.misses.append(key)\n        return self.store.read(key) or {i}\n"
                                ),
                            )
                        } else {
                            (
                                "get_value",
                                format!(
                                    "        if key in self.cache:\n            return self.cache[key]\n        return {i}\n"
                                ),
                            )
                        };
                        format!(
                            "class C{i}:\n    def close(self):\n        self.closed = {i}\n        self.items.clear()\n\n    def {method}(self, key):\n{body}\n\ndef use_{i}(c):\n    return c.{method}(\"k{i}\")\n"
                        )
                    })
                    .collect();
                (format!("{prefix}/m{k}.py"), body.join("\n\n"))
            })
            .collect::<Vec<_>>()
    };
    (side("p", false), side("p", true))
}

#[test]
fn thousands_renamed_at_once_stay_linear() {
    let (_, work, r) = measure(renamed_methods(120));
    assert_eq!(work.referenced, 120);
    for i in 0..120 {
        let at = format!("p/m{}.py:C{i}", i / 50);
        r.guess(&format!("{at}.make_value"), &format!("{at}.get_value"));
    }
    for n in [500, 1000] {
        grows_linearly("renamed methods", renamed_methods, n, 8, |w| {
            w.walks + w.scored + w.probes
        });
    }
}
