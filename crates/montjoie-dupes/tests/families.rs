//! Families of copies, on definitions written by hand.

use std::sync::atomic::{AtomicU32, Ordering};

use montjoie_dupes::{
    ALIKE_THRESHOLD, Def, Level, Params, Report, Section, VALUES_SHARE, exact_sets, mostly_values,
    report, whole_sizes,
};
use montjoie_lang::{Hash, similarity};

/// A hash named by `label`: its bytes, padded with zeros.
fn hash(label: &str) -> Hash {
    let mut bytes = [0u8; 32];
    for (b, c) in bytes.iter_mut().zip(label.bytes()) {
        *b = c;
    }
    Hash(bytes)
}

/// A file number no other definition of the test binary has.
fn new_file() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A function alone in a file of its own, of size 30 and 10 lines. Its runs and counts
/// follow from its frame, as they do from a real one.
fn def(address: &str, tree: &str, skeleton: &str, frame: &str) -> Def {
    Def {
        address: address.to_string(),
        kind: "function".to_string(),
        file: new_file(),
        index: 0,
        parent: None,
        tree: hash(tree),
        skeleton: hash(skeleton),
        frame: hash(frame),
        size: 30,
        lines: 10,
        runs: vec![frame.bytes().map(u64::from).sum()],
        identifiers: 5,
        values: 1,
        test: false,
    }
}

/// `0..n` and then `extra`, sorted.
fn runs(n: u64, extra: &[u64]) -> Vec<u64> {
    let mut r: Vec<u64> = (0..n).chain(extra.iter().copied()).collect();
    r.sort_unstable();
    r
}

/// A definition of size 60, large enough to be compared for likeness, with these runs.
fn alike(address: &str, frame: &str, runs: Vec<u64>) -> Def {
    Def {
        size: 60,
        runs,
        ..def(address, frame, frame, frame)
    }
}

fn params() -> Params {
    Params::new(20)
}

/// Each family of a section: its level and its members' addresses.
fn listed(section: &Section, defs: &[Def]) -> Vec<(Level, Vec<String>)> {
    section
        .families
        .iter()
        .map(|f| {
            (
                f.level,
                f.members
                    .iter()
                    .map(|m| defs[m.def].address.clone())
                    .collect(),
            )
        })
        .collect()
}

fn code(defs: &[Def], loosest: Level) -> Vec<(Level, Vec<String>)> {
    let r: Report = report(defs, loosest, &params());
    assert!(r.tests.families.is_empty(), "{:?}", listed(&r.tests, defs));
    listed(&r.code, defs)
}

fn family(level: Level, addresses: &[&str]) -> (Level, Vec<String>) {
    (level, addresses.iter().map(|a| a.to_string()).collect())
}

#[test]
fn equal_trees_are_identical() {
    let mut defs = vec![def("a:f", "t", "s", "v"), def("b:f", "t", "s", "v")];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Identical, &["a:f", "b:f"])]
    );
    defs.push(def("c:f", "t2", "s2", "v"));
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Values, &["a:f", "b:f", "c:f"])]
    );
}

#[test]
fn equal_names_hashes_are_names() {
    let mut defs = vec![def("a:f", "t1", "s", "v"), def("b:f", "t2", "s", "v")];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Names, &["a:f", "b:f"])]
    );
    defs.push(def("c:f", "t3", "s2", "v"));
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Values, &["a:f", "b:f", "c:f"])]
    );
}

#[test]
fn equal_frames_are_values() {
    let mut defs = vec![def("a:f", "t1", "s1", "v"), def("b:f", "t2", "s2", "v")];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Values, &["a:f", "b:f"])]
    );
    defs.push(def("c:f", "t3", "s3", "v"));
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Values, &["a:f", "b:f", "c:f"])]
    );
}

#[test]
fn kinds_do_not_mix() {
    let mut class = def("b:C", "t", "s", "v");
    class.kind = "class".to_string();
    let defs = vec![def("a:f", "t", "s", "v"), class];
    assert!(code(&defs, Level::Alike).is_empty());
    // Nor for likeness.
    let mut class = alike("b:C", "w", runs(10, &[12]));
    class.kind = "class".to_string();
    let defs = vec![alike("a:f", "v", runs(10, &[11])), class];
    assert!(code(&defs, Level::Alike).is_empty());
}

#[test]
fn a_module_is_never_a_member() {
    let mut defs = vec![def("a.py:", "t", "s", "v"), def("b.py:", "t", "s", "v")];
    for d in &mut defs {
        d.kind = "module".to_string();
    }
    assert!(code(&defs, Level::Alike).is_empty());
    assert!(exact_sets(&defs, Level::Alike, &params()).is_empty());
    let mut defs = vec![
        alike("a.py:", "v", runs(10, &[11])),
        alike("b.py:", "w", runs(10, &[12])),
    ];
    for d in &mut defs {
        d.kind = "module".to_string();
    }
    assert!(code(&defs, Level::Alike).is_empty());
}

