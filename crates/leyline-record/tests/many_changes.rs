//! Many changes in a row, made up from a fixed seed: after each, the record says exactly
//! what the files hold, and at the end every text ever handed in is read back.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Folder, VIEW, new_id, open, person};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, TextId, analyze, for_path};
use sorcerer_leyline_record::{
    Cause, Change, KeptStep, Link, Listing, Record, Recorded, SqliteRecord, Stored,
};

const PATHS: [&str; 6] = [
    "a.py",
    "b.py",
    "shop/a.py",
    "shop/c.rs",
    "notes.txt",
    "d.md",
];

/// A generator of numbers that gives the same ones on every machine.
struct Numbers(u64);

impl Numbers {
    /// One below `n`.
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }
}

/// One definition of a made-up file.
#[derive(Clone)]
struct Piece {
    name: usize,
    body: usize,
    in_a_class: bool,
}

#[derive(Clone, Default)]
struct Source {
    pieces: Vec<Piece>,
    broken: bool,
}

impl Source {
    fn text(&self, path: &str) -> String {
        let mut text: String = self.pieces.iter().map(|piece| piece.text(path)).collect();
        if self.broken {
            text.push_str("def ((\n");
        }
        text
    }
}

impl Piece {
    fn text(&self, path: &str) -> String {
        let Piece { name, body, .. } = self;
        match path.rsplit('.').next().unwrap() {
            "py" if self.in_a_class => format!(
                "class C{name}:\n    def m(self):\n        return {body}\n\n    def n(self): pass\n\n\n"
            ),
            "py" => format!("def f{name}(x):\n    y = x + {body}\n    return y * {body}\n\n\n"),
            "rs" => format!("fn f{name}(x: u8) -> u8 {{\n    x + {body}\n}}\n\n"),
            "md" => format!("# Part {name}\n\nWords {body}.\n\n"),
            _ => format!("{name} {body}\n"),
        }
    }
}

/// Changes one to three files: edits, renames, moves between files and of files, texts that
/// do not parse, deletions.
fn next(
    files: &mut BTreeMap<&'static str, Source>,
    numbers: &mut Numbers,
) -> BTreeSet<&'static str> {
    let mut touched = BTreeSet::new();
    for _ in 0..=numbers.below(3) {
        let path = PATHS[numbers.below(PATHS.len())];
        touched.insert(path);
        let source = files.entry(path).or_default();
        let count = source.pieces.len();
        match numbers.below(10) {
            0..=2 => source.pieces.insert(
                numbers.below(count + 1),
                Piece {
                    name: numbers.below(6),
                    body: numbers.below(9),
                    in_a_class: numbers.below(3) == 0,
                },
            ),
            3 | 4 if count > 0 => source.pieces[numbers.below(count)].body = numbers.below(9),
            5 if count > 0 => source.pieces[numbers.below(count)].name = numbers.below(6),
            6 if count > 0 => {
                let piece = source.pieces.remove(numbers.below(count));
                let to = PATHS[numbers.below(PATHS.len())];
                touched.insert(to);
                files.entry(to).or_default().pieces.push(piece);
            }
            7 => source.broken = !source.broken,
            8 => {
                let source = files.remove(path).unwrap();
                let to = PATHS[numbers.below(PATHS.len())];
                touched.insert(to);
                files.insert(to, source);
            }
            9 => {
                files.remove(path);
            }
            _ => {}
        }
    }
    touched
}

fn many_changes(count: usize) {
    let dir = tempfile::tempdir().unwrap();
    let mut folder = Folder::open(dir.path());
    let look = open(dir.path());
    let mut numbers = Numbers(39);
    let mut sources = BTreeMap::new();
    let mut past = Vec::new();
    let mut handed_in: BTreeSet<TextId> = BTreeSet::new();
    for n in 0..count {
        let touched = next(&mut sources, &mut numbers);
        let texts: Vec<(&str, Option<String>)> = touched
            .iter()
            .map(|path| (*path, sources.get(path).map(|source| source.text(path))))
            .collect();
        // Now and then a file changes behind the record's back.
        if numbers.below(7) == 0 {
            let (path, _) = texts[0];
            folder.there_is(path, &format!("# {n}\n"));
        }
        let given: Vec<(&str, Option<&str>)> = texts
            .iter()
            .map(|(p, text)| (*p, text.as_deref()))
            .collect();
        handed_in.extend(folder.files.values().map(|bytes| TextId::of(bytes)));
        folder.change(&given, &person("Ann"), Cause::Saved);
        handed_in.extend(folder.files.values().map(|bytes| TextId::of(bytes)));
        past.push(folder.last.clone().unwrap());
        if numbers.below(4) == 0 {
            hand_in_again(&mut folder, &look, &past, &mut numbers);
        }
        for (path, _) in &given {
            is_as_the_file(&look, &folder, path, n);
        }
    }
    for text in &handed_in {
        assert!(matches!(look.text(text).unwrap(), Stored::Bytes(_)));
    }
    every_step_has_its_parents(&look);
    println!("{count} changes: {} texts of files", handed_in.len());
}

