//! How long recording one save takes, and what the time goes to. Ignored: it asserts nothing
//! about time.
//!
//! Run: `cargo test --release -p sorcerer-leyline-record --test saves -- --ignored --nocapture`

mod common;

use std::time::{Duration, Instant};

use common::{VIEW, held, new_id, open, person};
use sorcerer_leyline_history::{Side, SideFile, match_commit};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Budget, ParsedFile, parse_file, parts};
use sorcerer_leyline_record::{Cause, Change, HandedIn, LocalRecord, Record};

const SAVES: usize = 300;

/// A Rust file of about `lines` lines, of functions and of types with methods. The one body
/// that `edit` changes is in the middle.
fn file(lines: usize, edit: usize) -> String {
    let mut text = String::from("use std::fmt;\n");
    let blocks = lines / 25;
    for n in 0..blocks {
        let more = if n == blocks / 2 { edit } else { 0 };
        text.push_str(&format!(
            "\n/// Counts the things of kind {n}.\nstruct Kind{n} {{\n    count: usize,\n}}\n\n\
             impl Kind{n} {{\n    fn add(&mut self, other: usize) -> usize {{\n        \
             self.count += other * {n};\n        self.count\n    }}\n\n    \
             fn is_empty(&self) -> bool {{\n        self.count == {more}\n    }}\n}}\n\n\
             fn total_{n}(kinds: &[Kind{n}]) -> usize {{\n    let mut total = {n};\n    \
             for kind in kinds {{\n        total += kind.count;\n    }}\n    total\n}}\n"
        ));
    }
    text
}

#[test]
#[ignore = "measures; run in release with --ignored --nocapture"]
fn a_save_is_timed() {
    println!("lines  what                    p50        p99");
    for lines in [100, 1_000, 6_000] {
        let dir = tempfile::tempdir().unwrap();
        let mut record = LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap();
        let first = Instant::now();
        record
            .record_change(testing::grammars(), &save(lines, 0))
            .unwrap();
        let first = first.elapsed();
        let mut whole = Vec::new();
        for n in 1..=SAVES {
            let change = save(lines, n);
            let started = Instant::now();
            let made = record.record_change(testing::grammars(), &change).unwrap();
            whole.push(started.elapsed());
            assert_eq!((made.steps.len(), made.nobodys.len()), (3, 0));
        }
        print(lines, "one save", &mut whole);
        println!("{lines:>5}  the first save          {first:>8.2?}");
        the_parts_of_a_save(lines);
        the_write_alone(lines, dir.path());
        asking(lines, &record);
        let length = std::fs::metadata(dir.path().join("record.db"))
            .unwrap()
            .len();
        println!("{lines:>5}  {SAVES} saves: a file of {length} bytes");
    }
}

fn save(lines: usize, n: usize) -> Change {
    let before = n.checked_sub(1).map(|n| file(lines, n));
    change(before, file(lines, n), n)
}

fn change(before: Option<String>, after: String, n: usize) -> Change {
    Change {
        id: new_id(),
        files: vec![HandedIn {
            path: "src/kinds.rs".to_string(),
            before: held(before.map(String::into)),
            after: Some(after.into()),
        }],
        author: person("Ann"),
        at_unix_ms: n as i64,
        cause: Cause::Saved,
    }
}

/// What an editor asks of a function that was saved 10,000 times and then deleted, and what
/// a change costs that has to look through all of that.
#[test]
#[ignore = "measures; run in release with --ignored --nocapture"]
fn a_long_history_is_timed() {
    const STEPS: usize = 10_000;
    let dir = tempfile::tempdir().unwrap();
    let mut record = LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap();
    let text = |n: usize| format!("fn f() -> usize {{\n    {n}\n}}\n");
    for n in 0..STEPS {
        let before = n.checked_sub(1).map(text);
        record
            .record_change(testing::grammars(), &change(before, text(n), n))
            .unwrap();
    }
    let f = record.definition_at("src/kinds.rs", "f").unwrap().unwrap();
    for count in [100, 1_000, STEPS] {
        timed(&format!("the newest {count} steps"), || {
            let steps = record.history(&f.definition, count).unwrap();
            assert_eq!(steps.len(), count);
        });
    }
    let last = STEPS - 1;
    timed("another tells of the last change", || {
        let again = change(Some(text(last - 1)), text(last), STEPS);
        assert_eq!(
            record
                .record_change(testing::grammars(), &again)
                .unwrap()
                .nobodys,
            []
        );
    });
    let none = change(Some(text(last)), String::new(), STEPS + 1);
    record.record_change(testing::grammars(), &none).unwrap();
    timed("what was deleted from it", || {
        assert_eq!(record.deleted_at("src/kinds.rs").unwrap().len(), 1);
    });
    let mut n = STEPS + 2;
    timed("a change from a text never seen", || {
        n += 1;
        let made =
            record.record_change(testing::grammars(), &change(Some(text(n)), text(2 * n), n));
        assert!(!made.unwrap().nobodys.is_empty());
    });
}

