//! One parse of a Python file, asked several questions: hashes under renames, the
//! identifier table, and module names.

use std::path::Path;

use montjoie_lang::{
    Budget, Hash, Idents, Language, ParsedFile, Renames, analyze, module_names, normalized_text,
    parse_file,
};

fn py() -> &'static Language {
    montjoie_lang::by_name("python").unwrap()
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
    p.shape_under(index_of(&p, name), renames).unwrap()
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
                    p.normalized_text(i, idents),
                    normalized_text(py(), src, i, idents),
                    "{path} #{i} {idents:?}"
                );
            }
        }
        let past = p.defs().defs.len();
        assert_eq!(p.normalized_text(past, Idents::Keep), None);
        assert_eq!(p.shape_under(past, &Renames::default()), None);
        assert_eq!(p.identifiers(past), None);
        assert_eq!(p.shingles(past), None);
    }
}

#[test]
fn shape_under_no_renames_is_the_shape() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for (i, d) in p.defs().defs.iter().enumerate() {
            assert_eq!(
                p.shape_under(i, &Renames::default()),
                Some(d.shape),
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
    let text = p.normalized_text(i, Idents::Keep).unwrap();
    assert!(text.contains("(string_content =\"fact\")"), "{text}");
    assert!(text.contains("(interpolation ~\"{fact=}\")"), "{text}");
    assert!(text.contains("\"def\" $self"), "{text}");
    // Nothing in this definition is an identifier leaf outside a source node, so the
    // renames change nothing.
    assert_eq!(p.shape_under(i, &renames), Some(p.defs().defs[i].shape));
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
    assert_eq!(p.identifiers(i).unwrap(), ["a", "b"]);
}

#[test]
fn module_names_drop_leading_directories_and_init() {
    assert_eq!(module_names(py(), "src/a/b.py"), ["src.a.b", "a.b", "b"]);
    assert_eq!(module_names(py(), "a/__init__.py"), ["a"]);
    assert_eq!(module_names(py(), "b.py"), ["b"]);
}

#[test]
fn shingles_cover_the_items_size_counts() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for (i, d) in p.defs().defs.iter().enumerate() {
            let expected = (d.size as usize).saturating_sub(2).max(1);
            assert_eq!(p.shingles(i).unwrap().len(), expected, "{path} {}", d.name);
        }
    }
}

#[test]
fn identifiers_number_every_identifier_once() {
    for (path, src) in corpus() {
        let p = parse_file(py(), &src, Budget::unlimited()).unwrap();
        for i in 0..p.defs().defs.len() {
            let ids = p.identifiers(i).unwrap();
            let skeleton = p.normalized_text(i, Idents::Indexed).unwrap();
            let n = ids.len();
            assert!(n == 0 || skeleton.contains(&format!("${n}")), "{path} #{i}");
            assert!(!skeleton.contains(&format!("${}", n + 1)), "{path} #{i}");
        }
    }
}

#[test]
fn a_spent_budget_gives_no_answers() {
    let src = "def f():\n    return 1\n";
    let p = parse_file(py(), src.as_bytes(), Budget::seconds(0.2)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(p.normalized_text(1, Idents::Keep), None);
    assert_eq!(p.shape_under(1, &Renames::default()), None);
    assert_eq!(p.identifiers(1), None);
    assert_eq!(p.shingles(1), None);
    // What was computed within the budget stays.
    assert_eq!(p.defs().defs.len(), 2);
}

#[test]
fn a_name_rename_reaches_a_dotted_name_when_no_module_rename_applies() {
    let renames = names(&[("old", "new")]);
    assert_eq!(
        shape_under("import pkg.old\n", "", &renames),
        shape("import pkg.new\n", "")
    );
}
