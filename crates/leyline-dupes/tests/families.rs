//! Families of copies, on definitions written by hand.

use std::sync::atomic::{AtomicU32, Ordering};

use sorcerer_leyline_dupes::{
    Def, Level, Params, Report, Section, VALUES_SHARE, exact_sets, mostly_values, report,
    whole_sizes,
};
use sorcerer_leyline_lang::{Hash, similarity};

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

/// The threshold these tests were written for: their scores (3 of 5, 0.7 against 0.4,
/// 59 of 100) are placed around it, whatever the crate ships.
const THRESHOLD: f64 = 0.6;

fn params() -> Params {
    Params {
        threshold: THRESHOLD,
        ..Params::new(20)
    }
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
    assert!(similarity(&a, &c) < THRESHOLD);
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
    assert_eq!(similarity(&a, &b), THRESHOLD);
    let defs = vec![alike("x:a", "a", a), alike("x:b", "b", b)];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["x:a", "x:b"])]
    );
    assert_eq!(r.code.families[0].likeness, Some(THRESHOLD));
}

#[test]
fn just_under_does_not() {
    // 59 in common of 100.
    let (a, b) = (runs(59, &[]), runs(100, &[]));
    assert!(similarity(&a, &b) < THRESHOLD);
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

/// `d` placed in `file` at `index`, inside the definition at `parent`.
fn at(file: u32, index: u32, parent: Option<u32>, d: Def) -> Def {
    Def {
        file,
        index,
        parent,
        ..d
    }
}

/// `d` as a class.
fn class(d: Def) -> Def {
    Def {
        kind: "class".to_string(),
        ..d
    }
}

/// The lines repeated of each family of a section, in order.
fn repeated(section: &Section) -> Vec<u64> {
    section.families.iter().map(|f| f.lines_repeated).collect()
}

#[test]
fn a_method_of_two_copied_classes_is_not_listed() {
    // (a) Two classes that are copies, one method each side: the class family says it.
    let (a, b) = (new_file(), new_file());
    let defs = vec![
        at(
            a,
            0,
            None,
            class(Def {
                size: 5,
                lines: 20,
                ..def("a:C", "C", "Cs", "Cv")
            }),
        ),
        at(a, 1, Some(0), def("a:C.m", "m", "m", "m")),
        at(
            b,
            0,
            None,
            class(Def {
                size: 5,
                lines: 20,
                ..def("b:C", "C", "Cs", "Cv")
            }),
        ),
        at(b, 1, Some(0), def("b:C.m", "m", "m", "m")),
    ];
    for loosest in [Level::Identical, Level::Alike] {
        let r = report(&defs, loosest, &params());
        assert_eq!(
            listed(&r.code, &defs),
            [family(Level::Identical, &["a:C", "b:C"])]
        );
        assert_eq!(repeated(&r.code), [20]);
    }

    // With a copy outside, of the two under equal covers the one in the cover whose
    // address comes first counts: `a:C.m`, of 10 lines, not `b:C.m`, of 14.
    let mut defs = defs;
    defs[3].lines = 14;
    defs.push(Def {
        lines: 12,
        ..def("z:m", "m", "m", "m")
    });
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Identical, &["a:C", "b:C"]),
            family(Level::Identical, &["a:C.m", "b:C.m", "z:m"]),
        ]
    );
    assert_eq!(repeated(&r.code), [20, 10]);
}

/// A class of `post` and `put`, which differ only in a value, with its own runs `own`,
/// its methods of frame `frame`, in a file of its own.
fn client(name: &str, file: u32, from: u32, own: Vec<u64>, frame: &str) -> Vec<Def> {
    let method = |m: &str| Def {
        runs: vec![900, 901],
        ..def(
            &format!("x:{name}.{m}"),
            &format!("{name}{m}"),
            &format!("{name}{m}"),
            frame,
        )
    };
    vec![
        at(
            file,
            from,
            None,
            class(Def {
                size: 5,
                lines: 30,
                runs: own,
                ..def(&format!("x:{name}"), name, name, name)
            }),
        ),
        at(file, from + 1, Some(from), method("post")),
        at(file, from + 2, Some(from), method("put")),
    ]
}

#[test]
fn copies_inside_one_member_of_an_alike_family_are_listed() {
    // (b) The two client classes are alike; inside each, `post` is `put`. The alike
    // family says nothing of two things inside one of its members.
    let file = new_file();
    let mut defs = client("Client", file, 0, runs(20, &[11]), "sync");
    defs.extend(client("AsyncClient", file, 3, runs(20, &[12]), "async"));
    let values = [
        family(Level::Values, &["x:AsyncClient.post", "x:AsyncClient.put"]),
        family(Level::Values, &["x:Client.post", "x:Client.put"]),
    ];
    let r = report(&defs, Level::Values, &params());
    assert_eq!(listed(&r.code, &defs), values);
    assert_eq!(repeated(&r.code), [10, 10]);

    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Alike, &["x:AsyncClient", "x:Client"]),
            values[0].clone(),
            values[1].clone(),
        ]
    );
    assert_eq!(repeated(&r.code), [30, 10, 10]);
    assert_eq!((r.code.definitions, r.code.lines_repeated), (6, 50));
}

