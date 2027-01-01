//! A Python definition's identifier leaves, and the walk the `meaning` hash is made
//! from.

use std::ops::Range;

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{
    Budget, Idents, ImportShape, ImportStatement, ParsedFile, Ready, Written, for_test, parse_file,
};

fn py() -> &'static Ready {
    testing::ready("python")
}

fn parsed(src: &str) -> ParsedFile<'_> {
    parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap()
}

fn index_of(p: &ParsedFile, name: &str) -> usize {
    p.defs()
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
}

/// The text of each of definition `index`'s names, in order.
fn texts(src: &str, p: &ParsedFile, index: usize, binds: &[String]) -> Vec<String> {
    p.names(index, binds)
        .unwrap()
        .unwrap()
        .iter()
        .map(|n| src[n.range.clone()].to_string())
        .collect()
}

/// The byte range of the `n`th (from 0) occurrence of `needle` in `src`.
fn nth(src: &str, needle: &str, n: usize) -> Range<usize> {
    let start = src
        .match_indices(needle)
        .nth(n)
        .unwrap_or_else(|| panic!("no occurrence {n} of {needle:?}"))
        .0;
    start..start + needle.len()
}

fn shape_text(src: &str, index: usize) -> String {
    parsed(src)
        .normalized_text(index, Idents::Keep)
        .unwrap()
        .unwrap()
}

#[test]
fn names_are_the_leaves_in_source_order() {
    let src = "def f(a):\n    return g(a) + h.k\n";
    let p = parsed(src);
    assert_eq!(texts(src, &p, 1, &[]), ["a", "g", "a", "h", "k"]);
    let names = p.names(1, &[]).unwrap().unwrap();
    assert!(names.iter().all(|n| n.written && !n.binds));
    assert!(names.iter().all(|n| n.range != nth(src, "f", 1)));
    assert_eq!(p.names(2, &[]), Ok(None));
}

#[test]
fn a_nested_definition_keeps_its_own_names() {
    let src = "class C(B):\n    def m(self):\n        return self.x\n";
    let p = parsed(src);
    let (c, m) = (index_of(&p, "C"), index_of(&p, "C.m"));
    assert_eq!(texts(src, &p, c, &[]), ["B"]);
    assert_eq!(texts(src, &p, m, &[]), ["self", "self", "x"]);
}

#[test]
fn a_decorator_belongs_to_its_definition() {
    let src = "@deco\ndef f(): pass\n";
    let p = parsed(src);
    let f = index_of(&p, "f");
    assert!(texts(src, &p, f, &[]).contains(&"deco".to_string()));
    assert!(!texts(src, &p, 0, &[]).contains(&"deco".to_string()));
}

#[test]
fn a_leaf_in_a_source_node_is_not_written() {
    let src = "def f(x):\n    return f'{x=}'\n";
    let p = parsed(src);
    let names = p.names(1, &[]).unwrap().unwrap();
    let written: Vec<(Range<usize>, bool)> =
        names.iter().map(|n| (n.range.clone(), n.written)).collect();
    assert_eq!(
        written,
        [(nth(src, "x", 0), true), (nth(src, "x", 1), false)]
    );
}

#[test]
fn binds_marks_import_leaves() {
    let src = "from a import b as c\nimport d\nx = b\n";
    let p = parsed(src);
    let binds = [
        "import_statement".to_string(),
        "import_from_statement".to_string(),
    ];
    let mut all = Vec::new();
    for index in 0..p.defs().defs.len() {
        all.extend(p.names(index, &binds).unwrap().unwrap());
    }
    let binding = |range: Range<usize>| {
        all.iter()
            .find(|n| n.range == range)
            .unwrap_or_else(|| panic!("no name at {range:?}"))
            .binds
    };
    for leaf in ["a", "c", "d"] {
        assert!(binding(nth(src, leaf, 0)), "{leaf}");
    }
    assert!(binding(nth(src, "b", 0)));
    assert!(!binding(nth(src, "b", 1)));
}