#[test]
fn under_the_floor_is_not_compared() {
    let small = |a: &str| Def {
        size: 19,
        ..def(a, "t", "s", "v")
    };
    assert!(code(&[small("a:f"), small("b:f")], Level::Alike).is_empty());
    let enough = |a: &str| Def {
        size: 20,
        ..def(a, "t", "s", "v")
    };
    assert_eq!(
        code(&[enough("a:f"), enough("b:f")], Level::Alike),
        [family(Level::Identical, &["a:f", "b:f"])]
    );
    // The floor is on the whole size: a container of 5 with a member of 15 is 20.
    let file = new_file();
    let class = |a: &str, f: u32| Def {
        kind: "class".to_string(),
        file: f,
        size: 5,
        ..def(a, "C", "Cs", "Cv")
    };
    let member = |a: &str, f: u32| Def {
        file: f,
        index: 1,
        parent: Some(0),
        size: 15,
        ..def(a, "m", "ms", "mv")
    };
    let other = new_file();
    let defs = vec![
        class("a:C", file),
        member("a:C.m", file),
        class("b:C", other),
        member("b:C.m", other),
    ];
    assert_eq!(whole_sizes(&defs), [20, 15, 20, 15]);
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Identical, &["a:C", "b:C"])]
    );
}

/// A class of three methods in a file of its own: the class, then its methods.
fn class_of_three(path: &str) -> Vec<Def> {
    let file = new_file();
    let mut defs = vec![Def {
        kind: "class".to_string(),
        file,
        size: 5,
        lines: 40,
        ..def(&format!("{path}:C"), "C", "Cs", "Cv")
    }];
    for (i, m) in ["one", "two", "three"].into_iter().enumerate() {
        defs.push(Def {
            file,
            index: i as u32 + 1,
            parent: Some(0),
            ..def(&format!("{path}:C.{m}"), m, m, m)
        });
    }
    defs
}

#[test]
fn a_class_is_one_family() {
    let mut defs = class_of_three("a");
    defs.extend(class_of_three("b"));
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Identical, &["a:C", "b:C"])]
    );
    assert_eq!(r.code.families[0].lines_repeated, 40);

    // One more copy of a method, outside: its family lists all three, and the two inside
    // the classes count as one.
    let mut alone = def("c:one", "one", "one", "one");
    alone.lines = 12;
    defs.push(alone);
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Identical, &["a:C", "b:C"]),
            family(Level::Identical, &["a:C.one", "b:C.one", "c:one"]),
        ]
    );
    assert_eq!(r.code.families[1].lines_repeated, 10);
    assert_eq!(r.code.lines_repeated, 50);
    assert_eq!(r.code.definitions, 5);
}

#[test]
fn mostly_values_stops_at_names() {
    let counted = |a: &str, skeleton: &str, frame: &str, values: u32, identifiers: u32| Def {
        size: 60,
        values,
        identifiers,
        ..def(a, a, skeleton, frame)
    };
    let p = params();
    assert_eq!(VALUES_SHARE, 0.5);
    let defs = vec![
        counted("a:f", "s1", "half", 5, 5),
        counted("b:f", "s2", "under", 4, 5),
        counted("c:f", "s3", "none", 0, 0),
    ];
    assert_eq!(mostly_values(&defs, &p), [true, false, false]);

    // Counted whole: a container with one name and a member with 5 values and 4 names.
    let file = new_file();
    let defs = vec![
        Def {
            kind: "class".to_string(),
            file,
            ..counted("a:C", "Cs", "Cv", 0, 1)
        },
        Def {
            file,
            index: 1,
            parent: Some(0),
            ..counted("a:C.m", "ms", "mv", 5, 4)
        },
    ];
    assert_eq!(mostly_values(&defs, &p), [true, true]);

    // Equal frames, different skeletons: data of one shape is not a copy, not even alike.
    let defs = vec![
        counted("a:TABLE", "s1", "table", 6, 2),
        counted("b:TABLE", "s2", "table", 6, 2),
    ];
    assert!(code(&defs, Level::Alike).is_empty());
    assert!(exact_sets(&defs, Level::Alike, &p).is_empty());
    // Equal skeletons: the same but for names.
    let defs = vec![
        counted("a:TABLE", "s", "table", 6, 2),
        counted("b:TABLE", "s", "table", 6, 2),
    ];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Names, &["a:TABLE", "b:TABLE"])]
    );
}

