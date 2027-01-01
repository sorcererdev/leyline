//! One parse of a Python file, asked several questions: hashes under renames, the
//! identifier table, and module names.

use std::path::Path;

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{
    Budget, Hash, Idents, ParsedFile, Ready, Renames, analyze, module_names,
    node_finding_steps_on_this_thread, normalized_text, parse_file,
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

fn shape(src: &str, name: &str) -> Hash {
    let p = parsed(src);
    p.defs().defs[index_of(&p, name)].shape
}

fn names(pairs: &[(&str, &str)]) -> Renames {
    Renames {
        names: pairs
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        modules: Vec::new(),
    }
}

fn modules(pairs: &[(&str, &str)]) -> Renames {
    Renames {
        names: Default::default(),
        modules: pairs
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    }
}

fn shape_under(src: &str, name: &str, renames: &Renames) -> Hash {
    let p = parsed(src);
    p.shape_under(index_of(&p, name), renames).unwrap().unwrap()
}

fn corpus() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/python");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "py"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| (p.display().to_string(), std::fs::read(&p).unwrap()))
        .collect()
}

#[test]
fn parse_file_agrees_with_analyze() {
    let files = corpus();
    assert_eq!(files.len(), 8, "the corpus has 8 files");
    for (path, src) in &files {
        let p = parse_file(py(), src, Budget::unlimited()).unwrap();
        assert_eq!(p.defs(), &analyze(py(), src), "{path}");
        for i in 0..p.defs().defs.len() {
            for idents in [Idents::Keep, Idents::Indexed] {
                assert_eq!(
                    p.normalized_text(i, idents).unwrap(),
                    normalized_text(py(), src, i, idents),
                    "{path} #{i} {idents:?}"
                );
            }
        }
        let past = p.defs().defs.len();
        assert_eq!(p.normalized_text(past, Idents::Keep), Ok(None));
        assert_eq!(p.shape_under(past, &Renames::default()), Ok(None));
        assert_eq!(p.identifiers(past), Ok(None));
        assert_eq!(p.shingles(past), Ok(None));
    }
}

#[test]
fn shape_under_no_renames_is_the_shape() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for (i, d) in p.defs().defs.iter().enumerate() {
            assert_eq!(
                p.shape_under(i, &Renames::default()),
                Ok(Some(d.shape)),
                "{path} {}",
                d.name
            );
        }
    }
}

#[test]
fn a_renamed_callee_is_explained() {
    let old = "def f():\n    return fact(3)\n";
    let new = "def f():\n    return factorial(3)\n";
    let renames = names(&[("fact", "factorial")]);
    assert_eq!(shape_under(old, "f", &renames), shape(new, "f"));
    assert_ne!(shape(old, "f"), shape(new, "f"));
}

#[test]
fn a_renamed_recursive_function_is_explained() {
    let old = "def fact(n):\n    return n * fact(n - 1)\n";
    let new = "def factorial(n):\n    return n * factorial(n - 1)\n";
    let renames = names(&[("fact", "factorial")]);
    assert_eq!(shape_under(old, "fact", &renames), shape(new, "factorial"));
    assert_ne!(shape(old, "fact"), shape(new, "factorial"));
}

#[test]
fn renames_do_not_touch_the_own_name_strings_or_source_nodes() {
    let src = "def fact():\n    return 'fact', f'{fact=}'\n";
    let p = parsed(src);
    let i = index_of(&p, "fact");
    let renames = names(&[("fact", "g")]);
    let text = p.normalized_text(i, Idents::Keep).unwrap().unwrap();
    assert!(text.contains("(string_content =\"fact\")"), "{text}");
    assert!(text.contains("(interpolation ~\"{fact=}\")"), "{text}");
    assert!(text.contains("\"def\" $self"), "{text}");
    // Nothing in this definition is an identifier leaf outside a source node, so the
    // renames change nothing.
    assert_eq!(p.shape_under(i, &renames), Ok(Some(p.defs().defs[i].shape)));
    // Where the name is an identifier, it is renamed.
    let src = "def fact():\n    return 'fact', f'{fact=}', fact\n";
    let renamed = "def fact():\n    return 'fact', f'{fact=}', g\n";
    assert_eq!(shape_under(src, "fact", &renames), shape(renamed, "fact"));
}

#[test]
fn a_module_rename_rewrites_imports() {
    let old = "from pkg.old import x\nimport pkg.old.sub\n";
    let new = "from pkg.new import x\nimport pkg.new.sub\n";
    let renames = modules(&[("pkg.old", "pkg.new")]);
    assert_eq!(shape_under(old, "", &renames), shape(new, ""));
    assert_ne!(shape(old, ""), shape(new, ""));
    // A name that only starts with the same characters is another module.
    let older = "import pkg.older\n";
    assert_eq!(shape_under(older, "", &renames), shape(older, ""));
}

#[test]
fn a_module_rename_can_change_the_number_of_components() {
    let renames = modules(&[("a.b.c", "x")]);
    assert_eq!(
        shape_under("import a.b.c.d\n", "", &renames),
        shape("import x.d\n", "")
    );
    let renames = modules(&[("x", "a.b.c")]);
    assert_eq!(
        shape_under("import x.d\n", "", &renames),
        shape("import a.b.c.d\n", "")
    );
}

