use montjoie_lang::{Definition, FileDefs, Hash, Language, address, analyze, parse_address};

fn py() -> &'static Language {
    montjoie_lang::by_name("python").unwrap()
}

fn def<'a>(f: &'a FileDefs, name: &str) -> &'a Definition {
    f.defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
}

const SRC: &str = r#"import os

LIMIT = 10

def top(a):
    def inner():
        pass
    return inner

class Shop:
    rate = 2

    @staticmethod
    def open(x):
        return x

    class Till:
        def ring(self):
            pass

if os.name == "nt":
    def windows_only():
        pass

def top(a, b):
    pass
"#;

#[test]
fn finds_addressable_definitions() {
    let f = analyze(py(), SRC.as_bytes());
    let got: Vec<_> = f
        .defs
        .iter()
        .map(|d| {
            (
                d.name.as_str(),
                d.kind.as_str(),
                d.parent.map(|p| f.defs[p as usize].name.as_str()),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("", "module", None),
            ("LIMIT", "constant", Some("")),
            ("top", "function", Some("")),
            ("Shop", "class", Some("")),
            ("Shop.open", "function", Some("Shop")),
            ("Shop.Till", "class", Some("Shop")),
            ("Shop.Till.ring", "function", Some("Shop.Till")),
            ("top#2", "function", Some("")),
        ]
    );
}

#[test]
fn a_decorated_definition_starts_at_its_decorator() {
    let f = analyze(py(), SRC.as_bytes());
    assert_eq!(def(&f, "Shop.open").start_line, 13); // the @staticmethod line
    assert_eq!(def(&f, "Shop.open").end_line, 15);
}

#[test]
fn a_decorated_class_keeps_its_members() {
    let src = "@dataclass\nclass A:\n    def m(self):\n        pass\n\n    @dec\n    class B:\n        def n(self):\n            pass\n";
    let f = analyze(py(), src.as_bytes());
    assert_eq!(
        f.defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
        ["", "A", "A.m", "A.B", "A.B.n"]
    );
    assert_eq!(def(&f, "A").start_line, 1); // the @dataclass line
    assert_eq!(def(&f, "A.B").start_line, 6); // the @dec line
    assert_eq!(def(&f, "A.B.n").parent, Some(3));
}

#[test]
fn the_module_spans_the_file() {
    let f = analyze(py(), SRC.as_bytes());
    assert_eq!(
        (f.defs[0].start_byte, f.defs[0].end_byte as usize),
        (0, SRC.len())
    );
}

#[test]
fn parse_errors_flag_only_what_they_touch() {
    let f = analyze(py(), b"def ok():\n    return 1\n\ndef broken(:\n    pass\n");
    assert!(f.defs[0].partial);
    assert!(!def(&f, "ok").partial);
}

// Files with nothing to define, and bytes that are not UTF-8, must not panic.
#[test]
fn an_empty_file_is_one_module() {
    for src in [&b""[..], b"# only a comment\n"] {
        let f = analyze(py(), src);
        assert_eq!(f.defs.len(), 1);
        assert_eq!(f.defs[0].kind, "module");
    }
}

#[test]
fn bytes_that_are_not_utf8_do_not_panic() {
    let f = analyze(py(), b"NAME = '\xff\xfe'\n\ndef f():\n    return NAME\n");
    assert_eq!(
        f.defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
        ["", "NAME", "f"]
    );
}

#[test]
fn hashes_print_as_hex() {
    let h = Hash([0xab; 32]);
    assert_eq!(h.to_hex(), "ab".repeat(32));
    assert_eq!(h.short(), "abababababab");
    assert_eq!(Hash::from_hex(&h.to_hex()), Some(h));
    assert_eq!(Hash::from_hex("abc"), None);
}

#[test]
fn addresses_round_trip() {
    assert_eq!(address("a/b.py", ""), "a/b.py");
    assert_eq!(address("a/b.py", "Shop.open"), "a/b.py:Shop.open");
    assert_eq!(parse_address("a/b.py:Shop.open"), ("a/b.py", "Shop.open"));
    assert_eq!(parse_address("a/B.hs:<:>"), ("a/B.hs", "<:>"));
    assert_eq!(parse_address("a/b.py"), ("a/b.py", ""));
}

/// Runs `f` on a thread with a 512 KiB stack; fails if it takes over 30 seconds.
fn on_small_stack_within_30s<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || tx.send(f()).unwrap())
        .unwrap();
    rx.recv_timeout(std::time::Duration::from_secs(30))
        .expect("finishes within 30 seconds on a 512 KiB stack")
}

#[test]
fn deeply_nested_functions_are_analysed_quickly() {
    let nested = |n: usize| {
        let mut src = String::new();
        for i in 0..n {
            src.push_str(&format!("{}def f{i}():\n", " ".repeat(i)));
        }
        src.push_str(&format!("{}pass\n", " ".repeat(n)));
        src
    };
    let src = nested(5_000);
    let start = std::time::Instant::now();
    let defs = on_small_stack_within_30s(move || analyze(py(), src.as_bytes()).defs);
    eprintln!("5,000 nested functions: {:?}", start.elapsed());
    // The grammar's indentation scanner gives up somewhere between 300 and 1,000
    // levels, so this much nesting is a parse error: analysed, partially, and quickly.
    assert_eq!(defs[0].kind, "module");
    assert!(defs[0].partial);
    // Within the scanner's reach, the same shape parses and only `f0` is addressable.
    let names: Vec<(String, bool)> = analyze(py(), nested(300).as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.partial))
        .collect();
    assert_eq!(names, [(String::new(), false), ("f0".to_string(), false)]);
}