/// Some of the changes so far, in any order, make nothing when they are handed in again.
/// Nor does the last when another tells of it: that is only a further note.
fn hand_in_again(folder: &mut Folder, look: &SqliteRecord, past: &[Change], numbers: &mut Numbers) {
    let was = look.step_ids().unwrap().len();
    for _ in 0..3 {
        let again = &past[numbers.below(past.len())];
        let made = folder
            .record
            .record_change(testing::grammars(), again)
            .unwrap();
        assert_eq!(made, Recorded::default());
    }
    let mut by_another = past.last().unwrap().clone();
    by_another.id = new_id();
    by_another.author = person("Bob");
    let made = folder
        .record
        .record_change(testing::grammars(), &by_another)
        .unwrap();
    assert_eq!(made.nobodys, []);
    assert_eq!(look.step_ids().unwrap().len(), was, "{by_another:?}");
}

/// The heads of a file are at the names and texts of what it holds, or held when it last
/// parsed.
fn is_as_the_file(record: &impl Record, folder: &Folder, path: &str, n: usize) {
    let heads = record.heads(&VIEW, path).unwrap();
    let Some(bytes) = folder.files.get(path) else {
        // It says that it is gone, or went on at another path.
        assert!(
            heads.is_none_or(|heads| heads.steps.is_empty()),
            "change {n}"
        );
        return;
    };
    let heads = heads.unwrap_or_else(|| panic!("change {n}: {path} has no heads"));
    let file = record.step(&heads.file).unwrap().unwrap();
    assert_eq!(
        file.step.text,
        Some(TextId::of(bytes)),
        "change {n}: {path}"
    );
    let said = record.said(&heads.steps).unwrap();
    let Some(language) = for_path(path) else {
        assert_eq!((heads.steps, heads.parsed), (vec![heads.file], true));
        return;
    };
    let defs = analyze(testing::grammars().ready(language).unwrap(), bytes).defs;
    assert_eq!(heads.parsed, !defs[0].partial, "change {n}: {path}");
    if !heads.parsed {
        return;
    }
    let expected: Vec<(&str, Option<TextId>)> = defs
        .iter()
        .map(|d| {
            let text = &bytes[d.start_byte as usize..d.end_byte as usize];
            (d.name.as_str(), Some(TextId::of(text)))
        })
        .collect();
    let there: Vec<(&str, Option<TextId>)> = said
        .iter()
        .map(|said| (said.place.name.as_str(), said.text))
        .collect();
    assert_eq!(there, expected, "change {n}: {path}");
    assert!(
        said.iter().all(|said| said.place.path == path),
        "change {n}"
    );
    let distinct: BTreeSet<_> = heads.steps.iter().collect();
    assert_eq!(
        distinct.len(),
        heads.steps.len(),
        "change {n}: a step twice"
    );
}

/// And no two living definitions are one.
fn every_step_has_its_parents(record: &impl Listing) {
    let mut living = BTreeSet::new();
    for (view, path) in record.paths_with_heads().unwrap() {
        let heads = record.heads(&view, &path).unwrap().unwrap();
        for step in heads.steps {
            let KeptStep {
                definition, step, ..
            } = record.step(&step).unwrap().unwrap();
            assert!(living.insert(definition), "{:?} is twice", step.place);
        }
    }
    for id in record.step_ids().unwrap() {
        let kept = record.step(&id).unwrap().unwrap();
        let parents = kept.step.parents.as_slice();
        assert!(parents.iter().filter(|p| p.link == Link::Went).count() <= 1);
        for parent in parents {
            assert!(record.step(&parent.step).unwrap().is_some());
        }
    }
}

#[test]
fn every_text_ever_handed_in_is_read_back() {
    many_changes(300);
}

/// Run: `cargo test --release -p sorcerer-leyline-record --test many_changes -- --ignored --nocapture`
#[test]
#[ignore = "5,000 changes, each on the disk before the next: about a minute"]
fn five_thousand_changes() {
    many_changes(5_000);
}
