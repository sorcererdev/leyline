//! The table of every name of a tree: each name's place, its text and what it is,
//! built from the graph over small Python sources and an index made by `FakeIndex`.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    DefId, FilePositions, NameAt, NotCovered, Places, Settled, What, graph, places,
};

use common::{
    def_id, graph_and_places, name_index, parse_read, places_all, positions_of, python, rules,
    source_of, tree_files,
};

fn what_at<'p>(
    p: &'p Places,
    tree: &[(&str, &str)],
    path: &str,
    text: &str,
    n: usize,
) -> &'p Settled {
    &p.names[name_index(p, tree, path, text, n)].what
}

/// A tree in which `a.py:g` has one name of each kind but `FileNotCovered`.
const A: &str = "import os\nfrom b import f\n\n\
                 def g(x):\n    y = 1\n    return f(x) + os.sep + h + zed + y + q\n";
const B: &str = "def f(n):\n    return n\n";

fn every_kind() -> ([(&'static str, &'static str); 2], FakeIndex) {
    let tree = [("a.py", A), ("b.py", B)];
    let fake = every_kind_in(&tree);
    (tree, fake)
}

/// The index of [`every_kind`] over `tree`, which holds its two files.
fn every_kind_in(tree: &[(&str, &str)]) -> FakeIndex {
    FakeIndex::new(python(), tree)
        .refer(At("a.py", "b", 1), "b.py")
        .refer(At("a.py", "f", 2), "b.py:f")
        .local(At("a.py", "y", 2), 1)
        .outside_module(At("a.py", "os", 2), "os")
        .outside(At("a.py", "sep", 1), "os/sep.")
        .refer(At("a.py", "h", 1), "b.py:f")
        .other(At("a.py", "q", 1), At("b.py", "n", 1))
        // The own name of `g`, which is no name of any definition.
        .refer(At("a.py", "g", 1), "a.py:g")
}

#[test]
fn every_name_is_placed_once() {
    let (tree, fake) = every_kind();
    // Given out of path order: the table is by path all the same.
    let (g, p) = graph_and_places(&tree, &fake, &["b.py", "a.py"], &[], &[]);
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
    assert_eq!(*at("f", 2), Settled::Defs(vec![def_id(&p, "b.py:f")]));
    assert_eq!(*at("y", 2), Settled::Local);
    assert_eq!(*at("os", 2), Settled::Outside { module: true });
    assert_eq!(*at("sep", 1), Settled::Outside { module: false });
    assert_eq!(*at("zed", 1), Settled::Unresolved);
    let f = def_id(&p, "b.py:f");
    assert_eq!(*at("h", 1), Settled::TurnedAway(vec![f]));
    assert_eq!(*at("q", 1), Settled::NoDefinitionRead);
    assert_eq!(*at("g", 1), Settled::OnNoName);
    // A name on no name belongs to the innermost definition that holds its start.
    let g = &p.names[name_index(&p, &tree, "a.py", "g", 1)];
    assert_eq!(g.def, def_id(&p, "a.py:g"));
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
    let (_, p) = graph_and_places(&tree, &fake, &["a.py", "b.py"], &[why], &[]);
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
    let def = |address: &str| &p.defs[def_id(&p, address) as usize];
    let own = |address: &str| p.texts[def(address).own as usize].as_str();
    assert_eq!(def("a.py").container, None);
    assert_eq!(own("a.py"), "");
    assert_eq!(def("a.py:C").container, Some(def_id(&p, "a.py")));
    assert_eq!(def("a.py:f").container, Some(def_id(&p, "a.py")));
    assert_eq!(def("a.py:C.__init__").container, Some(def_id(&p, "a.py:C")));
    assert_eq!(def("a.py:C.m").container, Some(def_id(&p, "a.py:C")));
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
    graph_and_places(&tree, &fake, &["a.py", "b.py"], &[why], &unread).1
}

#[test]
fn a_file_with_a_syntax_error_is_marked_and_the_mark_is_kept() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "def g():\n    pass\n\nx = (\n"),
        ("c.py", "def h(:\n    pass\n"),
    ];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    let flags: Vec<bool> = p.files.iter().map(|f| f.partial).collect();
    assert_eq!(flags, [false, true, true]);
    assert_eq!(Places::decode(&p.encode()).expect("readable"), p);
}