#[test]
fn own_name_ranges_and_owner_of() {
    let src = "def f(): pass\n";
    let p = parsed(src);
    assert_eq!(p.own_name_ranges(1), Some(vec![nth(src, "f", 1)]));
    assert_eq!(p.own_name_ranges(0), Some(vec![]));
    assert_eq!(p.own_name_ranges(2), None);

    let src = "class C:\n    print(1)\n    def m(self):\n        return 2\nprint(3)\n";
    let p = parsed(src);
    let (c, m) = (index_of(&p, "C"), index_of(&p, "C.m"));
    assert_eq!(p.owner_of(nth(src, "2", 0).start), Some(m));
    assert_eq!(p.owner_of(nth(src, "1", 0).start), Some(c));
    assert_eq!(p.owner_of(nth(src, "3", 0).start), Some(0));

    let src = "x = 1\n@deco\ndef f(): pass\n";
    let p = parsed(src);
    assert_eq!(
        p.owner_of(nth(src, "deco", 0).start),
        Some(index_of(&p, "f"))
    );
}

/// For every definition of `p`, `write` is called with exactly the ranges of the
/// written names, once each, and the `meaning` text under `Keep` is the `shape` text
/// with every member's hole left out: the `shape` text itself for a definition without
/// members, and the text `with_members` gives, by definition index, for one with.
fn assert_write_is_the_written_names(p: &ParsedFile, with_members: &[(usize, &str)]) {
    for index in 0..p.defs().defs.len() {
        let mut calls = Vec::new();
        let meaning = p
            .meaning_text(index, &[], &mut |range| {
                calls.push(range);
                Written::Keep
            })
            .unwrap()
            .unwrap();
        let shape = p.normalized_text(index, Idents::Keep).unwrap().unwrap();
        match with_members.iter().find(|(i, _)| *i == index) {
            Some((_, expected)) => {
                assert!(shape.contains("$hole"), "definition {index}: {shape}");
                assert_eq!(meaning, *expected, "definition {index}");
            }
            None => assert_eq!(meaning, shape, "definition {index}"),
        }
        let written: Vec<Range<usize>> = p
            .names(index, &[])
            .unwrap()
            .unwrap()
            .into_iter()
            .filter(|n| n.written)
            .map(|n| n.range)
            .collect();
        calls.sort_by_key(|r| (r.start, r.end));
        assert_eq!(calls, written, "definition {index}");
    }
}

/// A language on the Python grammar that finds classes and functions, with this
/// `keep_name` and these rules.
fn synthetic(keep_name: &str, rules: &str) -> Ready {
    let config = format!(
        r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = []
keep_name = {keep_name}
{rules}"#
    );
    let tags = "(class_definition name: (identifier) @name) @definition.class\n\
                (function_definition name: (identifier) @name) @definition.function\n";
    for_test("synthetic", testing::ready("python"), &config, tags)
}

#[test]
fn under_keep_name_the_own_name_is_a_written_name() {
    let lang = synthetic(r#"["function"]"#, "");
    let src = "def f(a):\n    return f(a)\n";
    let p = parse_file(&lang, src.as_bytes(), Budget::unlimited()).unwrap();
    let names = p.names(1, &[]).unwrap().unwrap();
    let own = nth(src, "f", 1);
    assert!(names.iter().any(|n| n.range == own && n.written));
    assert_eq!(p.own_name_ranges(1), Some(vec![own]));
    assert_write_is_the_written_names(&p, &[(0, "(module)")]);
}

#[test]
fn a_haskell_instance_keeps_its_name_and_the_contract_holds() {
    let hs = testing::ready("haskell");
    let src = "module M where\n\nclass Priced a where\n  price :: a -> Int\n\n\
               instance Priced Till where\n  price = drawer\n";
    let p = parse_file(hs, src.as_bytes(), Budget::unlimited()).unwrap();
    let instance = p
        .defs()
        .defs
        .iter()
        .position(|d| d.kind == "instance")
        .unwrap();
    let names: Vec<Range<usize>> = p
        .names(instance, &[])
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|n| n.range)
        .collect();
    let own = p.own_name_ranges(instance).unwrap();
    assert!(!own.is_empty());
    for range in &own {
        assert!(names.contains(range), "{range:?} not in {names:?}");
    }
    let class = p
        .defs()
        .defs
        .iter()
        .position(|d| d.kind == "class")
        .unwrap();
    assert_write_is_the_written_names(
        &p,
        &[
            (
                0,
                r#"(haskell (header "module" (module (module_id ="M")) "where"))"#,
            ),
            (
                class,
                r#"(class "class" $self (type_params (variable ="a")))"#,
            ),
            (
                instance,
                r#"(instance "instance" (name ="Priced") (type_patterns (name ="Till")))"#,
            ),
        ],
    );
}

