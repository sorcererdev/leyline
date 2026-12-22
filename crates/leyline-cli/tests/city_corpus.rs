//! The map of a change against `changed` and `diff` on real history: httpx between two
//! releases, this repository's own history (the corpus `montjoie`, its old name), and
//! the largest corpus at hand for a report of time and size. Every test is ignored: they
//! need the clones made by `scripts/fetch-corpora.sh`.
//!
//! The corpora are only read. Every store and every output is under `target/city-corpus/`.
//! Only the second test needs the indexer: with `LEYLINE_SCIP_PYTHON` unset it prints why
//! it skips and returns, and with `LEYLINE_REQUIRE_TOOLS` set it fails instead.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test city_corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::Value;

use common::NO_INDEXER;
use common::corpora::{MONTJOIE_COMMIT, corpus, corpus_home, target_dir, under_target};

const RELEASE_FROM: &str = "0.27.0";
const RELEASE_TO: &str = "0.28.1";

/// How many commits before the pinned one this repository's range starts.
const BEHIND: u32 = 30;

/// `target/city-corpus/<name>`, made if missing; the store and the outputs of one corpus.
fn work(name: &str) -> PathBuf {
    let dir = under_target(
        "the work folder",
        &target_dir().join("city-corpus").join(name),
    );
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// How a run of the command ended.
struct Ran {
    code: i32,
    stdout: Vec<u8>,
    stderr: String,
}

/// `leyline -C <repo> --store <store> <args>`, with `LEYLINE_HOME` the corpora's, and the
/// indexer as `indexer` says (a path where none is when `None`).
fn run(
    repo: &Path,
    store: &Path,
    args: &[&str],
    threads: Option<u32>,
    indexer: Option<&std::ffi::OsStr>,
) -> Ran {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_leyline"));
    cmd.env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args);
    match indexer {
        Some(program) => cmd.env("LEYLINE_SCIP_PYTHON", program),
        None => cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER),
    };
    if let Some(n) = threads {
        cmd.env("RAYON_NUM_THREADS", n.to_string());
    }
    let out = cmd.output().expect("run leyline");
    Ran {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The stdout of a run that must succeed.
fn ok(ran: Ran, what: &str) -> Vec<u8> {
    assert_eq!(ran.code, 0, "{what} failed: {}", ran.stderr);
    ran.stdout
}

fn json_of(bytes: &[u8], what: &str) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{what} is not JSON: {e}"))
}

/// Whether two rectangles `[x, y, width, height]` have no area in common: rectangles
/// that share only an edge are disjoint.
fn disjoint(a: &[u64; 4], b: &[u64; 4]) -> bool {
    a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1]
}

/// Whether `inner` lies wholly inside `outer`, the edges included.
fn inside(inner: &[u64; 4], outer: &[u64; 4]) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[0] + inner[2] <= outer[0] + outer[2]
        && inner[1] + inner[3] <= outer[1] + outer[3]
}

fn rect(thing: &Value) -> [u64; 4] {
    let at = thing["at"].as_array().expect("a rectangle");
    assert_eq!(at.len(), 4);
    let mut r = [0; 4];
    for (slot, v) in r.iter_mut().zip(at) {
        *slot = v.as_u64().expect("a whole unit");
    }
    r
}

