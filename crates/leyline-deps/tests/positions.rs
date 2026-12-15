//! What the index says by position: `positions` over indexes made by `FakeIndex` from
//! small Python sources, `byte_range`, `read_scip` and the encoding of `Positions`.

mod common;

use protobuf::Message;
use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    Columns, Document, Implements, Index, IndexError, NameAt, Occurrence, Place, Positions, What,
    byte_range, positions, read_scip,
};

use common::{positions_of, python, python_modules, sources};

/// The package `FakeIndex::outside` puts its symbols in.
const OUTSIDE: &str = "elsewhere";

/// What the name at the `n`th (1-based) recorded name with text `text` in `path` is.
fn what_at(p: &Positions, files: &[(&str, &str)], path: &str, text: &str, n: usize) -> What {
    let source = sources(files)[path].clone();
    let file = p
        .files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("no file {path}"));
    file.names
        .iter()
        .filter(|name| &source[name.range.clone()] == text.as_bytes())
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no name {text} #{n} in {path}: {:?}", file.names))
        .what
        .clone()
}

fn place(path: &str, range: std::ops::Range<usize>) -> Place {
    Place {
        path: path.to_string(),
        range,
    }
}

fn defined_at(places: &[Place]) -> What {
    What::Defined(places.to_vec())
}

#[test]
fn a_reference_is_defined_at_its_target() {
    let files = [
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "from a import f\n\nf()\n"),
    ];
    let fake = FakeIndex::new(python(), &files).refer(At("b.py", "f", 1), "a.py:f");
    let p = positions_of(&fake.index(), &files);
    // `f` of `def f():` is bytes 4..5.
    assert_eq!(
        what_at(&p, &files, "b.py", "f", 1),
        defined_at(&[place("a.py", 4..5)])
    );
    // A definition occurrence records nothing: the referring name is the only one.
    assert_eq!(p.files.iter().map(|f| f.names.len()).sum::<usize>(), 1);
    assert_eq!(p.off_leaf, 0);
}

#[test]
fn a_name_defined_twice_has_two_places() {
    let files = [("a.py", "x = 1\nx = 2\n"), ("b.py", "from a import x\n")];
    let fake = FakeIndex::new(python(), &files).refer(At("b.py", "x", 1), "a.py:x");
    let p = positions_of(&fake.index(), &files);
    assert_eq!(
        what_at(&p, &files, "b.py", "x", 1),
        defined_at(&[place("a.py", 0..1), place("a.py", 6..7)])
    );
}

#[test]
fn locals_outside_and_other() {
    let files = [("a.py", "def g(p):\n    q = p\n    return os.path.join(q)\n")];
    let fake = FakeIndex::new(python(), &files)
        .local(At("a.py", "q", 1), 3)
        .outside(At("a.py", "join", 1), "os/path/join().")
        .other(At("a.py", "p", 2), At("a.py", "p", 1));
    let p = positions_of(&fake.index(), &files);
    assert_eq!(what_at(&p, &files, "a.py", "q", 1), What::Local(3));
    assert_eq!(
        what_at(&p, &files, "a.py", "join", 1),
        What::Outside(format!("{OUTSIDE} os/path/join()."))
    );
    // The parameter `p` of `def g(p):` is bytes 6..7.
    assert_eq!(
        what_at(&p, &files, "a.py", "p", 1),
        defined_at(&[place("a.py", 6..7)])
    );
    // The names of a file are in order of where they start.
    let starts: Vec<usize> = p.files[0].names.iter().map(|n| n.range.start).collect();
    let mut sorted = starts.clone();
    sorted.sort();
    assert_eq!(starts, sorted);
}

fn occurrence(line: u32, start: u32, end: u32, symbol: &str, definition: bool) -> Occurrence {
    Occurrence {
        line,
        start,
        end,
        symbol: symbol.to_string(),
        definition,
    }
}