#[test]
fn sort_keys_are_the_shape_keys_under_every_write() {
    let lang = synthetic(
        "[]",
        "[[rules]]\nkind = \"sort_children\"\nnode = \"list\"\nchildren = [\"identifier\"]\n",
    );
    let src = "def f():\n    return [b, a, c]\n";
    let p = parse_file(&lang, src.as_bytes(), Budget::unlimited()).unwrap();
    let (a, b, c) = (nth(src, "a", 0), nth(src, "b", 0), nth(src, "c", 0));
    let shape = p.normalized_text(1, Idents::Keep).unwrap().unwrap();
    let at = |text: &str, needles: [&str; 3]| -> Vec<usize> {
        needles
            .iter()
            .map(|n| text.find(n).unwrap_or_else(|| panic!("no {n} in {text}")))
            .collect()
    };
    let increasing = |v: Vec<usize>| v.windows(2).all(|w| w[0] < w[1]);
    assert!(
        increasing(at(&shape, ["=\"a\"", "=\"b\"", "=\"c\""])),
        "{shape}"
    );
    // Spellings that would sort the other way: a -> z, b -> y, c -> x.
    let spelled = |range: &Range<usize>| {
        if *range == a {
            "z"
        } else if *range == b {
            "y"
        } else {
            "x"
        }
        .to_string()
    };
    for mode in ["keep", "as", "mark"] {
        let mut calls = Vec::new();
        let text = p
            .meaning_text(1, &[], &mut |range| {
                let new = spelled(&range);
                calls.push(range);
                match mode {
                    "keep" => Written::Keep,
                    "as" => Written::As(new),
                    _ => Written::Mark(new),
                }
            })
            .unwrap()
            .unwrap();
        assert_eq!(calls, [a.clone(), b.clone(), c.clone()], "{mode}");
        let order = match mode {
            "keep" => at(&text, ["=\"a\"", "=\"b\"", "=\"c\""]),
            "as" => at(&text, ["=\"z\"", "=\"y\"", "=\"x\""]),
            _ => at(&text, ["@\"z\"", "@\"y\"", "@\"x\""]),
        };
        assert!(increasing(order), "{mode}: {text}");
    }
}

#[test]
fn meaning_text_with_keep_is_the_shape_text() {
    let src = "import os\n\nclass C(B):\n    @deco\n    def m(self, a=f'{x=}'):\n        return os.path.join(self.x, a)\n";
    // The module and the class: their members' holes are left out, and the class's
    // block, which held only its member, with them.
    assert_write_is_the_written_names(
        &parsed(src),
        &[
            (
                0,
                r#"(module (import_statement "import" (dotted_name (identifier ="os"))))"#,
            ),
            (
                1,
                r#"(class_definition "class" $self (argument_list (identifier ="B")) ":")"#,
            ),
        ],
    );
    // Haskell, whose `keep_name` holds `instance`.
    let hs = testing::ready("haskell");
    let src = "module M where\n\nimport Data.List (sort)\n\nclass Priced a where\n  price :: a -> Int\n\n\
               instance Priced Till where\n  price = drawer\n\nring :: Int -> Int\nring p = sort p\n";
    let p = parse_file(hs, src.as_bytes(), Budget::unlimited()).unwrap();
    let kind = |k: &str| p.defs().defs.iter().position(|d| d.kind == k).unwrap();
    assert_write_is_the_written_names(
        &p,
        &[
            (
                0,
                "(haskell (header \"module\" (module (module_id =\"M\")) \"where\") (imports \
                 (import \"import\" (module (module_id =\"Data\") \".\" (module_id =\"List\")) \
                 (import_list \"(\" (import_name (variable =\"sort\")) \")\"))))",
            ),
            (
                kind("class"),
                r#"(class "class" $self (type_params (variable ="a")))"#,
            ),
            (
                kind("instance"),
                r#"(instance "instance" (name ="Priced") (type_patterns (name ="Till")))"#,
            ),
        ],
    );
}