#[test]
fn identifiers_are_in_skeleton_order() {
    let p = parsed("def add(a, b):\n    return b + a\n");
    let i = index_of(&p, "add");
    assert_eq!(p.identifiers(i).unwrap().unwrap(), ["a", "b"]);
}

#[test]
fn module_names_drop_leading_directories_and_init() {
    assert_eq!(
        module_names(py().language(), "src/a/b.py"),
        ["src.a.b", "a.b", "b"]
    );
    assert_eq!(module_names(py().language(), "a/__init__.py"), ["a"]);
    assert_eq!(module_names(py().language(), "b.py"), ["b"]);
}

#[test]
fn shingles_cover_the_items_size_counts() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for (i, d) in p.defs().defs.iter().enumerate() {
            let expected = (d.size as usize).saturating_sub(2).max(1);
            assert_eq!(
                p.shingles(i).unwrap().unwrap().len(),
                expected,
                "{path} {}",
                d.name
            );
        }
    }
}

#[test]
fn identifiers_number_every_identifier_once() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for i in 0..p.defs().defs.len() {
            let ids = p.identifiers(i).unwrap().unwrap();
            let skeleton = p.normalized_text(i, Idents::Indexed).unwrap().unwrap();
            let n = ids.len();
            assert!(n == 0 || skeleton.contains(&format!("${n}")), "{path} #{i}");
            assert!(!skeleton.contains(&format!("${}", n + 1)), "{path} #{i}");
        }
    }
}

#[test]
fn answers_do_not_depend_on_when_they_are_asked() {
    // Parsed under a budget of 50 ms, then asked again and again for longer than that:
    // each question has its own 50 ms, so every one is answered.
    let src = "def f(a, b):\n    return g(a) + b\n";
    let lang = py();
    let budget = std::time::Duration::from_millis(50);
    let start = std::time::Instant::now();
    let p = parse_file(lang, src.as_bytes(), Budget::seconds(budget.as_secs_f64())).unwrap();
    let shape = p.defs().defs[1].shape;
    let mut asked = 0;
    while start.elapsed() < 3 * budget || asked < 100 {
        assert_eq!(p.shape_under(1, &Renames::default()), Ok(Some(shape)));
        assert!(matches!(p.normalized_text(1, Idents::Keep), Ok(Some(_))));
        assert_eq!(p.identifiers(1).unwrap().unwrap(), ["a", "b", "g"]);
        assert!(matches!(p.shingles(1), Ok(Some(_))));
        asked += 1;
    }
    assert!(
        start.elapsed() > budget,
        "the questions outlasted the parse deadline"
    );
}

#[test]
fn a_name_rename_reaches_a_dotted_name_when_no_module_rename_applies() {
    let renames = names(&[("old", "new")]);
    assert_eq!(
        shape_under("import pkg.old\n", "", &renames),
        shape("import pkg.new\n", "")
    );
}

#[test]
fn asking_about_every_definition_of_a_large_file_scales() {
    let n = 20_000;
    let src: String = (0..n)
        .map(|k| format!("def f{k}(): return {k}\n"))
        .collect();
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    assert_eq!(p.defs().defs.len(), n + 1);
    let renames = names(&[("x", "y")]);
    // Work, not time: the nodes looked at to find each definition's nodes again in
    // the tree. Three questions a definition, each a few steps from the root, however
    // many definitions the file has.
    let before = node_finding_steps_on_this_thread();
    for i in 0..=n {
        assert!(matches!(p.shape_under(i, &renames), Ok(Some(_))));
        assert!(matches!(p.identifiers(i), Ok(Some(_))));
        assert!(matches!(p.shingles(i), Ok(Some(_))));
    }
    let steps = node_finding_steps_on_this_thread() - before;
    eprintln!("{steps} steps to find the nodes of {n} definitions, three times each");
    assert!(
        steps <= 3 * 8 * (n as u64 + 1),
        "{steps} steps to find the nodes of {n} definitions"
    );
}

// ---- shape_without ----

fn without(src: &str, name: &str, members: &[&str], renames: &Renames) -> Hash {
    let p = parsed(src);
    let idx: Vec<usize> = members.iter().map(|m| index_of(&p, m)).collect();
    p.shape_without(index_of(&p, name), &idx, renames)
        .unwrap()
        .unwrap()
}

#[test]
fn shape_without_nothing_is_the_shape() {
    let src = "import os\n\nX = 1\n\n@wrap\ndef f(a):\n    return a + X\n\nclass C:\n    def m(self):\n        return f(1)\n";
    let p = parsed(src);
    for i in 0..p.defs().defs.len() {
        for r in [Renames::default(), names(&[("f", "g"), ("os", "sys")])] {
            assert_eq!(
                p.shape_without(i, &[], &r).unwrap(),
                p.shape_under(i, &r).unwrap(),
                "definition {i}"
            );
        }
    }
    assert_eq!(p.shape_without(99, &[], &Renames::default()), Ok(None));
}