/// No two things that stand in the same thing overlap, read from the description alone,
/// which holds no link from a thing to what holds it: any two blocks are disjoint; every
/// building lies wholly inside exactly one block; any two buildings are disjoint or one
/// lies wholly inside the other.
fn check_no_overlap(corpus: &str, description: &Value) {
    let blocks: Vec<([u64; 4], &str)> = description["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (rect(b), b["path"].as_str().unwrap()))
        .collect();
    for (i, (a, path_a)) in blocks.iter().enumerate() {
        for (b, path_b) in &blocks[i + 1..] {
            assert!(
                disjoint(a, b),
                "{corpus}: the blocks {path_a} {a:?} and {path_b} {b:?} overlap"
            );
        }
    }
    // Each building is put with the one block it lies in; the blocks being disjoint, a
    // building in two would be of no size.
    let mut held: Vec<Vec<([u64; 4], &str)>> = vec![Vec::new(); blocks.len()];
    for building in description["buildings"].as_array().unwrap() {
        let at = rect(building);
        let address = building["address"].as_str().unwrap();
        let holders: Vec<usize> = (0..blocks.len())
            .filter(|&i| inside(&at, &blocks[i].0))
            .collect();
        assert_eq!(
            holders.len(),
            1,
            "{corpus}: the building {address} {at:?} lies in {} blocks",
            holders.len()
        );
        held[holders[0]].push((at, address));
    }
    // Two buildings are in the same thing only when they are in the same block, so it is
    // enough to compare within each. Sorted by left edge, a building is compared only
    // with those that begin before it ends.
    for group in &mut held {
        group.sort_by_key(|(at, _)| (at[0], at[1]));
        for i in 0..group.len() {
            let (a, name_a) = group[i];
            for &(b, name_b) in &group[i + 1..] {
                if b[0] >= a[0] + a[2] {
                    break;
                }
                assert!(
                    disjoint(&a, &b) || inside(&a, &b) || inside(&b, &a),
                    "{corpus}: the buildings {name_a} {a:?} and {name_b} {b:?} overlap"
                );
            }
        }
    }
}

/// For every item a block or building at its address carries its change, and nothing
/// else carries one. A removed item is carried by a thing drawn as removed, any other by
/// a present thing; a thing drawn as `was` or `carried` carries none.
fn check_changes_are_carried(corpus: &str, description: &Value, answer: &Value) {
    // Where a change is carried, and how many things carry it: (removed, address).
    let mut carried: BTreeMap<(bool, String), (String, u32)> = BTreeMap::new();
    for thing in description["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(description["buildings"].as_array().unwrap())
    {
        let drawn = thing["drawn"].as_str().unwrap();
        let address = thing["address"].as_str().unwrap();
        match thing["change"].as_str() {
            None => {}
            Some(change) => {
                assert!(
                    drawn == "present" || drawn == "removed",
                    "{corpus}: {address} is drawn as {drawn} and carries {change}"
                );
                let entry = carried
                    .entry((drawn == "removed", address.to_string()))
                    .or_insert((change.to_string(), 0));
                assert_eq!(entry.0, change, "{corpus}: {address} carries two changes");
                entry.1 += 1;
            }
        }
    }
    // Exactly one thing carries each address.
    for ((_, address), (_, n)) in &carried {
        assert_eq!(*n, 1, "{corpus}: {n} things carry a change at {address}");
    }
    // Of several items at one address, the first carries.
    let mut wanted = BTreeSet::new();
    for item in answer.as_array().unwrap() {
        let address = item["address"].as_str().unwrap();
        let change = item["change"].as_str().unwrap();
        let key = (change == "removed", address.to_string());
        if !wanted.insert(key.clone()) {
            continue;
        }
        let got = carried
            .get(&key)
            .unwrap_or_else(|| panic!("{corpus}: nothing carries {change} of {address}"));
        assert_eq!(got.0, change, "{corpus}: {address} carries {}", got.0);
    }
    for key in carried.keys() {
        assert!(
            wanted.contains(key),
            "{corpus}: {} carries a change that `changed` does not list (removed: {})",
            key.1,
            key.0
        );
    }
}

/// The sentences of an answer with no path, no working folder and no reach, built from
/// the answer alone: this is the test's own statement of the wording.
fn expected_sentences(answer: &[Value], files: u64, not_read: u64) -> Vec<String> {
    let mut out = Vec::new();
    push_not_read_sentence(&mut out, not_read);
    if answer.is_empty() {
        out.push("Nothing differs in the code.".to_string());
        return out;
    }
    push_total_sentence(&mut out, answer, files);
    push_change_clauses(&mut out, answer);
    push_folders_sentence(&mut out, answer);
    out
}

// The sentence about files that could not be read, when there are any.
fn push_not_read_sentence(out: &mut Vec<String>, not_read: u64) {
    if not_read == 1 {
        out.push("1 file could not be read, so what changed in it is not shown.".to_string());
    } else if not_read > 1 {
        out.push(format!(
            "{not_read} files could not be read, so what changed in them is not shown."
        ));
    }
}

// How many items of the answer have one of these kinds of change.
fn count_of_kinds(answer: &[Value], kinds: &[&str]) -> usize {
    answer
        .iter()
        .filter(|i| kinds.contains(&i["change"].as_str().unwrap()))
        .count()
}

// The file of an item is what stands before the first colon of its address.
fn file_of_item(item: &Value) -> String {
    let address = item["address"].as_str().unwrap();
    address.split(':').next().unwrap().to_string()
}

// How many definitions differ, and in how many of the files.
fn push_total_sentence(out: &mut Vec<String>, answer: &[Value], files: u64) {
    let touched: BTreeSet<String> = answer.iter().map(file_of_item).collect();
    let total = answer.len();
    out.push(if total == 1 {
        format!(
            "1 definition (a function, a class or the like) differs, in {} of {files} files.",
            touched.len()
        )
    } else {
        format!(
            "{total} definitions (functions, classes and the like) differ, in {} of {files} files.",
            touched.len()
        )
    });
}

// Joins the non-empty counts as "a, b and c." with each in its singular or plural wording.
fn clause_sentence(parts: &[(usize, &str, &str)]) -> Option<String> {
    let parts: Vec<String> = parts
        .iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, many, one)| {
            if *n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        })
        .collect();
    match parts.split_last() {
        None => None,
        Some((last, [])) => Some(format!("{last}.")),
        Some((last, first)) => Some(format!("{} and {last}.", first.join(", "))),
    }
}