#[test]
fn as_and_mark_cannot_collide() {
    let src = "def f():\n    return y\n";
    let p = parsed(src);
    let y = nth(src, "y", 0);
    let write = |written: Written| {
        let y = y.clone();
        let mut written = Some(written);
        p.meaning_text(1, &[], &mut |range| {
            if range == y {
                written.take().unwrap()
            } else {
                Written::Keep
            }
        })
        .unwrap()
        .unwrap()
    };
    let spelled_x = shape_text("def f():\n    return x\n", 1);
    assert_eq!(write(Written::As("x".to_string())), spelled_x);
    let marked = write(Written::Mark("x".to_string()));
    assert!(marked.contains("(identifier @\"x\")"), "{marked}");
    assert_ne!(marked, spelled_x);
    assert_ne!(marked, shape_text(src, 1));
    for string in [
        "def f():\n    return '@\"x\"'\n",
        "def f():\n    return \"(identifier @\\\"x\\\")\"\n",
    ] {
        assert_ne!(marked, shape_text(string, 1), "{string}");
    }
}

#[test]
fn meaning_hash_separates_version_and_trailer() {
    let src = "def f(a):\n    return g(a)\n";
    let p = parsed(src);
    let hash = |version: u32, trailer: &[&str]| {
        let trailer: Vec<String> = trailer.iter().map(|s| s.to_string()).collect();
        p.meaning_hash(1, version, &[], &mut |_| Written::Keep, &trailer)
            .unwrap()
            .unwrap()
    };
    assert_eq!(hash(1, &[]), hash(1, &[]));
    assert_ne!(hash(1, &[]), hash(2, &[]));
    let trailers = [
        hash(1, &[]),
        hash(1, &["a"]),
        hash(1, &["a", ""]),
        hash(1, &["", "a"]),
    ];
    for i in 0..trailers.len() {
        for j in 0..i {
            assert_ne!(trailers[i], trailers[j], "trailers {i} and {j}");
        }
    }
    // Not the `shape` hash, whose header differs.
    assert_ne!(hash(1, &[]), p.defs().defs[1].shape);
    assert_eq!(
        p.meaning_hash(2, 1, &[], &mut |_| Written::Keep, &[]),
        Ok(None)
    );
}

#[test]
fn deps_toml_is_registered_for_python_only() {
    assert!(py().language().deps_toml().is_some());
    assert_eq!(
        sorcerer_leyline_lang::by_name("haskell")
            .unwrap()
            .deps_toml(),
        None
    );
}

/// A container's `meaning` covers its shell alone: a member gained, or the members in
/// another order, change no `meaning` text, and a change to the shell does.
#[test]
fn a_containers_meaning_text_leaves_out_its_members() {
    let meaning = |src: &str| {
        let p = parsed(src);
        let class = index_of(&p, "C");
        p.meaning_text(class, &[], &mut |_| Written::Keep)
            .unwrap()
            .unwrap()
    };
    let one = "class C(B):\n    x = 1\n\n    def m(self):\n        return 1\n";
    let two = "class C(B):\n    x = 1\n\n    def m(self):\n        return 1\n\n    \
               def n(self):\n        return 2\n";
    let swapped = "class C(B):\n    x = 1\n\n    def n(self):\n        return 2\n\n    \
                   def m(self):\n        return 1\n";
    assert_eq!(meaning(one), meaning(two));
    assert_eq!(meaning(one), meaning(swapped));
    assert_ne!(meaning(one), meaning(&one.replace("x = 1", "x = 2")));
    // The `shape` text still counts them.
    let shape = |src: &str| {
        let p = parsed(src);
        p.normalized_text(index_of(&p, "C"), Idents::Keep)
            .unwrap()
            .unwrap()
    };
    assert_ne!(shape(one), shape(two));
}

/// The kinds of the nodes that bind names, as the Python data file states them.
fn import_kinds() -> Vec<String> {
    [
        "import_statement",
        "import_from_statement",
        "future_import_statement",
    ]
    .map(String::from)
    .to_vec()
}

