//! Python's frame and blank text: the same but for names and values, and the runs of
//! the blank text. Each row is a definition name and two sources that both define it.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{
    Budget, Hash, Idents, LikenessText, Ready, analyze, for_test, likeness_text, normalized_text,
    parse_file, similarity,
};

const LANGUAGE_TOML: &str = include_str!("../../../languages/python/language.toml");
const TAGS_SCM: &str = include_str!("../../../languages/python/tags.scm");
const LIKENESS_TOML: &str = include_str!("../../../languages/python/likeness.toml");

/// The run the tests read runs of, `ALIKE_RUN`'s starting value.
const RUN: usize = 5;

fn py() -> &'static Ready {
    testing::ready("python")
}

/// Python as it is registered but read with no `likeness.toml`.
fn bare() -> Ready {
    for_test("python", testing::ready("python"), LANGUAGE_TOML, TAGS_SCM)
}

fn index(lang: &Ready, name: &str, src: &str) -> usize {
    analyze(lang, src.as_bytes())
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"))
}

/// The frame hash of definition `name` in `src`, and its frame text.
fn frame(name: &str, src: &str) -> (Hash, String) {
    let i = index(py(), name, src);
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    let hash = p.likeness(i, RUN).unwrap().unwrap().frame;
    let text = likeness_text(py(), src.as_bytes(), i, LikenessText::Frame).unwrap();
    (hash, text)
}

/// The runs of definition `name` in `src`, and its blank text.
fn blank(name: &str, src: &str) -> (Vec<u64>, String) {
    let i = index(py(), name, src);
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    let runs = p.likeness(i, RUN).unwrap().unwrap().runs;
    let text = likeness_text(py(), src.as_bytes(), i, LikenessText::Blank).unwrap();
    (runs, text)
}

const FRAME_EQUAL: &[(&str, &str, &str)] = &[
    (
        "f",
        "def f(a, b):\n    c = a + b\n    return c\n",
        "def f(x, y):\n    z = x + y\n    return z\n",
    ),
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return 'b'\n",
    ),
    (
        "f",
        "def f():\n    return \"\"\n",
        "def f():\n    return \"a\"\n",
    ),
    ("f", "def f():\n    return 1\n", "def f():\n    return 22\n"),
    (
        "f",
        "def f():\n    return 1.5\n",
        "def f():\n    return 2.5\n",
    ),
    (
        "f",
        "def f():\n    return b'a'\n",
        "def f():\n    return b'bb'\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x} a\"\n",
        "def f():\n    return f\"{x} b\"\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x}\"\n",
        "def f():\n    return f\"x={x}\"\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x}{y}\"\n",
        "def f():\n    return f\"{x} {y}\"\n",
    ),
    (
        "f",
        "def f():\n    return \"a\\n'b\"\n",
        "def f():\n    return \"c\"\n",
    ),
    (
        "f",
        "def f():\n    return 1_000\n",
        "def f():\n    return 7\n",
    ),
    // A string inside an interpolation is a value of its own.
    (
        "f",
        "def f():\n    return f\"{d['k']}\"\n",
        "def f():\n    return f\"{d['other']}\"\n",
    ),
    // A string holding a quote of the other kind, and one holding braces.
    (
        "f",
        "def f():\n    return 'say \"hi\"'\n",
        "def f():\n    return '{x}'\n",
    ),
];

const FRAME_DIFFERENT: &[(&str, &str, &str)] = &[
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return b'a'\n",
    ),
    (
        "f",
        "def f():\n    return 1\n",
        "def f():\n    return 1.0\n",
    ),
    (
        "f",
        "def f():\n    return True\n",
        "def f():\n    return False\n",
    ),
    (
        "f",
        "def f():\n    return None\n",
        "def f():\n    return 0\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x}\"\n",
        "def f():\n    return f\"{y.z}\"\n",
    ),
    (
        "f",
        "def f():\n    return 'a' 'b'\n",
        "def f():\n    return 'ab'\n",
    ),
    (
        "f",
        "def f(x):\n    return x + 1\n",
        "def f(x):\n    return x - 1\n",
    ),
    (
        "f",
        "def f(a, b):\n    return a + b\n",
        "def f(a, b):\n    return a + a\n",
    ),
    // The mark swallows the literal and nothing else.
    (
        "f",
        "def f():\n    return f\"{d['k']}\"\n",
        "def f():\n    return f\"{d[k]}\"\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x}\"\n",
        "def f():\n    return \"{x}\"\n",
    ),
    (
        "f",
        "def f():\n    return f\"{x}\"\n",
        "def f():\n    return f\"{x}{x}\"\n",
    ),
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return 1\n",
    ),
];