#[test]
fn the_encoding_round_trips_and_is_deterministic() {
    let p = full();
    assert_eq!(p.unread, ["c.py", "z.py"]);
    // A name turned away keeps what was turned away through the encoding.
    assert!(
        p.names
            .iter()
            .any(|n| matches!(&n.what, Settled::TurnedAway(ids) if !ids.is_empty()))
    );
    let bytes = p.encode();
    assert_eq!(bytes[0] as u32, sorcerer_leyline_deps::PLACES_VERSION);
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
    // A container is always an earlier definition, so a walk upward ends.
    assert!(p.defs.len() > 2);
    past(&|q| q.defs[1].container = Some(1));
    past(&|q| q.defs[1].container = Some(2));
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
    past(&|q| {
        let n = q
            .names
            .iter()
            .position(|n| matches!(n.what, Settled::TurnedAway(_)))
            .expect("one");
        q.names[n].what = Settled::TurnedAway(vec![0, defs]);
    });
}

#[test]
fn a_stored_position_past_the_end_of_its_file_is_not_placed() {
    let tree = [("a.py", "def f():\n    g()\n")];
    let fake = FakeIndex::new(python(), &tree);
    let mut positions = positions_of(&fake.index(), &tree);
    let len = tree[0].1.len();
    let past_the_end = [len + 5..len + 8, len - 1..len + 3];
    let at = match positions.files.iter().position(|f| f.path == "a.py") {
        Some(at) => at,
        None => {
            positions.files.push(FilePositions {
                path: "a.py".to_string(),
                names: Vec::new(),
            });
            positions.files.len() - 1
        }
    };
    for range in past_the_end.clone() {
        positions.files[at].names.push(NameAt {
            range,
            what: What::Outside("lib/x.".to_string()),
        });
    }
    let parsed = parse_read(&tree, &["a.py"]);
    let files = tree_files(&parsed);
    let g = graph(&files, &positions, rules()).expect("unlimited");
    let kept: Vec<_> = g.on_no_name.iter().map(|(_, r)| r.clone()).collect();
    assert_eq!(kept.len(), 2, "the graph keeps them: {kept:?}");
    let p = places(&files, &g, rules(), &[], &[]).expect("unlimited");
    assert!(p.names.iter().all(|n| n.what != Settled::OnNoName));
    assert_eq!(Places::decode(&p.encode()).expect("readable"), p);
}

/// When this fails, the table changed: move `PLACES_VERSION` and pin again.
#[test]
fn the_encoding_of_a_fixed_tree_is_pinned() {
    // [`every_kind`], with `b.py` not covered and a file with an alias and a syntax
    // error.
    let tree = [
        ("a.py", A),
        ("b.py", B),
        (
            "c.py",
            "from b import f as k\n\ndef m():\n    k()\n\nx = (\n",
        ),
    ];
    let fake = every_kind_in(&tree).refer(At("c.py", "k", 2), "b.py:f");
    let why = NotCovered {
        path: "b.py".to_string(),
        why: "too large".to_string(),
    };
    let p = graph_and_places(&tree, &fake, &["a.py", "b.py", "c.py"], &[why], &[]).1;
    let kinds = [
        |w: &Settled| matches!(w, Settled::Binds),
        |w: &Settled| matches!(w, Settled::Defs(_)),
        |w: &Settled| matches!(w, Settled::Local),
        |w: &Settled| matches!(w, Settled::Outside { module: true }),
        |w: &Settled| matches!(w, Settled::Outside { module: false }),
        |w: &Settled| matches!(w, Settled::Unresolved),
        |w: &Settled| matches!(w, Settled::TurnedAway(_)),
        |w: &Settled| matches!(w, Settled::NoDefinitionRead),
        |w: &Settled| matches!(w, Settled::OnNoName),
        |w: &Settled| matches!(w, Settled::FileNotCovered),
    ];
    for (i, kind) in kinds.iter().enumerate() {
        assert!(p.names.iter().any(|n| kind(&n.what)), "kind {i}");
    }
    assert!(p.files.iter().any(|f| !f.aliases.is_empty()));
    assert!(p.files.iter().any(|f| f.partial));
    let hash = blake3::hash(&p.encode()).to_hex().to_string();
    assert_eq!(
        hash,
        "95cc436b5eeca3764d6303495ffafce157099e488718cb70554726a417e65906"
    );
}