// The two sentences that count the kinds of change.
fn push_change_clauses(out: &mut Vec<String>, answer: &[Value]) {
    let of = |kinds: &[&str]| -> usize { count_of_kinds(answer, kinds) };
    out.extend(clause_sentence(&[
        (of(&["added"]), "were added", "was added"),
        (of(&["removed"]), "were removed", "was removed"),
        (
            of(&["body_changed", "identifiers_changed"]),
            "were changed",
            "was changed",
        ),
    ]));
    out.extend(clause_sentence(&[
        (
            of(&["moved"]),
            "were moved or renamed with nothing else changed",
            "was moved or renamed with nothing else changed",
        ),
        (
            of(&["references_updated"]),
            "only had names updated",
            "only had names updated",
        ),
        (
            of(&["reordered"]),
            "had their parts put in another order",
            "had its parts put in another order",
        ),
    ]));
}

// The sentence that names the folders with the most items, if there are any.
fn push_folders_sentence(out: &mut Vec<String>, answer: &[Value]) {
    // The folders by the number of items in them, most first, ties in path order.
    let mut by_folder: BTreeMap<String, usize> = BTreeMap::new();
    for item in answer {
        let file = file_of_item(item);
        let folder = file.rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
        *by_folder.entry(folder).or_default() += 1;
    }
    let mut ranked: Vec<(String, usize)> = by_folder.into_iter().collect();
    ranked.sort_by_key(|x| std::cmp::Reverse(x.1));
    let named = |(folder, n): &(String, usize)| {
        let folder = if folder.is_empty() {
            "the top folder"
        } else {
            folder
        };
        format!("{folder} ({n})")
    };
    match ranked.as_slice() {
        [] => {}
        [only] => {
            let folder = &only.0;
            let folder = if folder.is_empty() {
                "the top folder"
            } else {
                folder
            };
            out.push(format!("All of it is in {folder}."));
        }
        [one, two] => out.push(format!(
            "It is in two folders: {} and {}.",
            named(one),
            named(two)
        )),
        [one, two, three, ..] => out.push(format!(
            "The folders with the most are {}, {} and {}.",
            named(one),
            named(two),
            named(three)
        )),
    }
}