#[test]
fn outside_is_package_and_descriptors_without_version() {
    let files = [("a.py", "f(g)\n")];
    let index = Index {
        tool: "t".to_string(),
        tool_version: "1".to_string(),
        documents: vec![Document {
            path: "a.py".to_string(),
            occurrences: vec![
                occurrence(0, 0, 1, "scheme manager one 1.0 m/f().", false),
                occurrence(0, 2, 3, "scheme manager two 2.0 m/f().", false),
            ],
        }],
        relations: vec![],
        multi_line: 0,
    };
    let p = positions_of(&index, &files);
    assert_eq!(
        what_at(&p, &files, "a.py", "f", 1),
        What::Outside("one m/f().".to_string())
    );
    assert_eq!(
        what_at(&p, &files, "a.py", "g", 1),
        What::Outside("two m/f().".to_string())
    );
}

#[test]
fn columns_after_non_ascii() {
    let line = b"\xc3\xa9 = f(\"\xf0\x9f\x98\x80\"); g()";
    assert_eq!(&line[16..17], b"g");
    assert_eq!(byte_range(line, 0, 16, 17, Columns::Utf8), Some(16..17));
    assert_eq!(byte_range(line, 0, 13, 14, Columns::Utf16), Some(16..17));
    assert_eq!(byte_range(line, 0, 12, 13, Columns::Utf32), Some(16..17));
    // On a later line, columns count from that line's start.
    let two = b"x\n\xc3\xa9 = g\n";
    assert_eq!(byte_range(two, 1, 4, 5, Columns::Utf16), Some(7..8));
    // The end of a line is a column; one past it is not.
    assert_eq!(byte_range(b"ab\ncd", 0, 2, 2, Columns::Utf8), Some(2..2));
    assert_eq!(byte_range(b"ab\ncd", 0, 2, 3, Columns::Utf8), None);
    // A column inside a character is not there.
    assert_eq!(byte_range(line, 0, 1, 2, Columns::Utf8), None);
    assert_eq!(byte_range(line, 0, 8, 9, Columns::Utf16), None);
    // Nor a line past the end, nor a range that ends before it starts.
    assert_eq!(byte_range(b"ab\n", 2, 0, 0, Columns::Utf8), None);
    assert_eq!(byte_range(b"ab\n", 1, 0, 0, Columns::Utf8), Some(3..3));
    assert_eq!(byte_range(b"ab", 0, 2, 1, Columns::Utf8), None);
}

/// A file of about a megabyte with 50,000 occurrences: each line is found from a table
/// made once for the file, not by walking the lines before it, so this takes no time to
/// speak of where walking took minutes.
#[test]
fn many_occurrences_in_a_large_file() {
    const LINES: u32 = 50_000;
    let line = "value_with_a_long_name = 1  # é and some more text\n";
    let text = line.repeat(LINES as usize);
    assert!(text.len() > 1_000_000, "{}", text.len());
    let files = [("a.py", text.as_str())];
    let index = Index {
        tool: "t".to_string(),
        tool_version: "1".to_string(),
        documents: vec![Document {
            path: "a.py".to_string(),
            occurrences: (0..LINES)
                .map(|n| occurrence(n, 0, 22, "local 1", false))
                .collect(),
        }],
        relations: vec![],
        multi_line: 0,
    };
    let p = positions_of(&index, &files);
    assert_eq!(p.off_leaf, 0);
    let names = &p.files[0].names;
    assert_eq!(names.len(), LINES as usize);
    let last = names.last().unwrap();
    let start = line.len() * (LINES as usize - 1);
    assert_eq!(last.range, start..start + 22);
    assert_eq!(
        &text.as_bytes()[last.range.clone()],
        b"value_with_a_long_name"
    );
}