const BLANK_EQUAL: &[(&str, &str, &str)] = &[(
    "f",
    "def f(a, b):\n    return a + b\n",
    "def f(a, b):\n    return a + a\n",
)];

const BLANK_DIFFERENT: &[(&str, &str, &str)] = &[
    (
        "f",
        "def f(x):\n    return x + 1\n",
        "def f(x):\n    return x - 1\n",
    ),
    (
        "f",
        "def f():\n    return True\n",
        "def f():\n    return False\n",
    ),
];

#[test]
fn frame_equal_rows_have_equal_frames() {
    let mut failures = Vec::new();
    for (name, a, b) in FRAME_EQUAL {
        let (ha, ta) = frame(name, a);
        let (hb, tb) = frame(name, b);
        if ha != hb || ta != tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(failures.is_empty(), "rows differ:\n{}", failures.join("\n"));
}

#[test]
fn frame_different_rows_have_different_frames() {
    let mut failures = Vec::new();
    for (name, a, b) in FRAME_DIFFERENT {
        let (ha, ta) = frame(name, a);
        let (hb, tb) = frame(name, b);
        if ha == hb || ta == tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "rows are equal:\n{}",
        failures.join("\n")
    );
}

#[test]
fn blank_equal_rows_have_equal_blank_texts() {
    let mut failures = Vec::new();
    for (name, a, b) in BLANK_EQUAL.iter().chain(FRAME_EQUAL) {
        let (ra, ta) = blank(name, a);
        let (rb, tb) = blank(name, b);
        if ra != rb || ta != tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(failures.is_empty(), "rows differ:\n{}", failures.join("\n"));
}

#[test]
fn blank_different_rows_have_different_blank_texts() {
    let mut failures = Vec::new();
    for (name, a, b) in BLANK_DIFFERENT {
        let (ra, ta) = blank(name, a);
        let (rb, tb) = blank(name, b);
        if ra == rb || ta == tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "rows are equal:\n{}",
        failures.join("\n")
    );
}

#[test]
fn a_string_of_bytes_that_are_not_utf8_is_one_value() {
    let lossy = b"def f():\n    return b'\xff\xfe'\n";
    let plain = b"def f():\n    return b'a'\n";
    let frame = |src: &[u8]| {
        let p = parse_file(py(), src, Budget::unlimited()).unwrap();
        p.likeness(1, RUN).unwrap().unwrap()
    };
    assert_eq!(frame(lossy), frame(plain));
}

#[test]
fn the_texts_of_a_string_and_a_number() {
    let src = "def f(a):\n    return g(a, f\"x={a}\", 2)\n";
    let text = |which| likeness_text(py(), src.as_bytes(), 1, which).unwrap();
    assert_eq!(
        text(LikenessText::Frame),
        r#"(function_definition "def" $self (parameters $1) ":" (block (return_statement "return" (call $2 (argument_list $1 (string @ (string_start ="f") (interpolation "{" $1 "}")) (integer @))))))"#
    );
    assert_eq!(
        text(LikenessText::Blank),
        r#"(function_definition "def" $self (parameters $_) ":" (block (return_statement "return" (call $_ (argument_list $_ (string @ (string_start ="f") (interpolation "{" $_ "}")) (integer @))))))"#
    );
}

#[test]
fn likeness_counts() {
    let src = "def f(a):\n    return g(a, 'x', 2)\n";
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    let l = p.likeness(1, RUN).unwrap().unwrap();
    assert_eq!(l.identifiers, 3, "a, g, a");
    assert_eq!(l.values, 2, "'x', 2");
}

#[test]
fn runs_of_a_short_definition() {
    // (source, blank text, items, runs)
    let rows = [
        ("X = 1\n", r#"(assignment $self "=" (integer @))"#, 3, 1),
        (
            "X = a + 1\n",
            r#"(assignment $self "=" (binary_operator $_ "+" (integer @)))"#,
            5,
            1,
        ),
        (
            "X = a + b + 1\n",
            r#"(assignment $self "=" (binary_operator (binary_operator $_ "+" $_) "+" (integer @)))"#,
            7,
            3,
        ),
    ];
    for (src, text, items, runs) in rows {
        let (got_runs, got_text) = blank("X", src);
        assert_eq!(got_text, text, "{src:?} has {items} items");
        assert_eq!(got_runs.len(), runs, "{src:?}");
    }
    // A run of all of its items when it has fewer: `X = 1` and `Y = 2` are one run.
    assert_eq!(blank("X", "X = 1\n").0, blank("Y", "Y = 2\n").0);
    // A definition with no items at all has one run too.
    let p = parse_file(py(), b"", Budget::unlimited()).unwrap();
    assert_eq!(p.likeness(0, RUN).unwrap().unwrap().runs.len(), 1);
}

#[test]
fn a_class_of_members_only() {
    // Its own text is its header and the place of its member: one run, and no value.
    let src = "class C:\n    def a(self): pass\n";
    let i = index(py(), "C", src);
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    let l = p.likeness(i, RUN).unwrap().unwrap();
    assert_eq!(l.runs.len(), 1, "{:?}", blank("C", src).1);
    assert_eq!(l.values, 0);
}

#[test]
fn runs_are_sorted_and_keep_repeats() {
    let src = "def f():\n    a = 1\n    a = 1\n    a = 1\n    a = 1\n";
    let (runs, _) = blank("f", src);
    assert!(runs.is_sorted());
    let mut distinct = runs.clone();
    distinct.dedup();
    assert!(distinct.len() < runs.len());
}

#[test]
fn a_run_of_three_is_never_a_shingle() {
    // Here the blank text and the `shape` text have the same items.
    let src = "def f():\n    pass\n";
    let p = parse_file(py(), src.as_bytes(), Budget::unlimited()).unwrap();
    let shingles = p.shingles(1).unwrap().unwrap();
    let runs = p
        .likeness(1, sorcerer_leyline_lang::SHINGLE)
        .unwrap()
        .unwrap()
        .runs;
    assert_eq!(runs.len(), shingles.len());
    assert!(runs.iter().all(|r| !shingles.contains(r)));
}

/// A function of `n` statements of several forms, with one more after the `insert_at`th.
fn long_function(n: usize, insert_at: Option<usize>) -> String {
    let mut src = String::from("def f(items, limit):\n");
    for i in 0..n {
        let line = match i % 5 {
            0 => format!("    v{i} = items[{i}] + limit\n"),
            1 => format!(
                "    if v{} > {i}:\n        log.info('big', v{})\n",
                i - 1,
                i - 1
            ),
            2 => format!("    w{i} = [x * 2 for x in items if x]\n"),
            3 => format!("    cache[w{}] = f\"{{limit}}-{i}\"\n", i - 1),
            _ => format!("    total = sum(w{}) / len(items)\n", i - 2),
        };
        src.push_str(&line);
        if insert_at == Some(i) {
            src.push_str("    seen.add(limit)\n");
        }
    }
    src.push_str("    return total\n");
    src
}

#[test]
fn an_inserted_line_keeps_most_runs() {
    let a = long_function(30, None);
    let b = long_function(30, Some(15));
    let (ra, _) = blank("f", &a);
    let (rb, _) = blank("f", &b);
    let score = similarity(&ra, &rb);
    assert!(score >= 0.8, "{score}");
    assert_ne!(frame("f", &a).0, frame("f", &b).0);
}

/// Every source of this file.
fn sources() -> Vec<String> {
    let mut all: Vec<String> = [FRAME_EQUAL, FRAME_DIFFERENT, BLANK_EQUAL, BLANK_DIFFERENT]
        .iter()
        .flat_map(|rows| {
            rows.iter()
                .flat_map(|(_, a, b)| [a.to_string(), b.to_string()])
        })
        .collect();
    all.push(long_function(30, None));
    all.push(long_function(30, Some(15)));
    all
}

#[test]
fn nothing_existing_moves() {
    let without = bare();
    let with = bare().with_likeness(LIKENESS_TOML);
    assert_eq!(
        without.language().data_fingerprint(),
        with.language().data_fingerprint()
    );
    assert_eq!(
        without.language().data_fingerprint(),
        py().language().data_fingerprint()
    );
    for src in sources() {
        let (a, b) = (
            analyze(&without, src.as_bytes()),
            analyze(&with, src.as_bytes()),
        );
        assert_eq!(a.defs.len(), b.defs.len());
        let (pa, pb) = (
            parse_file(&without, src.as_bytes(), Budget::unlimited()).unwrap(),
            parse_file(&with, src.as_bytes(), Budget::unlimited()).unwrap(),
        );
        for (i, (da, db)) in a.defs.iter().zip(&b.defs).enumerate() {
            assert_eq!(
                (da.shape, da.skeleton, da.tree, da.size),
                (db.shape, db.skeleton, db.tree, db.size),
                "{src:?} definition {i}"
            );
            assert_eq!(pa.shingles(i), pb.shingles(i), "{src:?} definition {i}");
            for idents in [Idents::Keep, Idents::Indexed] {
                assert_eq!(
                    normalized_text(&without, src.as_bytes(), i, idents),
                    normalized_text(&with, src.as_bytes(), i, idents),
                );
            }
        }
    }
}

#[test]
fn with_no_literal_kinds_the_frame_is_the_skeleton() {
    let lang = bare();
    for src in sources() {
        let n = analyze(&lang, src.as_bytes()).defs.len();
        for i in 0..n {
            assert_eq!(
                likeness_text(&lang, src.as_bytes(), i, LikenessText::Frame),
                normalized_text(&lang, src.as_bytes(), i, Idents::Indexed),
                "{src:?} definition {i}"
            );
        }
    }
    assert_eq!(
        likeness_text(&lang, b"X = 1\n", 2, LikenessText::Frame),
        None
    );
}

#[test]
fn the_data_files_parse() {
    // (language, a definition holding a literal)
    for (name, src) in [("python", "X = 1\n"), ("haskell", "x = 1\n")] {
        let lang = testing::ready(name);
        assert!(!lang.language().test_paths().is_empty(), "{name}");
        assert_ne!(
            likeness_text(lang, src.as_bytes(), 1, LikenessText::Frame),
            normalized_text(lang, src.as_bytes(), 1, Idents::Indexed),
            "{name} has no literal kinds"
        );
    }
    assert_eq!(
        py().language().test_paths(),
        [
            "tests/",
            "test/",
            "test_*.py",
            "*_test.py",
            "tests.py",
            "conftest.py"
        ]
    );
    assert!(bare().language().test_paths().is_empty());
}

#[test]
fn unknown_keys_in_the_new_files_are_rejected() {
    use sorcerer_leyline_lang::{LikenessConfig, TestsConfig};
    assert!(toml::from_str::<LikenessConfig>(LIKENESS_TOML).is_ok());
    assert!(toml::from_str::<LikenessConfig>("bogus = 1").is_err());
    assert!(toml::from_str::<LikenessConfig>("[[literals]]\nnode = 'string'\nkeeps = []").is_err());
    assert!(toml::from_str::<TestsConfig>("paths = []").is_ok());
    assert!(toml::from_str::<TestsConfig>("paths = []\nbogus = 1").is_err());
}

#[test]
#[should_panic(expected = "likeness.toml")]
fn an_unknown_key_is_an_error_at_load() {
    bare().with_likeness("[[literals]]\nnode = 'string'\nkeeps = []\n");
}

#[test]
#[should_panic(expected = "likeness.toml: literals: the grammar has no node kind \"strin\"")]
fn literal_kinds_are_checked() {
    bare().with_likeness("[[literals]]\nnode = 'strin'\n");
}