/// The map of one range of one corpus against `changed`, and its determinism.
fn hold_what_changed_lists(name: &'static str, a: &str, b: &str) {
    let repo = corpus(name);
    let dir = work(name);
    let store = dir.join("store.db");
    let started = Instant::now();

    let changed = json_of(
        &ok(
            run(&repo, &store, &["changed", a, b, "--json"], None, None),
            "changed",
        ),
        "changed",
    );
    let city_args = ["city", a, b, "--json"];
    let first = ok(run(&repo, &store, &city_args, None, None), "city");
    let again = ok(run(&repo, &store, &city_args, None, None), "city, again");
    let one_thread = ok(
        run(&repo, &store, &city_args, Some(1), None),
        "city, one thread",
    );
    // Judgment 2: the same bytes, run twice and with one thread.
    assert!(first == again, "{name}: city is not the same twice");
    assert!(
        first == one_thread,
        "{name}: city is not the same with RAYON_NUM_THREADS=1"
    );
    let city = json_of(&first, "city");

    assert_eq!(city["version"], 1);
    let answer = &changed["answer"];
    // A map of nothing would pass every check below.
    assert!(!answer.as_array().unwrap().is_empty(), "{name}: no item");
    assert!(
        !city["blocks"].as_array().unwrap().is_empty(),
        "{name}: no block"
    );
    assert!(
        !city["buildings"].as_array().unwrap().is_empty(),
        "{name}: no building"
    );
    // `changes` is `changed`'s answer.
    assert_eq!(
        &city["changes"], answer,
        "{name}: changes differ from answer"
    );
    // Judgment 1.
    check_changes_are_carried(name, &city, answer);
    check_no_overlap(name, &city);
    // Judgment 6: every number in the sentences is a count of `changed`'s answer and of
    // the two counts of files.
    let files = city["files"].as_u64().unwrap();
    let not_read = city["files_not_read"].as_u64().unwrap();
    // `files` (the T of "in F of T files") is the one number taken on trust: `changed`
    // states no count of files read, so it cannot be counted again. It is bounded: the
    // files that hold items are among those read, and the unread are not more than all.
    let holding: BTreeSet<&str> = answer
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["address"].as_str().unwrap().split(':').next().unwrap())
        .collect();
    assert!(
        files >= holding.len() as u64,
        "{name}: {files} files, but {} hold items",
        holding.len()
    );
    assert!(not_read <= files, "{name}: more files unread than files");
    assert_eq!(
        Some(not_read),
        changed["files_not_read"].as_u64(),
        "{name}: files_not_read differs from changed's"
    );
    let sentences: Vec<String> = city["sentences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        sentences,
        expected_sentences(answer.as_array().unwrap(), files, not_read),
        "{name}: the sentences differ from the counts of changed"
    );
    assert!(city["reach"].is_null(), "{name}: reach without --deps");

    println!(
        "{name} {a}..{b}: {} items, {} blocks, {} buildings, {} districts, {} files, {:.1}s",
        answer.as_array().unwrap().len(),
        city["blocks"].as_array().unwrap().len(),
        city["buildings"].as_array().unwrap().len(),
        city["districts"].as_array().unwrap().len(),
        files,
        started.elapsed().as_secs_f64()
    );
}

/// The description holds what `changed` lists, and no more (judgments 1, 2 and 6 and the
/// geometry), on httpx between two releases and on the last thirty commits of this
/// repository's history. No indexer runs.
#[test]
#[ignore]
fn the_map_holds_what_changed_lists() {
    hold_what_changed_lists("httpx", RELEASE_FROM, RELEASE_TO);
    // The range is the thirty commits before the pinned one, and the pinned one.
    let from = format!("{MONTJOIE_COMMIT}~{BEHIND}");
    hold_what_changed_lists("montjoie", &from, MONTJOIE_COMMIT);
}

/// The lines of the code: each with its number at `A` and at `B`, and its text.
struct CodeLine {
    a: Option<u64>,
    b: Option<u64>,
    text: String,
}

