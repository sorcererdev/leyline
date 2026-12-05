//! The table of every name of a tree: each name's place, its text and what it is,
//! built from the graph over small Python sources and an index made by `FakeIndex`.

mod common;

use std::ops::Range;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{DefId, Graph, NotCovered, Places, Settled, graph, places};

use common::{parse_read, positions_of, python, rules, tree_files};

/// The graph and the table of the files of `tree` whose paths are in `read`, in that
/// order, with what `fake` says about the whole of `tree`.
fn build(
    tree: &[(&str, &str)],
    fake: &FakeIndex,
    read: &[&str],
    not_covered: &[NotCovered],
    unread: &[String],
) -> (Graph, Places) {
    let parsed = parse_read(tree, read);
    let files = tree_files(&parsed);
    let g = graph(&files, &positions_of(&fake.index(), tree), rules()).expect("unlimited");
    let p = places(&files, &g, rules(), not_covered, unread).expect("unlimited");
    (g, p)
}

/// The table of all of `tree`.
fn places_all(tree: &[(&str, &str)], fake: &FakeIndex) -> Places {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    build(tree, fake, &read, &[], &[]).1
}

/// The bytes of the `n`th (1-based) place `text` occurs in `source` as a whole word:
/// the `f` of `def` is not an `f`.
fn nth(source: &str, text: &str, n: usize) -> Range<usize> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = source.as_bytes();
    let (start, _) = source
        .match_indices(text)
        .filter(|&(start, _)| {
            let end = start + text.len();
            !(start > 0 && word(bytes[start - 1])) && !bytes.get(end).is_some_and(|&b| word(b))
        })
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no occurrence {n} of {text:?}"));
    start..start + text.len()
}

fn source_of<'t>(tree: &[(&str, &'t str)], path: &str) -> &'t str {
    tree.iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("no file {path}"))
        .1
}

/// The index in `names` of the name of `path` at the `n`th place `text` occurs.
fn name_index(p: &Places, tree: &[(&str, &str)], path: &str, text: &str, n: usize) -> usize {
    let start = nth(source_of(tree, path), text, n).start as u32;
    p.names
        .iter()
        .position(|name| p.file_of(name).path == path && name.start == start)
        .unwrap_or_else(|| panic!("no name {text} #{n} in {path}"))
}

fn what_at<'p>(
    p: &'p Places,
    tree: &[(&str, &str)],
    path: &str,
    text: &str,
    n: usize,
) -> &'p Settled {
    &p.names[name_index(p, tree, path, text, n)].what
}

fn id(p: &Places, address: &str) -> DefId {
    p.id(address)
        .unwrap_or_else(|| panic!("no definition {address}"))
}

/// A tree in which `a.py:g` has one name of each kind but `FileNotCovered`.
const A: &str = "import os\nfrom b import f\n\n\
                 def g(x):\n    y = 1\n    return f(x) + os.sep + h + zed + y + q\n";
const B: &str = "def f(n):\n    return n\n";

fn every_kind() -> ([(&'static str, &'static str); 2], FakeIndex) {
    let tree = [("a.py", A), ("b.py", B)];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "b", 1), "b.py")
        .refer(At("a.py", "f", 2), "b.py:f")
        .local(At("a.py", "y", 2), 1)
        .outside_module(At("a.py", "os", 2), "os")
        .outside(At("a.py", "sep", 1), "os/sep.")
        .refer(At("a.py", "h", 1), "b.py:f")
        .other(At("a.py", "q", 1), At("b.py", "n", 1))
        // The own name of `g`, which is no name of any definition.
        .refer(At("a.py", "g", 1), "a.py:g");
    (tree, fake)
}

#[test]
fn every_name_is_placed_once() {
    let (tree, fake) = every_kind();
    // Given out of path order: the table is by path all the same.
    let (g, p) = build(&tree, &fake, &["b.py", "a.py"], &[], &[]);
    let paths: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.py", "b.py"]);
    let of_defs: usize = g
        .names
        .iter()
        .map(|n| n.written.len() + n.hidden.len())
        .sum();
    assert!(!g.on_no_name.is_empty());
    assert_eq!(p.names.len(), of_defs + g.on_no_name.len());
    let mut previous: Option<(u32, u32)> = None;
    for name in &p.names {
        let file = p.defs[name.def as usize].file;
        assert!(previous < Some((file, name.start)), "out of order");
        previous = Some((file, name.start));
        let source = source_of(&tree, &p.files[file as usize].path);
        let start = name.start as usize;
        let text = &p.texts[name.text as usize];
        assert_eq!(&source[start..start + text.len()], text);
        let line = source[..start].matches('\n').count() as u32 + 1;
        assert_eq!(name.line, line);
    }
    assert_eq!(p.defs.len(), g.defs.len());
    for (d, def) in g.defs.iter().enumerate() {
        assert_eq!(p.defs[d].address, def.address);
        assert_eq!(p.id(&def.address), Some(d as DefId));
    }
    assert_eq!(p.id("a.py:nothing"), None);
}

