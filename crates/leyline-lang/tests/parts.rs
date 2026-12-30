//! A file cut into parts gives back its exact bytes, in every language, and the id of a
//! part is of its whole bytes however the file was cut.

use sorcerer_leyline_lang::{
    Definition, FileDefs, FileParts, Hash, NotNested, TextId, all, analyze, by_name, one_part,
    parts, whole,
};

/// A small file for each language, with a comment, an odd layout and, where the language
/// has them, definitions inside definitions.
const FILES: &[(&str, &str)] = &[
    (
        "haskell",
        "module Shop where\n\n-- | Rings.\nring :: Int -> Int\nring n =  n + 1\n\nclass Till a where\n  open :: a -> a\n",
    ),
    (
        "javascript",
        "// a shop\nclass Shop {\n  open( ) { return 1 }\n\n  shut() {}\n}\nfunction ring() {}\n",
    ),
    ("json", "{\n  \"a\": 1,\n  \"b\":  { \"c\": [2] }\n}\n"),
    (
        "markdown",
        "before\n\n# One\n\ntext\n\n## Two\n\nmore\n\n# Three\n",
    ),
    (
        "python",
        "import os\n\nclass Shop:\n    rate = 2\n\n    def open(self):  # early\n        def ring(): pass\n        return ring\n\n    class Till:\n        def shut(self): ...\n\ndef top(): pass\n",
    ),
    (
        "rust",
        "//! A shop.\n\n/// The till.\npub struct Till;\n\nimpl Till {\n    // opens\n    fn open( &self) {}\n    fn shut(&self) {}\n}\n\nmod tests {\n    fn rings() {}\n}\n",
    ),
    (
        "toml",
        "# limits\ntop = 1\n\n[shop]\nrate =  2\n\n[shop.till]\nopen = true\n",
    ),
    (
        "tsx",
        "export class Shop { view() { return <p>hi</p>; } }\nexport function Till() { return <b/>; }\n",
    ),
    (
        "typescript",
        "interface Shop { rate: number }\nexport class Till implements Shop {\n  rate = 2;\n  open(): void {}\n}\n",
    ),
];

/// A definition's container, its start and its end.
type Range = (Option<u32>, u32, u32);

fn cut(language: &str, source: &[u8]) -> (FileDefs, FileParts) {
    let lang = by_name(language).unwrap_or_else(|| panic!("no language {language}"));
    let defs = analyze(lang, source);
    let parts = parts(&defs, source).unwrap();
    (defs, parts)
}

fn definition(parent: Option<u32>, start_byte: u32, end_byte: u32) -> Definition {
    Definition {
        name: String::new(),
        kind: "made".to_string(),
        parent,
        start_byte,
        end_byte,
        start_line: 1,
        end_line: 1,
        partial: false,
        shape: Hash([0; 32]),
        skeleton: Hash([0; 32]),
        tree: Hash([0; 32]),
        size: 0,
    }
}

/// The parts of ten bytes, `0123456789`, cut at `ranges`: each a parent, a start and an end.
fn cut_by_hand(ranges: &[Range]) -> Result<FileParts, NotNested> {
    let defs = FileDefs {
        language: "made".to_string(),
        norm_version: 1,
        defs: ranges
            .iter()
            .map(|&(parent, start, end)| definition(parent, start, end))
            .collect(),
    };
    parts(&defs, b"0123456789")
}

#[test]
fn there_is_a_file_here_for_each_language() {
    let here: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
    let languages: Vec<&str> = all().iter().map(|l| l.name).collect();
    assert_eq!(here, languages);
}

#[test]
fn every_part_put_together_is_its_range_of_the_file() {
    for (language, source) in FILES {
        let (defs, parts) = cut(language, source.as_bytes());
        assert!(defs.defs.len() > 2, "{language}: too few definitions");
        assert_eq!(parts.parts.len(), defs.defs.len());
        for (i, d) in defs.defs.iter().enumerate() {
            let range = &source.as_bytes()[d.start_byte as usize..d.end_byte as usize];
            assert_eq!(whole(&parts, i), range, "{language}: {}", d.name);
            assert_eq!(parts.parts[i].text, TextId::of(range), "{language}");
        }
    }
}

#[test]
fn the_file_part_is_the_file() {
    for (language, source) in FILES {
        let (_, parts) = cut(language, source.as_bytes());
        assert_eq!(whole(&parts, 0), source.as_bytes(), "{language}");
    }
}

#[test]
fn a_part_with_no_members_is_one_piece() {
    let (_, parts) = cut("python", b"def f():\n    return 1\n");
    assert_eq!(parts.parts[1].pieces, [b"def f():\n    return 1".to_vec()]);
    assert!(parts.parts[1].members.is_empty());
}