#[test]
fn alike_needs_every_pair() {
    // A = ab + abc, B = ab + bc + abc, C = bc + abc, with ab, bc and abc of 3, 3 and 4.
    let (ab, bc, abc) = ([100, 101, 102], [200, 201, 202], [300, 301, 302, 303]);
    let a = runs(0, &[ab.as_slice(), &abc].concat());
    let b = runs(0, &[ab.as_slice(), &bc, &abc].concat());
    let c = runs(0, &[bc.as_slice(), &abc].concat());
    assert_eq!(similarity(&a, &b), 0.7);
    assert_eq!(similarity(&b, &c), 0.7);
    assert_eq!(similarity(&a, &c), 0.4);
    let defs = vec![
        alike("x:c", "c", c),
        alike("x:a", "a", a),
        alike("x:b", "b", b),
    ];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Alike, &["x:a", "x:b"])]
    );

    // ab, bc and abc of 2, 3 and 5: B–C scores 0.8 and goes first.
    let (ab, bc, abc) = ([100, 101], [200, 201, 202], [300, 301, 302, 303, 304]);
    let a = runs(0, &[ab.as_slice(), &abc].concat());
    let b = runs(0, &[ab.as_slice(), &bc, &abc].concat());
    let c = runs(0, &[bc.as_slice(), &abc].concat());
    assert_eq!(similarity(&a, &b), 0.7);
    assert_eq!(similarity(&b, &c), 0.8);
    assert!(similarity(&a, &c) < ALIKE_THRESHOLD);
    let defs = vec![
        alike("x:a", "a", a),
        alike("x:b", "b", b),
        alike("x:c", "c", c),
    ];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Alike, &["x:b", "x:c"])]
    );
}

#[test]
fn the_likeness_is_the_lowest_pair() {
    // ab, bc and abc of 2, 1 and 7: A–B 0.9, B–C 0.8, A–C 0.7.
    let (ab, bc, abc) = ([100, 101], [200], [300, 301, 302, 303, 304, 305, 306]);
    let a = runs(0, &[ab.as_slice(), &abc].concat());
    let b = runs(0, &[ab.as_slice(), &bc, &abc].concat());
    let c = runs(0, &[bc.as_slice(), &abc].concat());
    assert_eq!(
        (similarity(&a, &b), similarity(&b, &c), similarity(&a, &c)),
        (0.9, 0.8, 0.7)
    );
    let defs = vec![
        alike("x:a", "a", a),
        alike("x:b", "b", b),
        alike("x:c", "c", c),
    ];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["x:a", "x:b", "x:c"])]
    );
    assert_eq!(r.code.families[0].likeness, Some(0.7));
}

#[test]
fn exactly_at_the_threshold_joins() {
    // 3 in common of 5.
    let (a, b) = (runs(3, &[]), runs(5, &[]));
    assert_eq!(similarity(&a, &b), ALIKE_THRESHOLD);
    let defs = vec![alike("x:a", "a", a), alike("x:b", "b", b)];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["x:a", "x:b"])]
    );
    assert_eq!(r.code.families[0].likeness, Some(ALIKE_THRESHOLD));
}

#[test]
fn just_under_does_not() {
    // 59 in common of 100.
    let (a, b) = (runs(59, &[]), runs(100, &[]));
    assert!(similarity(&a, &b) < ALIKE_THRESHOLD);
    let defs = vec![alike("x:a", "a", a), alike("x:b", "b", b)];
    assert!(code(&defs, Level::Alike).is_empty());
}

#[test]
fn exact_sets_inside_an_alike_family() {
    let defs = vec![
        Def {
            skeleton: hash("p"),
            ..alike("x:p", "v", runs(10, &[11]))
        },
        Def {
            skeleton: hash("q"),
            tree: hash("q"),
            ..alike("x:q", "v", runs(10, &[11]))
        },
        alike("x:r", "w", runs(10, &[12])),
    ];
    let sets = exact_sets(&defs, Level::Alike, &params());
    assert_eq!(sets.len(), 1);
    assert_eq!(
        (sets[0].level, sets[0].members.clone()),
        (Level::Values, vec![0, 1])
    );
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["x:p", "x:q", "x:r"])]
    );
    let exact: Vec<_> = r.code.families[0].members.iter().map(|m| m.exact).collect();
    assert_eq!(
        exact,
        [Some((1, Level::Values)), Some((1, Level::Values)), None]
    );
    // In an exact family, no member is marked.
    let r = report(&defs, Level::Values, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Values, &["x:p", "x:q"])]
    );
    assert!(r.code.families[0].members.iter().all(|m| m.exact.is_none()));
    assert_eq!(r.code.families[0].likeness, None);
}