#[test]
fn what_follows_the_use() {
    let (tree, fake) = every_kind();
    let p = places_all(&tree, &fake);
    let at = |text, n| what_at(&p, &tree, "a.py", text, n);
    assert_eq!(*at("os", 1), Settled::Binds);
    assert_eq!(*at("f", 1), Settled::Binds);
    assert_eq!(*at("f", 2), Settled::Defs(vec![id(&p, "b.py:f")]));
    assert_eq!(*at("y", 2), Settled::Local);
    assert_eq!(*at("os", 2), Settled::Outside { module: true });
    assert_eq!(*at("sep", 1), Settled::Outside { module: false });
    assert_eq!(*at("zed", 1), Settled::Unresolved);
    assert_eq!(*at("h", 1), Settled::TurnedAway);
    assert_eq!(*at("q", 1), Settled::NoDefinitionRead);
    assert_eq!(*at("g", 1), Settled::OnNoName);
    // A name on no name belongs to the innermost definition that holds its start.
    let g = &p.names[name_index(&p, &tree, "a.py", "g", 1)];
    assert_eq!(g.def, id(&p, "a.py:g"));
    assert!(
        !p.names.iter().any(|n| n.what == Settled::FileNotCovered),
        "no file is not covered"
    );
}

#[test]
fn a_file_not_covered_settles_nothing() {
    let (tree, fake) = every_kind();
    let why = NotCovered {
        path: "a.py".to_string(),
        why: "the indexer stopped".to_string(),
    };
    let (_, p) = build(&tree, &fake, &["a.py", "b.py"], &[why], &[]);
    assert_eq!(
        p.files[0].not_covered.as_deref(),
        Some("the indexer stopped")
    );
    assert_eq!(p.files[1].not_covered, None);
    let of = |path: &str| -> Vec<&Settled> {
        p.names
            .iter()
            .filter(|n| p.file_of(n).path == path)
            .map(|n| &n.what)
            .collect()
    };
    let a = of("a.py");
    assert!(a.contains(&&Settled::Binds));
    assert!(a.contains(&&Settled::FileNotCovered));
    assert!(
        a.iter()
            .all(|w| matches!(w, Settled::Binds | Settled::FileNotCovered))
    );
    assert!(!of("b.py").contains(&&Settled::FileNotCovered));
}

#[test]
fn bare_and_follows() {
    let tree = [("a.py", "def g(a):\n    return a.b.c + f().k\n")];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    let at = |text, n| name_index(&p, &tree, "a.py", text, n);
    let (a, b, c) = (at("a", 2), at("b", 1), at("c", 1));
    assert!(p.names[a].bare);
    assert_eq!(p.names[a].follows, None);
    assert!(!p.names[b].bare);
    assert_eq!(p.names[b].follows, Some(a as u32));
    assert!(!p.names[c].bare);
    assert_eq!(p.names[c].follows, Some(b as u32));
    let (f, k) = (at("f", 1), at("k", 1));
    assert!(p.names[f].bare);
    assert!(!p.names[k].bare);
    assert_eq!(p.names[k].follows, None);
}

#[test]
fn the_edges_of_a_file_are_safe() {
    let tree = [
        ("c.py", "# nothing but a comment\n"),
        ("e.py", ""),
        ("z.py", "x = y."),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("z.py", "x", 1), "z.py");
    let p = places_all(&tree, &fake);
    let paths: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["c.py", "e.py", "z.py"]);
    for name in &p.names {
        assert_eq!(p.file_of(name).path, "z.py");
    }
    let x = &p.names[name_index(&p, &tree, "z.py", "x", 1)];
    assert_eq!((x.start, x.line, x.bare, x.follows), (0, 1, true, None));
    let y = &p.names[name_index(&p, &tree, "z.py", "y", 1)];
    assert_eq!((y.line, y.bare, y.follows), (1, true, None));
    let modules: Vec<&str> = p.defs.iter().map(|d| d.address.as_str()).collect();
    assert_eq!(modules, ["c.py", "e.py", "z.py"]);
    // An encoding of a tree with empty files reads back too.
    assert_eq!(Places::decode(&p.encode()).expect("readable"), p);
}