fn code_lines(entry: &Value) -> Vec<CodeLine> {
    entry["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("no lines: {entry}"))
        .iter()
        .map(|line| CodeLine {
            a: line["a"].as_u64(),
            b: line["b"].as_u64(),
            text: line["text"].as_str().unwrap().to_string(),
        })
        .collect()
}

/// One definition as `defs --json` gives it.
struct Defined {
    path: String,
    start_byte: usize,
    end_byte: usize,
    start_line: u64,
    end_line: u64,
}

/// The definitions of a revision by address, and the addresses each one holds directly.
/// `defs` gives no parent: in this corpus, whose definitions nest as their text does, a
/// definition's parent is the smallest other definition of its file whose bytes hold its
/// bytes; of one span, the one outside is the one whose address is a prefix of the other's.
struct Revision {
    rev: String,
    defs: BTreeMap<String, Defined>,
    held: BTreeMap<String, Vec<String>>,
}

fn revision(repo: &Path, store: &Path, rev: &str) -> Revision {
    let listed = json_of(
        &ok(
            run(repo, store, &["defs", "--at", rev, "--json"], None, None),
            "defs",
        ),
        "defs",
    );
    let mut defs = BTreeMap::new();
    for d in listed["definitions"].as_array().unwrap() {
        let number = |key: &str| d[key].as_u64().unwrap();
        let address = d["address"].as_str().unwrap().to_string();
        let defined = Defined {
            path: d["path"].as_str().unwrap().to_string(),
            start_byte: number("start_byte") as usize,
            end_byte: number("end_byte") as usize,
            start_line: number("start_line"),
            end_line: number("end_line"),
        };
        assert!(
            defs.insert(address.clone(), defined).is_none(),
            "{rev}: two definitions at {address}"
        );
    }
    assert_spans_chain(rev, &defs);
    let mut held: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (address, d) in &defs {
        let size = |o: &Defined| o.end_byte - o.start_byte;
        let holders: Vec<(&String, &Defined)> = defs
            .iter()
            .filter(|(other, o)| {
                *other != address
                    && o.path == d.path
                    && o.start_byte <= d.start_byte
                    && d.end_byte <= o.end_byte
                    && (size(o) > size(d) || (size(o) == size(d) && is_outer(other, address)))
            })
            .collect();
        let Some(smallest) = holders.iter().map(|(_, o)| size(o)).min() else {
            continue;
        };
        let nearest: Vec<&String> = holders
            .iter()
            .filter(|(_, o)| size(o) == smallest)
            .map(|(other, _)| *other)
            .collect();
        let at: Vec<&String> = nearest
            .iter()
            .copied()
            .filter(|c| nearest.iter().all(|o| o == c || is_outer(o, c)))
            .collect();
        assert_eq!(at.len(), 1, "{rev}: {address} has no one parent: {at:?}");
        held.entry(at[0].clone()).or_default().push(address.clone());
    }
    Revision {
        rev: rev.to_string(),
        defs,
        held,
    }
}

/// Whether the address `outer` is outside `inner` when both have one span: a proper prefix
/// of it, followed in `inner` by `:` or `.`.
fn is_outer(outer: &str, inner: &str) -> bool {
    inner.len() > outer.len()
        && inner.starts_with(outer)
        && matches!(inner.as_bytes()[outer.len()], b':' | b'.')
}

/// Definitions of one path and one span must stand in a chain, each outside the next: two
/// of them with neither outside the other leave no order, and none is guessed.
fn assert_spans_chain(rev: &str, defs: &BTreeMap<String, Defined>) {
    let mut spans: BTreeMap<(&str, usize, usize), Vec<&String>> = BTreeMap::new();
    for (address, d) in defs {
        spans
            .entry((&d.path, d.start_byte, d.end_byte))
            .or_default()
            .push(address);
    }
    for group in spans.values() {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                assert!(
                    is_outer(a, b) || is_outer(b, a),
                    "{rev}: {a} and {b} have one span and neither is outside the other"
                );
            }
        }
    }
}

/// The bytes of `path` at `rev`, as git gives them.
fn git_show(repo: &Path, rev: &str, path: &str) -> Vec<u8> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["show", &format!("{rev}:{path}")])
        .output()
        .expect("run git");
    assert!(out.status.success(), "git show {rev}:{path} failed");
    out.stdout
}

/// The own text of the definition at `address`, made from the file's bytes by the rules
/// of "The code" in `docs/json.md`: from its first byte, with the spaces and tabs before
/// it when nothing else stands there, to its last; one final line feed makes no line; of
/// each definition it holds directly, the lines after the first are left out, unless one
/// is the first line of another it holds directly.
fn own_text(repo: &Path, at: &Revision, address: &str, files: &mut FileCache) -> String {
    let d = at
        .defs
        .get(address)
        .unwrap_or_else(|| panic!("{}: no definition at {address}", at.rev));
    let bytes = files
        .entry((at.rev.clone(), d.path.clone()))
        .or_insert_with(|| git_show(repo, &at.rev, &d.path));
    let blank = bytes[..d.start_byte]
        .iter()
        .rev()
        .take_while(|&&c| c == b' ' || c == b'\t')
        .count();
    let from = d.start_byte - blank;
    let from = if from == 0 || bytes[from - 1] == b'\n' {
        from
    } else {
        d.start_byte
    };
    let whole = String::from_utf8_lossy(&bytes[from..d.end_byte]).into_owned();
    let whole = whole.strip_suffix('\n').unwrap_or(&whole);
    let held: Vec<&Defined> = at
        .held
        .get(address)
        .map(|list| list.iter().map(|a| &at.defs[a]).collect())
        .unwrap_or_default();
    let kept: Vec<&str> = (d.start_line..)
        .zip(whole.split('\n'))
        .filter(|(n, _)| {
            held.iter().any(|h| h.start_line == *n)
                || !held.iter().any(|h| *n > h.start_line && *n <= h.end_line)
        })
        .map(|(_, line)| line)
        .collect();
    kept.join("\n")
}