#[test]
fn what_is_not_there_is_counted() {
    let files = [("a.py", "f()\n")];
    let with = |occurrences: Vec<Occurrence>, multi_line: u32| Index {
        tool: "t".to_string(),
        tool_version: "1".to_string(),
        documents: vec![Document {
            path: "a.py".to_string(),
            occurrences,
        }],
        relations: vec![],
        multi_line,
    };
    let symbol = "s m p 1 f().";
    // A column past the end of the line.
    let p = positions_of(&with(vec![occurrence(0, 3, 5, symbol, false)], 0), &files);
    assert_eq!((p.off_leaf, p.files[0].names.len()), (1, 0));
    // A line past the end of the file.
    let p = positions_of(&with(vec![occurrence(2, 0, 1, symbol, false)], 0), &files);
    assert_eq!((p.off_leaf, p.files[0].names.len()), (1, 0));
    // The count starts at the occurrences that spanned lines.
    let p = positions_of(&with(vec![occurrence(2, 0, 1, symbol, false)], 2), &files);
    assert_eq!(p.off_leaf, 3);
    // A definition occurrence that is not there is not a name, and is not counted.
    let p = positions_of(&with(vec![occurrence(2, 0, 1, symbol, true)], 0), &files);
    assert_eq!(p.off_leaf, 0);

    // A document the tree does not give.
    let files = [("a.py", "def f():\n    pass\n"), ("b.py", "f()\n")];
    let fake = FakeIndex::new(python(), &files).refer(At("b.py", "f", 1), "a.py:f");
    let tree = sources(&files[..1]);
    let p = positions(
        &fake.index(),
        &|path| tree.get(path).cloned(),
        Columns::Utf16,
        &python_modules(),
    );
    assert_eq!(p.off_leaf, 1);
    assert!(p.files.iter().all(|f| f.names.is_empty()));
}

#[test]
fn read_scip_round_trips_the_fake() {
    let files = [
        ("a.py", "def f(p):\n    return p\n"),
        ("pkg/b.py", "# \u{e9}\u{1f600}\nfrom a import f\nf(1)\n"),
    ];
    let fake = FakeIndex::new(python(), &files)
        .refer(At("pkg/b.py", "f", 2), "a.py:f")
        .local(At("a.py", "p", 2), 1);
    assert_eq!(read_scip(&fake.scip()).unwrap(), fake.index());
}

#[test]
fn read_scip_refuses_garbage() {
    let empty = read_scip(b"").unwrap();
    assert!(empty.documents.is_empty());
    assert!(matches!(
        read_scip(b"not protobuf \xff"),
        Err(IndexError::Unreadable(_))
    ));
    let files = [("a.py", "def f():\n    pass\n")];
    let bytes = FakeIndex::new(python(), &files).scip();
    assert!(matches!(
        read_scip(&bytes[..bytes.len() - 3]),
        Err(IndexError::Unreadable(_))
    ));
}

#[test]
fn read_scip_keeps_one_line_and_counts_many() {
    let mut index = scip::types::Index::new();
    let mut document = scip::types::Document::new();
    document.relative_path = "a.py".to_string();
    for (range, symbol) in [
        (vec![0, 1, 2], "s m p 1 a."),
        (vec![1, 0, 1, 4], "s m p 1 b."),
        (vec![2, 0, 3, 1], "s m p 1 c."),
    ] {
        let mut o = scip::types::Occurrence::new();
        o.range = range;
        o.symbol = symbol.to_string();
        o.symbol_roles = 8;
        document.occurrences.push(o);
    }
    index.documents.push(document);
    let read = read_scip(&index.write_to_bytes().unwrap()).unwrap();
    assert_eq!(read.multi_line, 1);
    assert_eq!(
        read.documents[0].occurrences,
        vec![
            occurrence(0, 1, 2, "s m p 1 a.", false),
            occurrence(1, 0, 4, "s m p 1 b.", false),
        ]
    );
}

#[test]
fn read_scip_reads_typed_ranges() {
    let mut index = scip::types::Index::new();
    let mut document = scip::types::Document::new();
    document.relative_path = "a.py".to_string();
    let mut one = scip::types::Occurrence::new();
    let mut range = scip::types::SingleLineRange::new();
    (range.line, range.start_character, range.end_character) = (4, 2, 6);
    one.set_single_line_range(range);
    one.symbol = "s m p 1 a.".to_string();
    one.symbol_roles = 1;
    document.occurrences.push(one);
    let mut many = scip::types::Occurrence::new();
    let mut range = scip::types::MultiLineRange::new();
    (range.start_line, range.start_character) = (1, 0);
    (range.end_line, range.end_character) = (2, 0);
    many.set_multi_line_range(range);
    many.symbol = "s m p 1 b.".to_string();
    document.occurrences.push(many);
    index.documents.push(document);
    let read = read_scip(&index.write_to_bytes().unwrap()).unwrap();
    assert_eq!(read.multi_line, 1);
    assert_eq!(
        read.documents[0].occurrences,
        vec![occurrence(4, 2, 6, "s m p 1 a.", true)]
    );
}

