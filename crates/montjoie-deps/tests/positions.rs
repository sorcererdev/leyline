//! What the index says by position: `positions` over indexes made by `FakeIndex` from
//! small Python sources, `byte_range`, `read_scip` and the encoding of `Positions`.

mod common;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{
    Columns, Document, Index, IndexError, NameAt, Occurrence, Place, Positions, What, byte_range,
    positions, read_scip,
};
use protobuf::Message;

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
fn a_module_is_the_empty_range() {
    let files = [("a.py", "x = 1\n"), ("b.py", "import a\n")];
    let fake = FakeIndex::new(python(), &files).refer(At("b.py", "a", 1), "a.py");
    let p = positions_of(&fake.index(), &files);
    assert_eq!(
        what_at(&p, &files, "b.py", "a", 1),
        defined_at(&[place("a.py", 0..0)])
    );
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

// The module rule, for a module's symbol with no definition occurrence (design 8.3).

/// What the first name `text` in `path` is, the reference to it having the module
/// symbol `descriptors` with no definition occurrence.
fn module_reference(files: &[(&str, &str)], path: &str, text: &str, descriptors: &str) -> What {
    let fake = FakeIndex::new(python(), files).outside(At(path, text, 1), descriptors);
    let p = positions_of(&fake.index(), files);
    what_at(&p, files, path, text, 1)
}

#[test]
fn a_module_is_found_beside_the_referring_file() {
    let files = [("pkg/b.py", "x = 1\n"), ("pkg/c.py", "import b\n")];
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "b/__init__:"),
        defined_at(&[place("pkg/b.py", 0..0)])
    );
}

#[test]
fn a_module_is_found_one_and_two_directories_up() {
    // Two modules end in `b`, so only looking up from the referring file finds one.
    let files = [
        ("b.py", "x = 1\n"),
        ("other/b.py", "x = 1\n"),
        ("pkg/c.py", "import b\n"),
        ("pkg/sub/d.py", "import b\n"),
    ];
    let found = defined_at(&[place("b.py", 0..0)]);
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "b/__init__:"),
        found
    );
    assert_eq!(
        module_reference(&files, "pkg/sub/d.py", "b", "b/__init__:"),
        found
    );
}

#[test]
fn a_nearer_file_wins_over_a_farther_one() {
    let files = [
        ("b.py", "x = 1\n"),
        ("pkg/b.py", "x = 1\n"),
        ("pkg/c.py", "import b\n"),
        ("d.py", "import b\n"),
    ];
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "b/__init__:"),
        defined_at(&[place("pkg/b.py", 0..0)])
    );
    assert_eq!(
        module_reference(&files, "d.py", "b", "b/__init__:"),
        defined_at(&[place("b.py", 0..0)])
    );
}

#[test]
fn the_candidate_files_are_tried_in_order() {
    let files = [
        ("pkg/b/__init__.py", "x = 1\n"),
        ("pkg/b.pyi", "x: int\n"),
        ("pkg/c.py", "import b\n"),
    ];
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "b/__init__:"),
        defined_at(&[place("pkg/b.pyi", 0..0)])
    );
    let files = [("pkg/b/__init__.py", "x = 1\n"), ("pkg/c.py", "import b\n")];
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "b/__init__:"),
        defined_at(&[place("pkg/b/__init__.py", 0..0)])
    );
    // A dotted name is a path, and backticks are not part of it.
    let files = [("pkg/b/e.py", "x = 1\n"), ("pkg/c.py", "import b\n")];
    assert_eq!(
        module_reference(&files, "pkg/c.py", "b", "`b.e`/__init__:"),
        defined_at(&[place("pkg/b/e.py", 0..0)])
    );
}

#[test]
fn a_module_is_found_by_a_unique_suffix() {
    let files = [("lib/deep/mod.py", "x = 1\n"), ("app/c.py", "import mod\n")];
    let found = defined_at(&[place("lib/deep/mod.py", 0..0)]);
    assert_eq!(
        module_reference(&files, "app/c.py", "mod", "mod/__init__:"),
        found
    );
    assert_eq!(
        module_reference(&files, "app/c.py", "mod", "`deep.mod`/__init__:"),
        found
    );
    // A suffix ends at a separator.
    assert_eq!(
        module_reference(&files, "app/c.py", "mod", "od/__init__:"),
        What::Outside(format!("{OUTSIDE} od/__init__:"))
    );
}

#[test]
fn a_module_ambiguous_by_suffix_is_outside() {
    let files = [
        ("lib/mod.py", "x = 1\n"),
        ("other/mod.py", "x = 1\n"),
        ("app/c.py", "import mod\n"),
    ];
    assert_eq!(
        module_reference(&files, "app/c.py", "mod", "mod/__init__:"),
        What::Outside(format!("{OUTSIDE} mod/__init__:"))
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
    };
    assert_eq!(Positions::decode(&empty.encode()).unwrap(), empty);
    let odd = Positions {
        files: vec![montjoie_deps::FilePositions {
            path: "\u{e9}.py".to_string(),
            names: vec![NameAt {
                range: 0..usize::MAX,
                what: What::Defined(vec![]),
            }],
        }],
        off_leaf: u32::MAX,
    };
    assert_eq!(Positions::decode(&odd.encode()).unwrap(), odd);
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