#[test]
fn a_container_has_one_more_piece_than_members() {
    let (_, parts) = cut("python", b"class A:\n    def f(): 1\n    def g(): 2\n");
    let class = &parts.parts[1];
    assert_eq!(class.members, [2, 3]);
    assert_eq!(
        class.pieces,
        [b"class A:\n    ".to_vec(), b"\n    ".to_vec(), Vec::new()]
    );
}

#[test]
fn a_piece_may_hold_any_byte() {
    let source = b"# \x00 \xff\xfe\r\ndef f():\n    return b'\x80'\r\n\x00";
    let (_, parts) = cut("python", source);
    assert_eq!(whole(&parts, 0), source);
}

#[test]
fn a_file_that_does_not_parse_is_given_back_too() {
    let source = b"def f(:\n  class\n\ndef g(): return (\n";
    let (_, parts) = cut("python", source);
    assert_eq!(whole(&parts, 0), source);
}

#[test]
fn an_empty_file_is_one_empty_part() {
    let (_, parts) = cut("python", b"");
    assert_eq!(parts, one_part(b""));
    assert_eq!(whole(&parts, 0), b"");
}

#[test]
fn one_part_is_the_file_uncut() {
    let source = b"anything \x00 at all";
    let parts = one_part(source);
    assert_eq!(parts.parts.len(), 1);
    assert_eq!(parts.parts[0].pieces, [source.to_vec()]);
    assert_eq!(whole(&parts, 0), source);
}

#[test]
fn the_id_of_a_text_does_not_depend_on_how_it_is_cut() {
    let source = b"class A:\n    def f(): 1\n";
    let (_, parts) = cut("python", source);
    assert!(parts.parts.len() > 1);
    assert_eq!(parts.parts[0].text, one_part(source).parts[0].text);
}

/// The id of a text is for good: this one must never change.
#[test]
fn a_text_id_is_pinned() {
    assert_eq!(
        TextId::of(b"fn ring() {}\n").to_hex(),
        "3ff6dedc41784888e241deb6e1c86eeb32b95e5b4413ecfb749659495e35e71c"
    );
    // The id of no bytes is BLAKE3's own, since nothing is mixed in.
    assert_eq!(
        TextId::of(b"").to_hex(),
        "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
    );
}

#[test]
fn ranges_made_by_hand_are_cut_where_they_say() {
    let parts = cut_by_hand(&[
        (None, 0, 10),
        (Some(0), 2, 6),
        (Some(1), 2, 4),
        (Some(0), 6, 6),
    ])
    .unwrap();
    assert_eq!(parts.parts[0].members, [1, 3]);
    assert_eq!(whole(&parts, 0), b"0123456789");
    assert_eq!(whole(&parts, 1), b"2345");
    assert_eq!(whole(&parts, 2), b"23");
    assert_eq!(whole(&parts, 3), b"");
}

#[test]
fn ranges_that_do_not_nest_are_refused() {
    let refused: &[(&[Range], usize)] = &[
        // The first is not the whole file.
        (&[(None, 0, 9)], 0),
        (&[(None, 1, 10)], 0),
        (&[(Some(0), 0, 10)], 0),
        // Past the end of its container, or of the file.
        (&[(None, 0, 10), (Some(0), 2, 5), (Some(1), 4, 6)], 2),
        (&[(None, 0, 10), (Some(0), 8, 11)], 1),
        // Before its container's start.
        (&[(None, 0, 10), (Some(0), 2, 5), (Some(1), 1, 3)], 2),
        // Over the one before it, and out of order.
        (&[(None, 0, 10), (Some(0), 2, 5), (Some(0), 4, 6)], 2),
        (&[(None, 0, 10), (Some(0), 6, 8), (Some(0), 2, 4)], 2),
        // Back to front.
        (&[(None, 0, 10), (Some(0), 5, 3)], 1),
        // No container, itself, or a later one.
        (&[(None, 0, 10), (None, 2, 5)], 1),
        (&[(None, 0, 10), (Some(1), 2, 5)], 1),
        (&[(None, 0, 10), (Some(2), 2, 3), (Some(0), 2, 5)], 1),
        // No definition at all.
        (&[], 0),
    ];
    for (ranges, at) in refused {
        assert_eq!(
            cut_by_hand(ranges),
            Err(NotNested { index: *at }),
            "{ranges:?}"
        );
    }
}

/// Nesting has no limit of its own: nothing here calls itself.
#[test]
fn a_deep_nest_is_put_together() {
    let deep = 100_000u32;
    let source = b"0123456789";
    let ranges: Vec<_> = (0..deep).map(|i| (i.checked_sub(1), 0, 10)).collect();
    let parts = cut_by_hand(&ranges).unwrap();
    assert_eq!(whole(&parts, 0), source);
}