#[test]
fn copies_inside_members_of_two_families_count_once_for_each() {
    // (c) A and A2 are renamed copies, B and B2 too, and all four hold one method.
    let mut defs = Vec::new();
    for (name, tree, skeleton) in [
        ("A", "A1", "As"),
        ("A2", "A2", "As"),
        ("B", "B1", "Bs"),
        ("B2", "B2", "Bs"),
    ] {
        let f = new_file();
        defs.push(at(
            f,
            0,
            None,
            class(Def {
                size: 5,
                lines: 20,
                ..def(&format!("x{name}:{name}"), tree, skeleton, "Cv")
            }),
        ));
        defs.push(at(
            f,
            1,
            Some(0),
            def(&format!("x{name}:{name}.shared"), "sh", "sh", "sh"),
        ));
    }
    let shared = family(
        Level::Identical,
        &[
            "xA2:A2.shared",
            "xA:A.shared",
            "xB2:B2.shared",
            "xB:B.shared",
        ],
    );
    // Cut at identical, no family is around them.
    let r = report(&defs, Level::Identical, &params());
    assert_eq!(listed(&r.code, &defs), std::slice::from_ref(&shared));
    assert_eq!(repeated(&r.code), [30]);
    // Cut at names, each class family says one is a copy of the other: two count.
    let r = report(&defs, Level::Names, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Names, &["xA2:A2", "xA:A"]),
            family(Level::Names, &["xB2:B2", "xB:B"]),
            shared.clone(),
        ]
    );
    assert_eq!(repeated(&r.code), [20, 20, 10]);
    assert_eq!(r.code.definitions, 8);
}

/// Two classes alike but not equal, `a:C` holding `inner_a` and `b:C` holding
/// `inner_b`, each in a file of its own.
fn alike_classes(inner_a: Def, inner_b: Def) -> Vec<Def> {
    let (a, b) = (new_file(), new_file());
    vec![
        at(
            a,
            0,
            None,
            class(Def {
                lines: 40,
                ..alike("a:C", "Ca", runs(20, &[11]))
            }),
        ),
        at(a, 1, Some(0), inner_a),
        at(
            b,
            0,
            None,
            class(Def {
                lines: 40,
                ..alike("b:C", "Cb", runs(20, &[12]))
            }),
        ),
        at(b, 1, Some(0), inner_b),
    ]
}

#[test]
fn a_member_under_a_cover_and_one_outside_both_count() {
    // (d) `a:C.m` lies in a member of the class family, `z:m` in none.
    let mut defs = alike_classes(def("a:C.m", "m", "m", "m"), def("b:C.k", "k", "k", "k"));
    defs.push(Def {
        lines: 12,
        ..def("z:m", "m", "m", "m")
    });
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Alike, &["a:C", "b:C"]),
            family(Level::Identical, &["a:C.m", "z:m"]),
        ]
    );
    assert_eq!(repeated(&r.code), [40, 10]);
}

#[test]
fn an_alike_family_around_an_exact_family() {
    // (f) One method in each of two alike classes: the alike family says it.
    let defs = alike_classes(def("a:C.m", "m", "m", "m"), def("b:C.m", "m", "m", "m"));
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["a:C", "b:C"])]
    );
    assert_eq!(repeated(&r.code), [40]);
}

/// An outer class, an inner class in it and a method in that, in a file of its own.
fn three_deep(path: &str, outer: Def, inner: Def) -> Vec<Def> {
    let f = new_file();
    vec![
        at(
            f,
            0,
            None,
            class(Def {
                address: format!("{path}:O"),
                ..outer
            }),
        ),
        at(
            f,
            1,
            Some(0),
            class(Def {
                address: format!("{path}:O.I"),
                ..inner
            }),
        ),
        at(f, 2, Some(1), def(&format!("{path}:O.I.m"), "m", "m", "m")),
    ]
}