#[test]
fn under_the_alike_floor_is_exact_only() {
    let between = |d: Def| Def { size: 40, ..d };
    let defs = vec![
        between(Def {
            skeleton: hash("p"),
            ..alike("x:p", "v", runs(10, &[11]))
        }),
        between(Def {
            skeleton: hash("q"),
            tree: hash("q"),
            ..alike("x:q", "v", runs(10, &[11]))
        }),
        between(alike("x:r", "w", runs(10, &[12]))),
    ];
    assert_eq!(
        code(&defs, Level::Alike),
        [family(Level::Values, &["x:p", "x:q"])]
    );
}

#[test]
fn tests_apart() {
    let test = |d: Def| Def { test: true, ..d };
    let defs = vec![
        test(def("t:a", "a", "a", "a")),
        test(def("t:b", "a", "a", "a")),
        test(def("t:c", "c", "c", "c")),
        def("s:c", "c", "c", "c"),
    ];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.tests, &defs),
        [family(Level::Identical, &["t:a", "t:b"])]
    );
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Identical, &["s:c", "t:c"])]
    );
    assert_eq!((r.tests.definitions, r.tests.lines_repeated), (2, 10));
    assert_eq!((r.code.definitions, r.code.lines_repeated), (2, 10));
}

#[test]
fn the_order() {
    let lines = |n: u32, d: Def| Def { lines: n, ..d };
    let defs = vec![
        // 10 lines repeated, first address b.
        def("z:f", "b", "b", "b"),
        def("b:f", "b", "b", "b"),
        // 30 lines repeated.
        lines(30, def("y:f", "y", "y", "y")),
        lines(30, def("x:f", "y", "y", "y")),
        // 10 lines repeated, first address a.
        def("c:f", "a", "a", "a"),
        def("a:f", "a", "a", "a"),
        // Alike, of 70, 64, 64 and 46 lines: 174 repeated.
        lines(64, alike("m:3", "m3", runs(10, &[13]))),
        lines(46, alike("m:4", "m4", runs(10, &[14]))),
        lines(70, alike("m:1", "m1", runs(10, &[11]))),
        lines(64, alike("m:2", "m2", runs(10, &[12]))),
    ];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Alike, &["m:1", "m:2", "m:3", "m:4"]),
            family(Level::Identical, &["x:f", "y:f"]),
            family(Level::Identical, &["a:f", "c:f"]),
            family(Level::Identical, &["b:f", "z:f"]),
        ]
    );
    let repeated: Vec<u64> = r.code.families.iter().map(|f| f.lines_repeated).collect();
    assert_eq!(repeated, [174, 30, 10, 10]);
    assert_eq!(r.code.lines_repeated, 224);
    assert_eq!(r.code.definitions, 10);
}

#[test]
fn the_level_cut() {
    let big = |d: Def| Def { size: 60, ..d };
    let defs = vec![
        big(def("i:1", "i", "i", "i")),
        big(def("i:2", "i", "i", "i")),
        big(def("n:1", "n1", "n", "n")),
        big(def("n:2", "n2", "n", "n")),
        big(def("v:1", "v1", "v1", "v")),
        big(def("v:2", "v2", "v2", "v")),
        alike("a:1", "a1", runs(10, &[11])),
        alike("a:2", "a2", runs(10, &[12])),
    ];
    let identical = family(Level::Identical, &["i:1", "i:2"]);
    let names = family(Level::Names, &["n:1", "n:2"]);
    let values = family(Level::Values, &["v:1", "v:2"]);
    let alike = family(Level::Alike, &["a:1", "a:2"]);
    let sorted = |mut v: Vec<(Level, Vec<String>)>| {
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    };
    assert_eq!(
        code(&defs, Level::Identical),
        std::slice::from_ref(&identical)
    );
    assert_eq!(
        sorted(code(&defs, Level::Names)),
        [identical.clone(), names.clone()]
    );
    assert_eq!(
        sorted(code(&defs, Level::Values)),
        [identical.clone(), names.clone(), values.clone()]
    );
    assert_eq!(
        sorted(code(&defs, Level::Alike)),
        [alike, identical, names, values]
    );
    // The exact sets follow the same cut.
    let levels = |loosest| -> Vec<Level> {
        exact_sets(&defs, loosest, &params())
            .iter()
            .map(|s| s.level)
            .collect()
    };
    assert_eq!(levels(Level::Identical), [Level::Identical]);
    assert_eq!(levels(Level::Names), [Level::Identical, Level::Names]);
    assert_eq!(
        levels(Level::Values),
        [Level::Identical, Level::Names, Level::Values]
    );
}