/// The `meaning` text under `binds` of the definition named `name` of `src`, the module
/// when `name` is empty.
fn meaning_under(src: &str, name: &str, binds: &[String]) -> String {
    let p = parsed(src);
    let index = if name.is_empty() {
        0
    } else {
        index_of(&p, name)
    };
    p.meaning_text(index, binds, &mut |_| Written::Keep)
        .unwrap()
        .unwrap()
}

/// An import binds a name; it is not a use (8.4, 8.5): no import statement reaches the
/// `meaning` text, wherever it is.
#[test]
fn imports_are_left_out_of_the_meaning_text() {
    let binds = import_kinds();
    let meaning = |src: &str, name: &str| meaning_under(src, name, &binds);
    let body = "print(1)\n\n\ndef f():\n    return 2\n";
    let with = |line: &str| format!("{line}\n{body}");
    let module = meaning(body, "");
    assert!(module.contains("print"), "{module}");
    for line in [
        "import os",
        "from a import f",
        "from a import *",
        "from b import g as f",
        "from __future__ import annotations",
        "import os\nfrom a import f, g",
    ] {
        assert_eq!(meaning(&with(line), ""), module, "{line}");
    }
    // In a function, an import whose name it does not use.
    let g = "def g():\n    return 1\n";
    let g_import = "def g():\n    import json\n    return 1\n";
    assert_eq!(meaning(g_import, "g"), meaning(g, "g"));
    // In a class body.
    let c = "class C:\n    print(1)\n";
    let c_import = "class C:\n    from a import b\n    print(1)\n";
    assert_eq!(meaning(c_import, "C"), meaning(c, "C"));
    // A module of imports only is as an empty one: its outermost node alone, which is
    // always written.
    let only = meaning("import os\nfrom a import b\n", "");
    assert_eq!(only, meaning("", ""));
    assert_eq!(only, "(module)");
    // With `binds` empty the text is what it was: the `shape` text with the holes left
    // out.
    let src = with("import os");
    let kept = meaning_under(&src, "", &[]);
    assert!(kept.contains("import_statement"), "{kept}");
    assert_eq!(kept, shape_text(&src, 0).replace(" $hole", ""));
    assert_ne!(meaning(&src, ""), kept);
}

/// Under `binds`, `write` is called with exactly the ranges of the names whose
/// `written` is true and whose `binds` is false, once each.
#[test]
fn write_is_called_for_written_names_outside_binds() {
    let binds = import_kinds();
    let src = "import os\nfrom a import b as c\n\n\nclass C(c):\n    from d import e\n    \
               x = e\n\n    def m(self, a=f'{os=}'):\n        import json\n        \
               return json.dumps(os.sep, a)\n";
    let p = parsed(src);
    let mut binding = 0;
    for index in 0..p.defs().defs.len() {
        let mut calls = Vec::new();
        p.meaning_text(index, &binds, &mut |range| {
            calls.push(range);
            Written::Keep
        })
        .unwrap()
        .unwrap();
        let names = p.names(index, &binds).unwrap().unwrap();
        binding += names.iter().filter(|n| n.binds).count();
        let expected: Vec<Range<usize>> = names
            .into_iter()
            .filter(|n| n.written && !n.binds)
            .map(|n| n.range)
            .collect();
        calls.sort_by_key(|r| (r.start, r.end));
        assert_eq!(calls, expected, "definition {index}");
        let mut hashed = Vec::new();
        p.meaning_hash(
            index,
            1,
            &binds,
            &mut |range| {
                hashed.push(range);
                Written::Keep
            },
            &[],
        )
        .unwrap()
        .unwrap();
        hashed.sort_by_key(|r| (r.start, r.end));
        assert_eq!(hashed, expected, "definition {index}");
    }
    // os, a, b, c; d, e; json.
    assert_eq!(binding, 7);
}

/// The texts of each alias group of `src` under `kinds`.
fn alias_texts(src: &str, kinds: &[String]) -> Vec<Vec<String>> {
    parsed(src)
        .alias_groups(kinds)
        .unwrap()
        .iter()
        .map(|g| g.iter().map(|r| src[r.clone()].to_string()).collect())
        .collect()
}