/// A file that parses for the first time, with a change in each of its functions.
#[test]
#[ignore = "measures; run in release with --ignored --nocapture"]
fn a_first_text_that_parses_is_timed() {
    for functions in [3_000, 6_000, 12_000] {
        let dir = tempfile::tempdir().unwrap();
        let mut record = LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap();
        let text = |sign: &str| -> String {
            let one = |n| format!("fn f{n}(a: usize) -> usize {{\n    a {sign} {n}\n}}\n\n");
            (0..functions).map(one).collect()
        };
        let broken = format!("{}fn (\n", text("+"));
        let first = change(None, broken.clone(), 1);
        record.record_change(testing::grammars(), &first).unwrap();
        let whole = change(Some(broken), text("*"), 2);
        let started = Instant::now();
        record.record_change(testing::grammars(), &whole).unwrap();
        let took = started.elapsed();
        println!("{functions} functions that parse at last: {took:.2?}");
    }
}

fn timed(what: &str, mut work: impl FnMut()) {
    let mut times: Vec<Duration> = (0..21)
        .map(|_| {
            let started = Instant::now();
            work();
            started.elapsed()
        })
        .collect();
    times.sort();
    println!(
        "{what:<32} {:>8.2?} (the longest {:.2?})",
        times[10], times[20]
    );
}

fn the_parts_of_a_save(lines: usize) {
    let rust = testing::ready("rust");
    let (mut parse, mut cut, mut matched) = (Vec::new(), Vec::new(), Vec::new());
    for n in 0..SAVES / 3 {
        let (old, new) = (file(lines, n), file(lines, n + 1));
        let parsed = |text| parse_file(rust, text, Budget::unlimited()).unwrap();
        let old = parsed(old.as_bytes());
        let started = Instant::now();
        let new = parsed(new.as_bytes());
        parse.push(started.elapsed());
        let started = Instant::now();
        parts(new.defs(), new.source()).unwrap();
        cut.push(started.elapsed());
        let (old, new) = (side(old), side(new));
        let started = Instant::now();
        match_commit(&old, &new).unwrap();
        matched.push(started.elapsed());
    }
    print(lines, " one parse, of two", &mut parse);
    print(lines, " one cut, of two", &mut cut);
    print(lines, " the match", &mut matched);
}

fn side(parsed: ParsedFile) -> Side {
    Side {
        files: vec![SideFile {
            path: "src/kinds.rs".to_string(),
            parsed,
            lineages: Vec::new(),
        }],
    }
}

/// The least that a write of anything costs: one new author.
fn the_write_alone(lines: usize, dir: &std::path::Path) {
    let mut record = open(dir);
    let mut writes = Vec::new();
    for n in 0..SAVES / 3 {
        let author = person(&format!("Writer {n}"));
        let started = Instant::now();
        record.put_authors(&[author]).unwrap();
        writes.push(started.elapsed());
    }
    print(lines, " the least write", &mut writes);
}

fn asking(lines: usize, record: &LocalRecord) {
    let name = format!("impl Kind{}.is_empty", lines / 25 / 2);
    let (mut at, mut told) = (Vec::new(), Vec::new());
    for _ in 0..SAVES / 3 {
        let started = Instant::now();
        let kept = record
            .definition_at("src/kinds.rs", &name)
            .unwrap()
            .unwrap();
        at.push(started.elapsed());
        let started = Instant::now();
        let steps = record.history(&kept.definition, SAVES + 1).unwrap();
        told.push(started.elapsed());
        assert_eq!(steps.len(), SAVES + 1);
    }
    print(lines, "a definition at a place", &mut at);
    print(lines, "a history of 301 steps", &mut told);
}

fn print(lines: usize, what: &str, times: &mut [Duration]) {
    times.sort();
    let at = |hundredth: usize| times[(times.len() * hundredth / 100).min(times.len() - 1)];
    println!("{lines:>5}  {what:<23} {:>8.2?}   {:>8.2?}", at(50), at(99));
}