#[test]
fn shape_without_a_member_equals_the_shape_before_it_was_added() {
    let none = Renames::default();
    // Beside others.
    let before = "import os\n\n\ndef a():\n    return 1\n";
    let after = "import os\n\n\ndef a():\n    return 1\n\n\ndef b():\n    return 2\n";
    assert_eq!(without(after, "", &["b"], &none), shape(before, ""));
    // Between two statements, where none stood.
    let before = "print(1)\nprint(2)\n";
    let after = "print(1)\n\ndef f():\n    return 0\n\nprint(2)\n";
    assert_eq!(without(after, "", &["f"], &none), shape(before, ""));
    // In a class.
    let before = "class A:\n    X = 1\n\n    def a(self):\n        return 1\n";
    let after = "class A:\n    X = 1\n\n    def a(self):\n        return 1\n\n    def b(self):\n        return 2\n";
    assert_eq!(without(after, "A", &["A.b"], &none), shape(before, "A"));
}

#[test]
fn shape_without_sees_a_statement_moved_across_a_member_when_both_runs_stay() {
    let none = Renames::default();
    let old = "import registry\ndef first(): return registry.lookup(\"first\") + 1\ndef second(): return registry.lookup(\"second\") + 2\nregistry.register(second)\ndef third(): return registry.lookup(\"third\") + 3\n";
    let new = "import registry\ndef first(): return registry.lookup(\"first\") + 1\nregistry.register(second)\ndef second(): return registry.lookup(\"second\") + 2\ndef third(): return registry.lookup(\"third\") + 3\n";
    assert_ne!(without(old, "", &[], &none), without(new, "", &[], &none));
    // With a member added beside, left out on its side: still unequal.
    let added = format!("{new}def fourth(): return 4\n");
    assert_ne!(
        without(old, "", &[], &none),
        without(&added, "", &["fourth"], &none)
    );
}

#[test]
fn shape_without_drops_a_statement_that_only_wrapped_the_member() {
    let none = Renames::default();
    let before = "A = 1\nB = 2\n";
    let after = "A = 1\nB = 2\nC = 3\n";
    assert_eq!(without(after, "", &["C"], &none), shape(before, ""));
}

#[test]
fn shape_without_keeps_an_emptied_container_different_from_a_filled_one() {
    let none = Renames::default();
    let methods = "class A:\n    def a(self):\n        return 1\n";
    let filled = "class A:\n    pass\n";
    assert_ne!(without(methods, "A", &["A.a"], &none), shape(filled, "A"));
    let doc = "class A:\n    \"\"\"Doc.\"\"\"\n";
    assert_ne!(without(methods, "A", &["A.a"], &none), shape(doc, "A"));
    // Against the same class with a real statement in its body.
    let statement = "class A:\n    print(1)\n";
    assert_ne!(
        without(methods, "A", &["A.a"], &none),
        shape(statement, "A")
    );
    // Against a different class header, emptied the same way.
    let based = "class A(Base):\n    def a(self):\n        return 1\n";
    assert_ne!(
        without(methods, "A", &["A.a"], &none),
        without(based, "A", &["A.a"], &none)
    );
}

/// `def f(): return 1`, then `run(1 + 1 + ... + 1)` with `terms` terms (a left-deep
/// chain), then `def g(): return 2`.
fn deep_chain(terms: usize) -> String {
    let chain = vec!["1"; terms].join(" + ");
    format!("def f(): return 1\nrun({chain})\ndef g(): return 2\n")
}

#[test]
fn shape_without_is_linear_in_nesting_depth() {
    let held = |terms: usize| -> (u64, usize) {
        let src = deep_chain(terms);
        let p = parsed(&src);
        let g = index_of(&p, "g");
        let before = sorcerer_leyline_lang::held_bytes_on_this_thread();
        assert!(matches!(
            p.shape_without(0, &[g], &Renames::default()),
            Ok(Some(_))
        ));
        let text = p.normalized_text(0, Idents::Keep).unwrap().unwrap();
        (
            sorcerer_leyline_lang::held_bytes_on_this_thread() - before,
            text.len(),
        )
    };
    let (small, small_len) = held(2_000);
    let (large, large_len) = held(4_000);
    // What is held back grows with the text, not with the text times its depth.
    assert!(
        small <= 4 * small_len as u64,
        "{small} bytes held for {small_len}"
    );
    assert!(
        large <= 4 * large_len as u64,
        "{large} bytes held for {large_len}"
    );
    assert!(large <= 3 * small, "{small} then {large}");
}

/// The reviewer's case end to end at 40,000 terms, for timing: run with `--ignored`.
#[test]
#[ignore = "timing; run with --ignored --nocapture"]
fn shape_without_of_a_deep_chain_timing() {
    for terms in [5_000, 10_000, 20_000, 40_000] {
        let src = deep_chain(terms);
        let p = parse_file(py(), src.as_bytes(), Budget::seconds(10.0)).unwrap();
        let g = index_of(&p, "g");
        let start = std::time::Instant::now();
        p.shape_without(0, &[g], &Renames::default()).unwrap();
        println!("{terms} terms: {:.3} s", start.elapsed().as_secs_f64());
    }
}