type FileCache = BTreeMap<(String, String), Vec<u8>>;

/// The text of the lines of an entry that have a number at one end; `None` when none has.
fn at_end(lines: &[CodeLine], end: impl Fn(&CodeLine) -> Option<u64>) -> Option<String> {
    let kept: Vec<&str> = lines
        .iter()
        .filter(|l| end(l).is_some())
        .map(|l| l.text.as_str())
        .collect();
    (!kept.is_empty()).then(|| kept.join("\n"))
}

/// The code of every item is what the files hold at the revisions named, cut by the
/// definition's own bytes (judgment 1), and the two ends of a change compared give back
/// each end's text (judgment 2), on httpx between two releases. No indexer runs.
#[test]
#[ignore]
fn the_code_is_what_the_files_hold_on_httpx() {
    let repo = corpus("httpx");
    let store = work("httpx-code").join("store.db");
    let (a, b) = (RELEASE_FROM, RELEASE_TO);
    let city = json_of(
        &ok(
            run(&repo, &store, &["city", a, b, "--json"], None, None),
            "city",
        ),
        "city",
    );
    let changes = city["changes"].as_array().unwrap();
    let code = city["code"].as_array().expect("the code is carried");
    assert_eq!(code.len(), changes.len());
    assert!(!changes.is_empty(), "httpx: no item");
    let (at_a, at_b) = (revision(&repo, &store, a), revision(&repo, &store, b));
    let mut files = FileCache::new();
    let (mut compared, mut two) = (0, 0);
    for (item, entry) in changes.iter().zip(code) {
        let address = item["address"].as_str().unwrap();
        let change = item["change"].as_str().unwrap();
        // Which text, as "The code" says.
        let (from_a, from_b) = match change {
            "removed" => (Some(address), None),
            "body_changed" | "identifiers_changed" | "references_updated" => (
                Some(item["from"].as_str().unwrap_or(address)),
                Some(address),
            ),
            _ => (None, Some(address)),
        };
        let lines = code_lines(entry);
        let expected_a = from_a.map(|x| own_text(&repo, &at_a, x, &mut files));
        let expected_b = from_b.map(|x| own_text(&repo, &at_b, x, &mut files));
        assert_eq!(
            at_end(&lines, |l| l.a),
            expected_a,
            "httpx: {change} {address} at {a}"
        );
        assert_eq!(
            at_end(&lines, |l| l.b),
            expected_b,
            "httpx: {change} {address} at {b}"
        );
        if matches!(change, "moved" | "reordered") {
            assert!(lines.iter().all(|l| l.a.is_none()), "httpx: {address}");
        }
        compared += 1;
        two += usize::from(from_a.is_some() && from_b.is_some());
    }
    println!("httpx {a}..{b}: the code of {compared} items compared, {two} of them of two texts");
}