#[test]
fn alias_groups_are_the_names_of_each_as_clause() {
    let alias = vec!["aliased_import".to_string()];
    let src = "from a import f as g, h\nimport numpy as np\nimport os\n";
    assert_eq!(alias_texts(src, &alias), [["f", "g"], ["numpy", "np"]]);
    assert!(alias_texts(src, &[]).is_empty());
    let local = "def run():\n    from a import f as g\n    return g()\n";
    assert_eq!(alias_texts(local, &alias), [["f", "g"]]);
    let dotted = "import a.b as c\n";
    assert_eq!(alias_texts(dotted, &alias), [["a", "b", "c"]]);
}

#[test]
fn import_statements_lists_each_import_once() {
    let src = "import os\nfrom a import f as g, h\nfrom b import *\n\ndef run():\n    import json\n    return json\n\ntry:\n    from c import k\nexcept ImportError:\n    pass\n";
    let p = parsed(src);
    let statements = p.import_statements(shape()).unwrap();
    let ranges: Vec<&str> = statements.iter().map(|s| &src[s.range.clone()]).collect();
    assert_eq!(
        ranges,
        [
            "import os",
            "from a import f as g, h",
            "from b import *",
            "import json",
            "from c import k"
        ]
    );
    let stars: Vec<bool> = statements.iter().map(|s| s.star).collect();
    assert_eq!(stars, [false, false, true, false, false]);
    let names: Vec<Vec<&str>> = statements
        .iter()
        .map(|s| s.names.iter().map(|r| &src[r.clone()]).collect())
        .collect();
    assert_eq!(
        names,
        [
            vec!["os"],
            vec!["a", "f", "g", "h"],
            vec!["b"],
            vec!["json"],
            vec!["c", "k"]
        ]
    );
    let run = index_of(&p, "run");
    let owners: Vec<usize> = statements.iter().map(|s| s.owner).collect();
    assert_eq!(owners, [0, 0, 0, run, 0]);
    let no_binds = ImportShape {
        binds: &[],
        ..shape()
    };
    assert!(p.import_statements(no_binds).unwrap().is_empty());
    // With `star` empty, no statement is a star import.
    let no_star = ImportShape {
        star: &[],
        ..shape()
    };
    let none = p.import_statements(no_star).unwrap();
    assert_eq!(none.len(), 5);
    assert!(none.iter().all(|s| !s.star));
}

#[test]
fn an_import_in_a_class_body_is_the_class_s() {
    let binds = vec!["import_from_statement".to_string()];
    let src = "from a import f

class K:
    from b import g

    def m(self):
        from c import h
";
    let p = parsed(src);
    let only_from = ImportShape {
        binds: &binds,
        ..shape()
    };
    let statements = p.import_statements(only_from).unwrap();
    let owners: Vec<usize> = statements.iter().map(|s| s.owner).collect();
    assert_eq!(owners, [0, index_of(&p, "K"), index_of(&p, "K.m")]);
}

/// Where the parts of an import statement are, as the Python data file states them.
/// The lists live for the test binary.
fn shape() -> ImportShape<'static> {
    use std::sync::OnceLock;
    static LISTS: OnceLock<[Vec<String>; 4]> = OnceLock::new();
    let [binds, star, alias, level] = LISTS.get_or_init(|| {
        let list = |kinds: &[&str]| kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        [
            list(&[
                "import_statement",
                "import_from_statement",
                "future_import_statement",
            ]),
            list(&["wildcard_import"]),
            list(&["aliased_import"]),
            list(&["import_prefix"]),
        ]
    });
    ImportShape {
        binds,
        star,
        alias,
        level,
        separator: ".",
        module_field: "module_name",
        name_field: "name",
    }
}

/// What an import statement says, as text: its level, the names of its module, and
/// for each imported name the names of its path, its alias and the whole clause.
type Said<'s> = (
    usize,
    Vec<&'s str>,
    Vec<(Vec<&'s str>, Option<&'s str>, &'s str)>,
);

