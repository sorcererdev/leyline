//! A Python definition's identifier leaves, and the walk the `meaning` hash is made
//! from.

use std::ops::Range;

use montjoie_lang::{Budget, Idents, Language, ParsedFile, Written, parse_file};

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
}

#[test]
fn meaning_text_with_keep_is_the_shape_text() {
    let src = "import os\n\nclass C(B):\n    @deco\n    def m(self, a=f'{x=}'):\n        return os.path.join(self.x, a)\n";
    let p = parsed(src);
    for index in 0..p.defs().defs.len() {
        let mut calls = 0;
        let meaning = p
            .meaning_text(index, &mut |_| {
                calls += 1;
                Written::Keep
            })
            .unwrap()
            .unwrap();
        assert_eq!(meaning, shape_text(src, index), "definition {index}");
        let written = p
            .names(index, &[])
            .unwrap()
            .unwrap()
            .iter()
            .filter(|n| n.written)
            .count();
        assert_eq!(calls, written, "definition {index}");
    }
}

#[test]
fn as_and_mark_cannot_collide() {
    let src = "def f():\n    return y\n";
    let p = parsed(src);
    let y = nth(src, "y", 0);
    let write = |written: Written| {
        let y = y.clone();
        let mut written = Some(written);
        p.meaning_text(1, &mut |range| {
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
        p.meaning_hash(1, version, &mut |_| Written::Keep, &trailer)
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
    assert_eq!(p.meaning_hash(2, 1, &mut |_| Written::Keep, &[]), Ok(None));
}

#[test]
fn deps_toml_is_registered_for_python_only() {
    assert!(py().deps_toml().is_some());
    assert_eq!(montjoie_lang::by_name("haskell").unwrap().deps_toml(), None);
}