/// With `--no-code` the description and the page hold no source text (judgment 4), on
/// httpx between two releases. No indexer runs.
#[test]
#[ignore]
fn no_code_holds_no_source_on_httpx() {
    const NOTE: &str = "The code was left out (--no-code).";
    let repo = corpus("httpx");
    let dir = work("httpx-no-code");
    let store = dir.join("store.db");
    let (a, b) = (RELEASE_FROM, RELEASE_TO);
    let described = |args: &[&str]| -> Vec<u8> {
        let mut all = vec!["city", a, b];
        all.extend_from_slice(args);
        ok(run(&repo, &store, &all, None, None), "city")
    };
    let mut with = json_of(&described(&["--json"]), "city");
    let without_text = described(&["--no-code", "--json"]);
    let mut without = json_of(&without_text, "city, --no-code");
    assert!(without.get("code").is_none(), "httpx: code with --no-code");
    let notes = without["notes"].as_array().unwrap();
    assert_eq!(notes.last().and_then(Value::as_str), Some(NOTE));
    let code = with
        .as_object_mut()
        .unwrap()
        .remove("code")
        .expect("the code is carried");
    without["notes"].as_array_mut().unwrap().pop();
    assert!(
        with == without,
        "httpx: the descriptions differ but for the code"
    );
    // The lines of the code long enough that no other text holds them by chance, and
    // that the description holds nowhere but in its code (a line that is a name alone
    // may be part of an address).
    let elsewhere = serde_json::to_string(&with).unwrap();
    let (mut texts, mut set_aside) = (BTreeSet::new(), 0);
    for line in code.as_array().unwrap().iter().flat_map(code_lines) {
        let text = line.text.trim().to_string();
        if text.len() < 16 {
            continue;
        }
        if elsewhere.contains(&text) || elsewhere.contains(&escape(&text)) {
            set_aside += 1;
        } else {
            texts.insert(text);
        }
    }
    assert!(!texts.is_empty());

    let out = dir.join("no-code-page");
    let out_arg = out.to_str().unwrap();
    described(&["--no-code", "--out", out_arg]);
    let page = std::fs::read_to_string(out.join("city.html")).unwrap();
    let json_text = String::from_utf8(without_text).unwrap();
    for text in &texts {
        // As it is, as written in the JSON, and as the page escapes it.
        let escaped = escape(text);
        let in_page = escaped.replace('<', "\\u003c");
        for (name, held) in [("the description", &json_text), ("the page", &page)] {
            assert!(
                !held.contains(text.as_str()) && !held.contains(&escaped),
                "httpx: {name} holds {text}"
            );
        }
        assert!(!page.contains(&in_page), "httpx: the page holds {text}");
    }
    println!(
        "httpx {a}..{b}: {} lines of code looked for and not found ({set_aside} lines that the description holds elsewhere set aside)",
        texts.len()
    );
}

/// `text` as JSON writes it inside a string.
fn escape(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap();
    quoted[1..quoted.len() - 1].to_string()
}

/// Whether a test that needs `what` goes on without it: no when `LEYLINE_REQUIRE_TOOLS`
/// is set (it fails), else it prints why it skips.
fn skip(test: &str, what: &str, why: &str) {
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} needs {what} and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: skipped: {why}");
}

/// The addresses under each cause, and the unattributed, of a list of causes.
fn reached(
    causes: &Value,
    unattributed: &Value,
    key: Option<&str>,
) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let address = |v: &Value| match key {
        Some(key) => v[key].as_str().unwrap().to_string(),
        None => v.as_str().unwrap().to_string(),
    };
    let mut by_cause = BTreeMap::new();
    for cause in causes.as_array().unwrap() {
        let mut list: Vec<String> = cause["definitions"]
            .as_array()
            .unwrap()
            .iter()
            .map(address)
            .collect();
        list.sort();
        if !list.is_empty() {
            by_cause.insert(cause["cause"].as_str().unwrap().to_string(), list);
        }
    }
    let mut rest: Vec<String> = unattributed
        .as_array()
        .unwrap()
        .iter()
        .map(address)
        .collect();
    rest.sort();
    (by_cause, rest)
}