// A module's symbol is kept as the index names it (module-file design, 6.1).

/// What a module's symbol named `name`, defined in `defined`, is stored as: `package`
/// is the package of its symbol.
fn module(name: &str, defined: &[&str], package: &str) -> What {
    What::Module {
        name: name.to_string(),
        defined: defined.iter().map(|p| p.to_string()).collect(),
        outside: format!("{package} `{name}`/__init__:"),
    }
}

#[test]
fn a_module_is_stored_as_the_index_names_it() {
    let files = [
        (
            "a.py", "x = 1
",
        ),
        (
            "pkg/__init__.py",
            "x = 1
",
        ),
        (
            "lib.py", "x = 1
",
        ),
        (
            "b.py",
            "import a
import pkg
import b.e
import json
import lib
",
        ),
    ];
    let fake = FakeIndex::new(python(), &files)
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("b.py", "pkg", 1), "pkg/__init__.py")
        .module(At("b.py", "e", 1), "b.e")
        .outside_module(At("b.py", "json", 1), "json")
        .refer(At("b.py", "lib", 1), "lib.py");
    // The tree has no `lib.py`: the index defines `lib` there all the same.
    let tree: Vec<(&str, &str)> = files
        .iter()
        .copied()
        .filter(|(p, _)| *p != "lib.py")
        .collect();
    let source = sources(&tree);
    let p = positions(
        &fake.index(),
        &|path| source.get(path).cloned(),
        Columns::Utf16,
        &python_modules(),
    );
    let at = |text: &str| what_at(&p, &tree, "b.py", text, 1);
    // Defined: its name and the file defining it. No file is chosen here, even where
    // the tree has one of the name: the graph decides.
    assert_eq!(at("a"), module("a", &["a.py"], "repo"));
    assert_eq!(at("pkg"), module("pkg", &["pkg/__init__.py"], "repo"));
    // Not defined: its name without backticks, no file, and its outside form.
    assert_eq!(at("e"), module("b.e", &[], "repo"));
    assert_eq!(at("json"), module("json", &[], OUTSIDE));
    // Defined in a file the tree does not have: the path is kept.
    assert_eq!(at("lib"), module("lib", &["lib.py"], "repo"));
}

#[test]
fn a_module_defined_in_two_files_keeps_both() {
    // A module and its stub share the module's symbol.
    let files = [
        (
            "k/__init__.py",
            "x = 1
",
        ),
        (
            "k/__init__.pyi",
            "x: int
",
        ),
        (
            "b.py",
            "import k
",
        ),
    ];
    let fake = FakeIndex::new(python(), &files).refer(At("b.py", "k", 1), "k/__init__.py");
    let p = positions_of(&fake.index(), &files);
    assert_eq!(
        what_at(&p, &files, "b.py", "k", 1),
        module("k", &["k/__init__.py", "k/__init__.pyi"], "repo")
    );
}

fn sample_positions() -> Positions {
    let files = [
        ("a.py", "def f(p):\n    q = p\n    return os.path.join(q)\n"),
        ("b.py", "import a\nfrom a import f\nf()\n"),
    ];
    let fake = FakeIndex::new(python(), &files)
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("b.py", "f", 2), "a.py:f")
        .local(At("a.py", "q", 1), 3)
        .outside(At("a.py", "join", 1), "os/path/join().")
        .other(At("a.py", "p", 2), At("a.py", "p", 1));
    positions_of(&fake.index(), &files)
}