fn said<'s>(src: &'s str, statement: &ImportStatement) -> Said<'s> {
    let text = |r: &Range<usize>| &src[r.clone()];
    (
        statement.level,
        statement.module.iter().map(text).collect(),
        statement
            .imported
            .iter()
            .map(|i| {
                (
                    i.path.iter().map(text).collect(),
                    i.alias.as_ref().map(text),
                    text(&i.range),
                )
            })
            .collect(),
    )
}

/// The one import statement of `src`.
fn the_statement(src: &str) -> ImportStatement {
    let statements = parsed(src).import_statements(shape()).unwrap();
    assert_eq!(statements.len(), 1, "{src:?}");
    statements.into_iter().next().unwrap()
}

#[test]
fn an_import_statement_says_its_level_module_and_names() {
    type Name<'s> = (Vec<&'s str>, Option<&'s str>, &'s str);
    let plain = |path: &[&'static str], clause: &'static str| -> Name<'static> {
        (path.to_vec(), None, clause)
    };
    let cases: [(&str, Said<'static>, bool); 9] = [
        ("import os", (0, vec![], vec![plain(&["os"], "os")]), false),
        (
            "import a.b.c",
            (0, vec![], vec![plain(&["a", "b", "c"], "a.b.c")]),
            false,
        ),
        (
            "import a.b as c",
            (0, vec![], vec![(vec!["a", "b"], Some("c"), "a.b as c")]),
            false,
        ),
        (
            "from a.b import f, g as h",
            (
                0,
                vec!["a", "b"],
                vec![plain(&["f"], "f"), (vec!["g"], Some("h"), "g as h")],
            ),
            false,
        ),
        (
            "from . import x",
            (1, vec![], vec![plain(&["x"], "x")]),
            false,
        ),
        (
            "from .kit import tool",
            (1, vec!["kit"], vec![plain(&["tool"], "tool")]),
            false,
        ),
        (
            "from ..base import alpha",
            (2, vec!["base"], vec![plain(&["alpha"], "alpha")]),
            false,
        ),
        (
            "from ... import y as z",
            (3, vec![], vec![(vec!["y"], Some("z"), "y as z")]),
            false,
        ),
        ("from .a import *", (1, vec!["a"], vec![]), true),
    ];
    for (src, expected, star) in cases {
        let src = format!("{src}\n");
        let statement = the_statement(&src);
        assert_eq!(said(&src, &statement), expected, "{src:?}");
        assert_eq!(statement.star, star, "{src:?}");
    }
    // The grammar gives a future import no module field: `__future__` is a keyword of
    // the statement, not a name.
    let src = "from __future__ import annotations\n";
    let statement = the_statement(src);
    assert_eq!(
        said(src, &statement),
        (0, vec![], vec![plain(&["annotations"], "annotations")])
    );
    assert!(!statement.star);
}

#[test]
fn an_import_over_several_lines_is_the_same() {
    let cases = [
        (
            "from .kit import (\n    tool,  # one\n    other as o,\n)\n",
            "from .kit import tool, other as o\n",
        ),
        ("from . \\\n    import x\n", "from . import x\n"),
    ];
    for (several, one) in cases {
        let expected = said(one, &the_statement(one));
        assert_eq!(
            said(several, &the_statement(several)),
            expected,
            "{several:?}"
        );
    }
    let one = "from .kit import tool, other as o\n";
    assert_eq!(
        said(one, &the_statement(one)),
        (
            1,
            vec!["kit"],
            vec![
                (vec!["tool"], None, "tool"),
                (vec!["other"], Some("o"), "other as o")
            ]
        )
    );
}

#[test]
fn bare_name_drops_the_underscores_and_the_ordinal() {
    for own in ["check", "_check", "__check", "_check#2"] {
        assert_eq!(
            sorcerer_leyline_lang::bare_name(py().language(), own),
            "check",
            "{own}"
        );
    }
    assert_eq!(
        sorcerer_leyline_lang::bare_name(py().language(), "__init__"),
        "init__"
    );
    assert_eq!(sorcerer_leyline_lang::bare_name(py().language(), "_"), "_");
    assert_eq!(
        sorcerer_leyline_lang::bare_name(py().language(), "__"),
        "__"
    );
    assert_eq!(
        sorcerer_leyline_lang::bare_name(py().language(), "a_b"),
        "a_b"
    );
}