#[test]
fn an_import_alias_gives_its_pair() {
    let tree = [
        ("a.py", "from m import f as g\nimport p.q as r\n"),
        ("b.py", "from m import f\ng = 1\n"),
        ("m.py", "def f():\n    pass\n"),
    ];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    let pairs = |path: &str| -> Vec<(&str, &str)> {
        let file = p.files.iter().find(|f| f.path == path).expect("a file");
        let mut sorted = file.aliases.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(file.aliases, sorted, "sorted, each pair once");
        let mut texts: Vec<(&str, &str)> = file
            .aliases
            .iter()
            .map(|&(x, y)| {
                assert!(x < y, "the lesser id first");
                let (x, y) = (p.texts[x as usize].as_str(), p.texts[y as usize].as_str());
                (x.min(y), x.max(y))
            })
            .collect();
        texts.sort();
        texts
    };
    // A dotted module under an alias pairs every two of its texts.
    assert_eq!(
        pairs("a.py"),
        [("f", "g"), ("p", "q"), ("p", "r"), ("q", "r")]
    );
    assert!(pairs("b.py").is_empty());
    assert!(pairs("m.py").is_empty());
}

#[test]
fn containers_and_implied_members() {
    let tree = [(
        "a.py",
        "class C:\n    def __init__(self):\n        pass\n\n    def m(self):\n        pass\n\n\
         \x20   def m(self):\n        pass\n\ndef f():\n    pass\n",
    )];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    let def = |address: &str| &p.defs[id(&p, address) as usize];
    let own = |address: &str| p.texts[def(address).own as usize].as_str();
    assert_eq!(def("a.py").container, None);
    assert_eq!(own("a.py"), "");
    assert_eq!(def("a.py:C").container, Some(id(&p, "a.py")));
    assert_eq!(def("a.py:f").container, Some(id(&p, "a.py")));
    assert_eq!(def("a.py:C.__init__").container, Some(id(&p, "a.py:C")));
    assert_eq!(def("a.py:C.m").container, Some(id(&p, "a.py:C")));
    let second = p
        .defs
        .iter()
        .find(|d| d.address.starts_with("a.py:C.m#"))
        .expect("a second m, with its ordinal");
    assert_eq!(p.texts[second.own as usize], "m");
    assert_eq!(own("a.py:C"), "C");
    assert_eq!(own("a.py:C.__init__"), "__init__");
    assert!(def("a.py:C.__init__").implied);
    for address in ["a.py", "a.py:C", "a.py:C.m", "a.py:f"] {
        assert!(!def(address).implied, "{address} is not implied");
    }
    assert!(!second.implied);
    for d in &p.defs {
        assert_eq!(d.file, 0);
    }
}

/// The table of [`every_kind`], with a file not covered and files not read.
fn full() -> Places {
    let (tree, fake) = every_kind();
    let why = NotCovered {
        path: "b.py".to_string(),
        why: "too large".to_string(),
    };
    let unread = ["z.py".to_string(), "c.py".to_string()];
    build(&tree, &fake, &["a.py", "b.py"], &[why], &unread).1
}

#[test]
fn the_encoding_round_trips_and_is_deterministic() {
    let p = full();
    assert_eq!(p.unread, ["c.py", "z.py"]);
    let bytes = p.encode();
    assert_eq!(bytes[0] as u32, montjoie_deps::PLACES_VERSION);
    assert_eq!(Places::decode(&bytes).expect("readable"), p);
    assert_eq!(p.encode(), bytes);
    assert_eq!(full().encode(), bytes);
}

#[test]
fn damaged_bytes_are_refused_not_trusted() {
    let p = full();
    let bytes = p.encode();
    for len in 0..bytes.len() {
        assert!(Places::decode(&bytes[..len]).is_err(), "a prefix of {len}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(Places::decode(&longer).is_err(), "bytes after the end");
    let mut version = bytes.clone();
    version[0] = version[0].wrapping_add(1);
    assert!(Places::decode(&version).is_err(), "another version");
    let past = |change: &dyn Fn(&mut Places)| {
        let mut q = p.clone();
        change(&mut q);
        assert!(Places::decode(&q.encode()).is_err());
    };
    let (defs, texts, files) = (p.defs.len() as u32, p.texts.len() as u32, p.files.len());
    let names = p.names.len() as u32;
    past(&|q| q.names[0].def = defs);
    past(&|q| q.defs[1].container = Some(defs));
    past(&|q| q.defs[1].file = files as u32);
    past(&|q| q.defs[1].own = texts);
    past(&|q| q.names[0].text = texts);
    past(&|q| q.files[0].aliases.push((0, texts)));
    past(&|q| q.names[0].follows = Some(names));
    past(&|q| {
        let n = q
            .names
            .iter()
            .position(|n| n.follows.is_some())
            .expect("one");
        q.names[n].follows = Some(n as u32);
    });
    past(&|q| {
        let n = q
            .names
            .iter()
            .position(|n| matches!(n.what, Settled::Defs(_)))
            .expect("one");
        q.names[n].what = Settled::Defs(vec![defs]);
    });
}