#[test]
fn positions_encode_round_trips() {
    let p = sample_positions();
    assert_eq!(p.files.len(), 2);
    assert_eq!(p.files.iter().map(|f| f.names.len()).sum::<usize>(), 5);
    let bytes = p.encode();
    assert_eq!(bytes, sample_positions().encode());
    assert_eq!(Positions::decode(&bytes).unwrap(), p);
    let empty = Positions {
        files: vec![],
        off_leaf: 7,
        definitions: vec![],
        implements: vec![],
    };
    assert_eq!(Positions::decode(&empty.encode()).unwrap(), empty);
    let odd = Positions {
        files: vec![sorcerer_leyline_deps::FilePositions {
            path: "\u{e9}.py".to_string(),
            names: vec![
                NameAt {
                    range: 0..usize::MAX,
                    what: What::Defined(vec![]),
                },
                NameAt {
                    range: 1..2,
                    what: What::Module {
                        name: String::new(),
                        defined: vec!["\u{e9}/__init__.py".to_string(), String::new()],
                        outside: "o".to_string(),
                    },
                },
            ],
        }],
        off_leaf: u32::MAX,
        definitions: vec![],
        implements: vec![],
    };
    assert_eq!(Positions::decode(&odd.encode()).unwrap(), odd);
}

#[test]
fn positions_round_trip_with_a_module() {
    let p = sample_positions();
    assert!(
        p.files
            .iter()
            .flat_map(|f| &f.names)
            .any(|n| matches!(n.what, What::Module { .. }))
    );
    assert_eq!(Positions::decode(&p.encode()).unwrap(), p);
}

#[test]
fn positions_of_the_old_encoding_are_refused() {
    let mut bytes = sample_positions().encode();
    assert_eq!(bytes[0], 2);
    bytes[0] = 1;
    assert!(matches!(
        Positions::decode(&bytes),
        Err(IndexError::Unreadable(_))
    ));
}

#[test]
fn decode_refuses_an_unknown_version() {
    let mut bytes = sample_positions().encode();
    bytes[0] = bytes[0].wrapping_add(1);
    assert!(matches!(
        Positions::decode(&bytes),
        Err(IndexError::Unreadable(_))
    ));
    assert!(Positions::decode(&[]).is_err());
    let good = sample_positions().encode();
    assert!(Positions::decode(&good[..good.len() - 1]).is_err());
    let mut longer = good.clone();
    longer.push(0);
    assert!(Positions::decode(&longer).is_err());
}

const CLASSES: &str = "class Base:\n    def run(self):\n        pass\n\n\nclass Child(Base):\n    def run(self):\n        pass\n";

#[test]
fn positions_keep_definitions_and_relations() {
    let files = [("a.py", CLASSES)];
    let fake = FakeIndex::new(python(), &files)
        .define(At("a.py", "self", 2), "a.py:Base.run")
        .implements("a.py:Child.run", "a.py:Base.run")
        .implements("a.py:Child.run", "a.py:Base.run")
        .implements_outside("a.py:Child", "builtins/object#")
        .implements("a.py:Local.thing", "a.py:Base.run")
        .implements_outside("elsewhere.py:Gone.run", "builtins/object#");
    let p = positions_of(&fake.index(), &files);
    let text = |range: &std::ops::Range<usize>| &CLASSES[range.clone()];
    // The defining occurrences are the own names and the one `define` added, by start;
    // the module's is at the start of the file.
    let defined: Vec<(&str, &What)> = p.definitions[0]
        .names
        .iter()
        .map(|n| (text(&n.range), &n.what))
        .collect();
    let nth = |word: &str, n: usize| {
        let (start, _) = CLASSES.match_indices(word).nth(n).unwrap();
        place("a.py", start..start + word.len())
    };
    let (base_run, child_run, child) = (nth("run", 0), nth("run", 1), nth("Child", 0));
    let self_in_child = nth("self", 1);
    assert_eq!(
        defined.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
        ["", "Base", "run", "Child", "run", "self"]
    );
    // The added occurrence is a second place of the symbol it names.
    assert_eq!(
        *defined[2].1,
        defined_at(&[base_run.clone(), self_in_child.clone()])
    );
    assert_eq!(*defined[5].1, *defined[2].1);
    // What the files record is as before: no name is a definition.
    assert!(p.files[0].names.is_empty());
    assert_eq!(p.off_leaf, 0);
    assert_eq!(
        p.implements,
        [
            Implements {
                from: vec![child],
                to: What::Outside("elsewhere builtins/object#".to_string()),
            },
            Implements {
                from: vec![child_run],
                to: defined_at(&[base_run, self_in_child]),
            },
        ]
    );
}