/// What is lit is what `diff` lists, and every one of them is a present thing of the
/// map (judgment 5), on httpx between two releases, with the real indexer.
#[test]
#[ignore]
fn what_is_lit_is_what_diff_lists_on_httpx() {
    let test = "what_is_lit_is_what_diff_lists_on_httpx";
    let Some(program) = std::env::var_os("LEYLINE_SCIP_PYTHON") else {
        skip(test, "the indexer", "LEYLINE_SCIP_PYTHON is not set");
        return;
    };
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = sorcerer_leyline_deps::config_of(python).expect("python has deps.toml");
    if let Err(e) = sorcerer_leyline_deps::find(config) {
        skip(test, "the indexer", &e.reason());
        return;
    }
    let repo = corpus("httpx");
    let store = work("httpx-deps").join("store.db");
    let with = Some(program.as_os_str());

    let diff = json_of(
        &ok(
            run(
                &repo,
                &store,
                &["diff", RELEASE_FROM, RELEASE_TO, "--json"],
                None,
                with,
            ),
            "diff",
        ),
        "diff",
    );
    let city = json_of(
        &ok(
            run(
                &repo,
                &store,
                &["city", RELEASE_FROM, RELEASE_TO, "--deps", "--json"],
                None,
                with,
            ),
            "city --deps",
        ),
        "city --deps",
    );
    let through = &diff["through_dependency"];
    assert!(through.is_object(), "diff has no through_dependency");
    let (listed, listed_rest) = reached(
        &through["causes"],
        &through["unattributed"],
        Some("address"),
    );
    let reach = &city["reach"];
    assert!(reach.is_object(), "city --deps has no reach");
    let (lit, lit_rest) = reached(&reach["causes"], &reach["unattributed"], None);
    assert!(!lit.is_empty(), "no cause is lit");
    assert!(
        lit.values().any(|list| !list.is_empty()),
        "no address is lit under a cause"
    );
    assert_eq!(
        lit, listed,
        "the definitions under each cause differ from diff's"
    );
    assert_eq!(lit_rest, listed_rest, "the unattributed differ from diff's");

    // Every one of them is a present thing of the map.
    let present: BTreeSet<&str> = city["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .chain(city["buildings"].as_array().unwrap())
        .filter(|t| t["drawn"] == "present")
        .map(|t| t["address"].as_str().unwrap())
        .collect();
    let mut count = 0;
    for address in lit.values().flatten().chain(&lit_rest) {
        count += 1;
        assert!(
            present.contains(address.as_str()),
            "{address} is lit but not a present thing"
        );
    }
    println!(
        "{test}: {} causes, {} unattributed, {count} lit",
        lit.len(),
        lit_rest.len()
    );
}

/// A report only: the time and the size of the map of the largest corpus at hand.
#[test]
#[ignore]
fn the_time_and_the_size_on_the_largest_corpus_at_hand() {
    let test = "the_time_and_the_size_on_the_largest_corpus_at_hand";
    let (a, b) = ("5.1b1", "5.1");
    let repo = target_dir().join("corpora").join("django");
    if !repo.join(".git").exists() {
        eprintln!("{test}: skipped: {} is not there", repo.display());
        return;
    }
    let tags = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["tag", "--list", a, b])
        .env("GIT_CONFIG_GLOBAL", common::empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("run git");
    let tags = String::from_utf8_lossy(&tags.stdout).into_owned();
    if !(tags.lines().any(|t| t == a) && tags.lines().any(|t| t == b)) {
        eprintln!("{test}: skipped: the clone of django lacks the tags {a} and {b}");
        return;
    }
    let dir = work("django");
    let store = dir.join("store.db");
    let out = dir.join("out");
    if out.exists() {
        std::fs::remove_dir_all(&out).unwrap();
    }
    // The history is indexed by the first question; the time is of the second.
    let indexing = Instant::now();
    let changed = json_of(
        &ok(
            run(&repo, &store, &["changed", a, b, "--json"], None, None),
            "changed",
        ),
        "changed",
    );
    let indexed = indexing.elapsed();
    let out_arg = out.to_string_lossy().into_owned();
    let started = Instant::now();
    let said = ok(
        run(
            &repo,
            &store,
            &["city", a, b, "--out", &out_arg],
            None,
            None,
        ),
        "city --out",
    );
    let took = started.elapsed();
    let said = String::from_utf8_lossy(&said).into_owned();
    assert_eq!(said.lines().count(), 2, "stdout is two lines: {said}");

    let html = std::fs::metadata(out.join("city.html")).unwrap().len();
    let data = std::fs::read(out.join("city.json")).unwrap();
    let city = json_of(&data, "city.json");
    println!(
        "{test}: changed (with the history indexed) {:.1}s; city {a} {b} --out: {:.2}s; \
         city.html {html} bytes; city.json {} bytes; {} items, {} blocks, {} buildings",
        indexed.as_secs_f64(),
        took.as_secs_f64(),
        data.len(),
        changed["answer"].as_array().unwrap().len(),
        city["blocks"].as_array().unwrap().len(),
        city["buildings"].as_array().unwrap().len()
    );
}