#[test]
fn nested_three_deep() {
    // (e) Equal all the way down: the outer family alone.
    let outer = || Def {
        size: 5,
        lines: 30,
        ..def("", "O", "O", "O")
    };
    let inner = || Def {
        size: 5,
        lines: 20,
        ..def("", "I", "I", "I")
    };
    let mut defs = three_deep("a", outer(), inner());
    defs.extend(three_deep("b", outer(), inner()));
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Identical, &["a:O", "b:O"])]
    );
    assert_eq!(repeated(&r.code), [30]);

    // One more copy of the method, outside: the nearest cover is the inner class, and
    // the inner family says one of the two inside it.
    defs.push(Def {
        lines: 12,
        ..def("c:m", "m", "m", "m")
    });
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [
            family(Level::Identical, &["a:O", "b:O"]),
            family(Level::Identical, &["a:O.I.m", "b:O.I.m", "c:m"]),
        ]
    );
    assert_eq!(repeated(&r.code), [30, 10]);

    // Alike outer classes around inner classes that are no copies: the cover of each
    // method is two steps out.
    let outer = |frame: &str, extra: u64| Def {
        size: 30,
        lines: 30,
        ..alike("", frame, runs(20, &[extra]))
    };
    let mut defs = three_deep(
        "a",
        outer("Oa", 11),
        Def {
            size: 5,
            ..def("", "Ia", "Ia", "Ia")
        },
    );
    defs.extend(three_deep(
        "b",
        outer("Ob", 12),
        Def {
            size: 5,
            ..def("", "Ib", "Ib", "Ib")
        },
    ));
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["a:O", "b:O"])]
    );
}

#[test]
fn a_class_is_never_alike_to_a_class_inside_it() {
    // One file: `Shop` holds `Till`, which holds three methods; nothing is repeated.
    let shop = |path: &str, file: u32, shop_frame: &str, till_frame: &str, till_extra: u64| {
        let mut defs = vec![
            at(
                file,
                0,
                None,
                class(Def {
                    size: 5,
                    lines: 19,
                    runs: (1000..1005).collect(),
                    ..def(&format!("{path}:Shop"), shop_frame, shop_frame, shop_frame)
                }),
            ),
            at(
                file,
                1,
                Some(0),
                class(Def {
                    size: 5,
                    lines: 17,
                    runs: vec![till_extra],
                    ..def(
                        &format!("{path}:Shop.Till"),
                        till_frame,
                        till_frame,
                        till_frame,
                    )
                }),
            ),
        ];
        for (i, m) in ["open", "count", "close"].into_iter().enumerate() {
            defs.push(at(
                file,
                2 + i as u32,
                Some(1),
                Def {
                    runs: (i as u64 * 20..i as u64 * 20 + 13).collect(),
                    ..def(
                        &format!("{path}:Shop.Till.{m}"),
                        m,
                        m,
                        &format!("{m}{path}"),
                    )
                },
            ));
        }
        defs
    };
    let defs = shop("shop.py", new_file(), "S", "T", 2000);
    assert_eq!(whole_sizes(&defs)[..2], [100, 95]);
    assert!(code(&defs, Level::Alike).is_empty());

    // Two files, each a class in a class, copies of each other: the outer ones pair.
    let mut defs = shop("a.py", new_file(), "Sa", "Ta", 2000);
    defs.extend(shop("b.py", new_file(), "Sb", "Tb", 3000));
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["a.py:Shop", "b.py:Shop"])]
    );
    assert_eq!(r.code.families[0].likeness, Some(44.0 / 46.0));
}

#[test]
fn a_set_of_equal_definitions_is_taken_whole() {
    // `f` and `g` have one frame and differ by an item; `h` is alike to them. They are
    // one unit: one family, each definition once.
    let defs = vec![
        Def {
            size: 49,
            skeleton: hash("f"),
            tree: hash("f"),
            ..alike("x:f", "v", runs(10, &[11]))
        },
        Def {
            size: 50,
            skeleton: hash("g"),
            tree: hash("g"),
            ..alike("x:g", "v", runs(10, &[11]))
        },
        alike("x:h", "w", runs(10, &[12])),
    ];
    let r = report(&defs, Level::Alike, &params());
    assert_eq!(
        listed(&r.code, &defs),
        [family(Level::Alike, &["x:f", "x:g", "x:h"])]
    );
    let exact: Vec<_> = r.code.families[0].members.iter().map(|m| m.exact).collect();
    assert_eq!(
        exact,
        [Some((1, Level::Values)), Some((1, Level::Values)), None]
    );
    assert_eq!(r.code.definitions, 3);

    // At the exact floor: 19 and 20 items of one frame are one set.
    let defs = vec![
        Def {
            size: 19,
            ..def("x:a", "a", "a", "v")
        },
        Def {
            size: 20,
            ..def("x:b", "b", "b", "v")
        },
    ];
    assert_eq!(
        code(&defs, Level::Values),
        [family(Level::Values, &["x:a", "x:b"])]
    );
    // Both under it: none.
    let defs = vec![
        Def {
            size: 19,
            ..def("x:a", "a", "a", "v")
        },
        Def {
            size: 18,
            ..def("x:b", "b", "b", "v")
        },
    ];
    assert!(code(&defs, Level::Values).is_empty());
}
