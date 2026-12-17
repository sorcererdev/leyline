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
#![cfg(unix)]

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
    if not_read == 1 {
        out.push("1 file could not be read, so what changed in it is not shown.".to_string());
    } else if not_read > 1 {
        out.push(format!(
            "{not_read} files could not be read, so what changed in them is not shown."
        ));
    }
    if answer.is_empty() {
        out.push("Nothing differs in the code.".to_string());
        return out;
    }
    let of = |kinds: &[&str]| -> usize {
        answer
            .iter()
            .filter(|i| kinds.contains(&i["change"].as_str().unwrap()))
            .count()
    };
    let clauses = |parts: &[(usize, &str, &str)]| -> Option<String> {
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
    };

    // The file of an item is what stands before the first colon of its address.
    let file_of = |item: &Value| -> String {
        let address = item["address"].as_str().unwrap();
        address.split(':').next().unwrap().to_string()
    };
    let touched: BTreeSet<String> = answer.iter().map(file_of).collect();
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
    out.extend(clauses(&[
        (of(&["added"]), "were added", "was added"),
        (of(&["removed"]), "were removed", "was removed"),
        (
            of(&["body_changed", "identifiers_changed"]),
            "were changed",
            "was changed",
        ),
    ]));
    out.extend(clauses(&[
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
    // The folders by the number of items in them, most first, ties in path order.
    let mut by_folder: BTreeMap<String, usize> = BTreeMap::new();
    for item in answer {
        let file = file_of(item);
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
    out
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
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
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
