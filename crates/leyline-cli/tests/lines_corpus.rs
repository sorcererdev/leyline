//! The lines of the city proven on a real project, httpx between two releases, with the
//! real indexer (design "Exact lines in the city", "How it is proven"): the lines into a
//! definition start at its users, every sum is the sum of its rows, every chain of the
//! reach ends at its cause along rows of the description, two runs give the same bytes,
//! and with a path no row names a thing that is not drawn.
//!
//! Every test on httpx is ignored: they need `target/corpora/httpx`
//! (`scripts/fetch-corpora.sh`) and the program `LEYLINE_SCIP_PYTHON` names. Without the
//! indexer a test says why and returns; with `LEYLINE_REQUIRE_TOOLS` set it fails
//! instead. The corpus is only read: the one store the tests share is under
//! `target/lines-corpus/httpx/`, emptied once in each run of this file, so that the
//! indexer runs on each release once, and the tests take one lock, one at a time. The
//! description between the two releases is made once in a run and read by every test.
//!
//! The checks are plain functions of a description. One test that is not ignored runs
//! each of them on a small tree with the stand-in indexer.
//!
//! Run: `scripts/fetch-corpora.sh && LEYLINE_SCIP_PYTHON=... cargo test --release -p sorcerer-leyline --test lines_corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use serde_json::Value;
use sorcerer_leyline_deps::testing::{At, FakeIndex};

use common::History;
use common::corpora::{corpus, corpus_home, target_dir, under_target};

const RELEASE_FROM: &str = "0.27.0";
const RELEASE_TO: &str = "0.28.1";

/// The path of the narrowed city.
const PATH: &str = "httpx/_transports";

/// How many definitions are asked `users`.
const SAMPLE: usize = 200;

/// How many entries of a difference a message lists.
const SHOWN: usize = 20;

// ---------------------------------------------------------------------------------------
// A description, read for the checks.
// ---------------------------------------------------------------------------------------

/// A thing of a description, by its number: `blocks`, then `buildings`.
struct Thing {
    address: String,
    present: bool,
    block: bool,
    /// The number and the path of the present block of its file, when there is one.
    file: Option<(usize, String)>,
}

/// A row of `between`: the numbers of its two ends, then uses, call, inherits, other,
/// import and implied.
struct Row {
    from: usize,
    to: usize,
    n: [u64; 6],
}

/// A description and what the checks read of it.
struct Described<'a> {
    what: String,
    v: &'a Value,
    things: Vec<Thing>,
    /// The language of each block, by its number.
    languages: Vec<String>,
    rows: Vec<Row>,
    left_out: u64,
}

fn json_of(bytes: &[u8], what: &str) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{what} is not JSON: {e}"))
}

/// The whole numbers of a row of `width`, which must be an array of them.
fn numbers(row: &Value, width: usize, what: &str) -> Vec<u64> {
    let list = row
        .as_array()
        .unwrap_or_else(|| panic!("{what}: {row} is not a row"));
    assert_eq!(list.len(), width, "{what}: {row} is not a row of {width}");
    list.iter()
        .map(|n| {
            n.as_u64()
                .unwrap_or_else(|| panic!("{what}: {row} holds {n}, not a whole number"))
        })
        .collect()
}

fn strings(list: &Value, what: &str) -> Vec<String> {
    list.as_array()
        .unwrap_or_else(|| panic!("{what}: {list} is not a list"))
        .iter()
        .map(|s| {
            s.as_str()
                .unwrap_or_else(|| panic!("{what}: {s}"))
                .to_string()
        })
        .collect()
}

/// The addresses of the things of a description, by number: `blocks`, then `buildings`,
/// outlines counted (as `tests/city.rs` gives them).
fn things(v: &Value) -> Vec<String> {
    ["blocks", "buildings"]
        .iter()
        .flat_map(|key| v[*key].as_array().unwrap().clone())
        .map(|t| t["address"].as_str().unwrap().to_string())
        .collect()
}

impl<'a> Described<'a> {
    fn read(v: &'a Value, what: &str) -> Described<'a> {
        let lines = &v["lines"];
        assert!(lines.is_object(), "{what}: lines is {lines}");
        let blocks = v["blocks"].as_array().unwrap();
        let buildings = v["buildings"].as_array().unwrap();
        let addresses = things(v);
        let drawn: Vec<bool> = blocks
            .iter()
            .chain(buildings)
            .map(|t| t["drawn"] == "present")
            .collect();
        // The present blocks by path: the file of a building is the longest of them that
        // its address begins with, followed by a colon.
        let by_path: HashMap<&str, usize> = blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| drawn[*i])
            .map(|(i, b)| (b["path"].as_str().unwrap(), i))
            .collect();
        let file_of = |address: &str| -> Option<(usize, String)> {
            address
                .match_indices(':')
                .filter_map(|(at, _)| {
                    let path = &address[..at];
                    by_path.get(path).map(|&n| (n, path.to_string()))
                })
                .next_back()
        };
        let things = addresses
            .into_iter()
            .enumerate()
            .map(|(i, address)| {
                let block = i < blocks.len();
                let file = if !drawn[i] {
                    None
                } else if block {
                    Some((i, blocks[i]["path"].as_str().unwrap().to_string()))
                } else {
                    file_of(&address)
                };
                Thing {
                    address,
                    present: drawn[i],
                    block,
                    file,
                }
            })
            .collect();
        let rows = lines["between"]
            .as_array()
            .unwrap_or_else(|| panic!("{what}: between is {}", lines["between"]))
            .iter()
            .map(|row| {
                let n = numbers(row, 8, what);
                Row {
                    from: n[0] as usize,
                    to: n[1] as usize,
                    n: [n[2], n[3], n[4], n[5], n[6], n[7]],
                }
            })
            .collect();
        Described {
            what: what.to_string(),
            v,
            things,
            languages: blocks
                .iter()
                .map(|b| b["language"].as_str().unwrap().to_string())
                .collect(),
            rows,
            left_out: lines["left_out"]
                .as_u64()
                .unwrap_or_else(|| panic!("{what}: left_out is {}", lines["left_out"])),
        }
    }

    fn address(&self, n: usize) -> &str {
        &self.things[n].address
    }

    /// The number of each present thing, by its address.
    fn present(&self) -> HashMap<&str, usize> {
        self.things
            .iter()
            .enumerate()
            .filter(|(_, t)| t.present)
            .map(|(i, t)| (t.address.as_str(), i))
            .collect()
    }

    /// The rows of `between` by the addresses of their ends.
    fn rows_by_address(&self) -> BTreeMap<(String, String), [u64; 6]> {
        self.rows
            .iter()
            .map(|r| {
                let key = (
                    self.address(r.from).to_string(),
                    self.address(r.to).to_string(),
                );
                (key, r.n)
            })
            .collect()
    }

    /// The rows of `between` by the numbers of their ends.
    fn rows_by_number(&self) -> BTreeMap<(usize, usize), [u64; 6]> {
        self.rows.iter().map(|r| ((r.from, r.to), r.n)).collect()
    }

    /// The addresses of the things of the list `key` of `lines`: each entry, or its first
    /// number when it is a row.
    fn listed(&self, key: &str) -> Vec<String> {
        self.v["lines"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{}: {key} is {}", self.what, self.v["lines"][key]))
            .iter()
            .map(|e| {
                let n = if e.is_array() { &e[0] } else { e };
                self.address(n.as_u64().unwrap() as usize).to_string()
            })
            .collect()
    }
}

/// `address` with every `#<digits>` removed: the address of a definition however many
/// parts it is written in, as `users` writes it.
fn without_ordinals(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    let mut rest = address;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            out.push('#');
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// Panics when two maps differ, listing the first keys that differ with both values.
fn same_map<K: Ord + Debug, V: PartialEq + Debug>(
    what: &str,
    expected: &BTreeMap<K, V>,
    got: &BTreeMap<K, V>,
) {
    let keys: BTreeSet<&K> = expected.keys().chain(got.keys()).collect();
    let differ: Vec<String> = keys
        .into_iter()
        .filter(|k| expected.get(k) != got.get(k))
        .map(|k| {
            format!(
                "{k:?}: expected {:?}, written {:?}",
                expected.get(k),
                got.get(k)
            )
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{what}: {} entries differ; the first:\n{}",
        differ.len(),
        differ[..differ.len().min(SHOWN)].join("\n")
    );
}

/// Panics when two sets differ, listing the first of each side's own.
fn same_set(what: &str, rows: &BTreeSet<String>, users: &BTreeSet<String>) {
    let only_rows: Vec<&String> = rows.difference(users).collect();
    let only_users: Vec<&String> = users.difference(rows).collect();
    assert!(
        only_rows.is_empty() && only_users.is_empty(),
        "{what}: in the rows and not in users ({} in all): {:?}; in users and not in the rows \
         ({} in all): {:?}",
        only_rows.len(),
        &only_rows[..only_rows.len().min(SHOWN)],
        only_users.len(),
        &only_users[..only_users.len().min(SHOWN)]
    );
}

// ---------------------------------------------------------------------------------------
// The checks.
// ---------------------------------------------------------------------------------------

/// Every row of `between` names two present things, not the same, once, in order; has a
/// use, an import or an implied use; and has `uses` the sum of `call`, `inherits` and
/// `other`. Every thing `unfollowed`, `not_certain` and `not_yet` name is present.
fn check_rows(d: &Described) {
    let what = &d.what;
    let mut last: Option<(usize, usize)> = None;
    for (k, r) in d.rows.iter().enumerate() {
        let (from, to) = (r.from, r.to);
        assert!(
            from < d.things.len() && to < d.things.len(),
            "{what}: row {k} [{from}, {to}, ..] names no thing ({} things)",
            d.things.len()
        );
        let (a, b) = (d.address(from), d.address(to));
        assert!(
            d.things[from].present && d.things[to].present,
            "{what}: the row {a} -> {b} {:?} names a thing not drawn present",
            r.n
        );
        assert_ne!(
            from, to,
            "{what}: the row {a} -> {a} joins a thing to itself"
        );
        assert_eq!(
            r.n[0],
            r.n[1] + r.n[2] + r.n[3],
            "{what}: the row {a} -> {b} {:?}: uses is not call + inherits + other",
            r.n
        );
        assert!(
            r.n.iter().any(|&n| n > 0),
            "{what}: the row {a} -> {b} counts nothing"
        );
        assert!(
            last < Some((from, to)),
            "{what}: the row {a} -> {b} is not after the one before it ({last:?})"
        );
        last = Some((from, to));
    }
    for key in ["unfollowed", "not_certain", "not_yet"] {
        for e in d.v["lines"][key].as_array().unwrap() {
            let n = if e.is_array() { &e[0] } else { e };
            let n = n.as_u64().unwrap() as usize;
            assert!(
                n < d.things.len() && d.things[n].present,
                "{what}: {key} names {e}, which is not a present thing"
            );
        }
    }
}

/// The five sums of a row of `between`: uses, call, inherits, other, import. An implied
/// use is in no sum.
fn sums_of(n: &[u64; 6]) -> [u64; 5] {
    [n[0], n[1], n[2], n[3], n[4]]
}

fn add(total: &mut [u64; 5], more: [u64; 5]) {
    for (t, m) in total.iter_mut().zip(more) {
        *t += m;
    }
}

/// The directory of a path: what stands before its last slash, or the root `""`.
fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// The directories that hold the file at `path`, innermost first, the root last.
fn holders(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut dir = directory(path);
    loop {
        out.push(dir);
        if dir.is_empty() {
            return out;
        }
        dir = directory(dir);
    }
}

/// An area: a district (kind 0) or a block (kind 1), with its number.
type Area = (u64, u64);

/// Whether the file at `path`, whose block has the number `block`, is in `area`.
fn in_area(area: Area, block: usize, path: &str, districts: &[String]) -> bool {
    match area.0 {
        1 => area.1 as usize == block,
        _ => {
            let d = &districts[area.1 as usize];
            d.is_empty()
                || path
                    .strip_prefix(d.as_str())
                    .is_some_and(|r| r.starts_with('/'))
        }
    }
}

/// The two areas a line between the files `from` and `to` is summed under: those directly
/// inside the innermost directory that holds both, a block when that directory is its
/// file's own; `None` when a district needed is not drawn, or neither is a district.
fn sides(from: (usize, &str), to: (usize, &str), districts: &[String]) -> Option<(Area, Area)> {
    let (up_from, up_to) = (holders(from.1), holders(to.1));
    let common = up_from.iter().find(|dir| up_to.contains(dir))?;
    let side = |block: usize, up: &[&str]| -> Option<Area> {
        let k = up.iter().position(|dir| dir == common)?;
        if k == 0 {
            return Some((1, block as u64));
        }
        let n = districts.iter().position(|d| d == up[k - 1])?;
        Some((0, n as u64))
    };
    let pair = (side(from.0, &up_from)?, side(to.0, &up_to)?);
    (pair.0.0 == 0 || pair.1.0 == 0).then_some(pair)
}

/// The rows of `files` or `areas` by their keys: each row once, in order, with `uses` the
/// sum of `call`, `inherits` and `other`.
fn written_sums(d: &Described, key: &str, width: usize) -> BTreeMap<Vec<u64>, [u64; 5]> {
    let what = format!("{}: {key}", d.what);
    let mut out = BTreeMap::new();
    let mut last: Option<Vec<u64>> = None;
    for row in d.v["lines"][key].as_array().unwrap() {
        let n = numbers(row, width, &what);
        let (head, tail) = n.split_at(width - 5);
        let sums: [u64; 5] = tail.try_into().unwrap();
        assert_eq!(
            sums[0],
            sums[1] + sums[2] + sums[3],
            "{what}: {row}: uses is not call + inherits + other"
        );
        assert!(sums.iter().any(|&s| s > 0), "{what}: {row} sums nothing");
        assert!(
            last.as_deref() < Some(head),
            "{what}: {row} is not after the row before it"
        );
        last = Some(head.to_vec());
        out.insert(head.to_vec(), sums);
    }
    out
}

/// Every sum equals the sum of the rows of `between` under it, kind by kind, and every
/// pair the rows give a sum to has its row: `files` between two blocks, `areas` between
/// two areas directly inside one district. Returns how many rows of `files` and of
/// `areas` were checked.
fn check_sums(d: &Described) -> (usize, usize) {
    let what = &d.what;
    let districts: Vec<String> = d.v["districts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["path"].as_str().unwrap().to_string())
        .collect();
    let mut files: BTreeMap<Vec<u64>, [u64; 5]> = BTreeMap::new();
    let mut areas: BTreeMap<Vec<u64>, [u64; 5]> = BTreeMap::new();
    // The rows between two files, with the files of their ends.
    let mut crossing = Vec::new();
    for r in &d.rows {
        let (Some(from), Some(to)) = (&d.things[r.from].file, &d.things[r.to].file) else {
            continue;
        };
        if from.0 == to.0 {
            continue;
        }
        crossing.push((from, to, sums_of(&r.n)));
        add(
            files.entry(vec![from.0 as u64, to.0 as u64]).or_default(),
            sums_of(&r.n),
        );
        if let Some((a, b)) = sides((from.0, &from.1), (to.0, &to.1), &districts) {
            add(
                areas.entry(vec![a.0, a.1, b.0, b.1]).or_default(),
                sums_of(&r.n),
            );
        }
    }
    files.retain(|_, s| s.iter().any(|&n| n > 0));
    areas.retain(|_, s| s.iter().any(|&n| n > 0));
    let written_files = written_sums(d, "files", 7);
    let written_areas = written_sums(d, "areas", 9);
    same_map(
        &format!("{what}: files against the rows of between"),
        &files,
        &written_files,
    );
    same_map(
        &format!("{what}: areas against the rows of between"),
        &areas,
        &written_areas,
    );
    // Each sum of two areas, counted again as the rows whose ends are in them.
    for (key, written) in &written_areas {
        let (a, b) = ((key[0], key[1]), (key[2], key[3]));
        let mut total = [0; 5];
        for (from, to, s) in &crossing {
            if in_area(a, from.0, &from.1, &districts) && in_area(b, to.0, &to.1, &districts) {
                add(&mut total, *s);
            }
        }
        assert_eq!(
            &total, written,
            "{what}: the areas row {key:?}: the rows from {a:?} to {b:?} sum to {total:?}"
        );
    }
    (written_files.len(), written_areas.len())
}

/// What [`check_chains`] followed.
#[derive(Debug, Default)]
struct Chains {
    chains: usize,
    longest: usize,
    /// Chains that leave what is drawn.
    cut: usize,
    /// Steps between two parts of one definition, which are no row.
    parts: usize,
}

/// One cause of the reach: its name, its definitions with the one before each, and those
/// that use it themselves.
struct Cause {
    name: String,
    before: BTreeMap<String, Option<String>>,
    direct: BTreeSet<String>,
}

fn causes(d: &Described) -> Vec<Cause> {
    let what = &d.what;
    let list = d.v["reach"]["causes"]
        .as_array()
        .unwrap_or_else(|| panic!("{what}: reach is {}", d.v["reach"]));
    list.iter()
        .map(|c| {
            let name = c["cause"].as_str().unwrap().to_string();
            let definitions = strings(&c["definitions"], what);
            let through: Vec<Option<String>> = c["through"]
                .as_array()
                .unwrap_or_else(|| panic!("{what}: cause {name}: through is {}", c["through"]))
                .iter()
                .map(|t| t.as_str().map(str::to_string))
                .collect();
            assert_eq!(
                definitions.len(),
                through.len(),
                "{what}: cause {name}: {} definitions and {} entries of through",
                definitions.len(),
                through.len()
            );
            Cause {
                name,
                before: definitions.into_iter().zip(through).collect(),
                direct: strings(&c["direct"], what).into_iter().collect(),
            }
        })
        .collect()
}

/// Whether `a` and `b` are two parts of one definition: two addresses that are the same
/// with the ordinals off.
fn parts_of_one(a: &str, b: &str) -> bool {
    a != b && without_ordinals(a) == without_ordinals(b)
}

/// Every chain of the reach ends at its cause: from each definition listed under a cause,
/// `through` is followed to the definition before it, and on until the cause. Each step
/// is a row of `between` with a use or an implied use, except a step between two parts of
/// one definition, which is never a row (the lines leave such a pair out, the walks of
/// the reach do not) and is counted in `parts`; every definition on the way is
/// listed under the same cause; the one before a definition is the cause exactly when it
/// is in `direct`. With `cut`, a chain may stop at `null`, where it
/// leaves what is drawn; without, none does, and no chain is longer than the shortest
/// along rows and steps between parts through definitions listed under the cause that are
/// not blocks (a module is not walked through).
fn check_chains(d: &Described, cut: bool) -> Chains {
    let what = &d.what;
    let present = d.present();
    let rows = d.rows_by_number();
    let row = |from: usize, to: usize| rows.get(&(from, to)).is_some_and(|n| n[0] > 0 || n[5] > 0);
    let step =
        |from: usize, to: usize| row(from, to) || parts_of_one(d.address(from), d.address(to));
    let mut seen = Chains::default();
    for cause in causes(d) {
        let name = cause.name.as_str();
        let number = |a: &str| -> usize {
            *present
                .get(a)
                .unwrap_or_else(|| panic!("{what}: cause {name}: {a} is not a present thing"))
        };
        for (def, before) in &cause.before {
            number(def);
            if let Some(b) = before {
                number(b);
            }
            let is_direct = cause.direct.contains(def);
            let from_cause = before.as_deref() == Some(name);
            assert!(
                is_direct == from_cause || (cut && is_direct && before.is_none()),
                "{what}: cause {name}: {def} is direct: {is_direct}, but through is {before:?}"
            );
        }
        let shortest = (!cut).then(|| shortest(d, &cause, &number, &step));
        for def in cause.before.keys() {
            let mut chain: Vec<&str> = vec![def];
            let mut at: &str = def;
            loop {
                let Some(b) = cause.before[at].as_deref() else {
                    assert!(
                        cut,
                        "{what}: cause {name}: the chain of {def} {chain:?} stops at {at}, \
                         which has no definition before it"
                    );
                    seen.cut += 1;
                    break;
                };
                if parts_of_one(at, b) {
                    seen.parts += 1;
                } else {
                    assert!(
                        row(number(at), number(b)),
                        "{what}: cause {name}: the step {at} -> {b} of the chain of {def} \
                         {chain:?} is no row with a use or an implied use; the row is {:?}",
                        rows.get(&(number(at), number(b)))
                    );
                }
                assert!(
                    !chain.contains(&b),
                    "{what}: cause {name}: the chain of {def} {chain:?} comes back to {b}"
                );
                chain.push(b);
                if b == name {
                    break;
                }
                assert!(
                    cause.before.contains_key(b),
                    "{what}: cause {name}: {b}, on the chain of {def} {chain:?}, is not \
                     listed under the cause"
                );
                at = b;
            }
            let steps = chain.len() - 1;
            if let Some(shortest) = &shortest {
                assert_eq!(
                    shortest.get(def.as_str()),
                    Some(&steps),
                    "{what}: cause {name}: the chain of {def} {chain:?} has {steps} steps; \
                     the shortest along rows and steps between parts through definitions \
                     listed under the cause has the number shown (None: there is none)"
                );
            }
            seen.chains += 1;
            seen.longest = seen.longest.max(steps);
        }
    }
    seen
}

/// The fewest steps from each definition listed under `cause` to it, along `step` (a row
/// with a use or an implied use, or a step between two parts of one definition), stepping
/// only to the cause or to a definition listed under it
/// that is no block.
fn shortest<'c>(
    d: &Described,
    cause: &'c Cause,
    number: &dyn Fn(&str) -> usize,
    step: &dyn Fn(usize, usize) -> bool,
) -> BTreeMap<&'c str, usize> {
    let mut dist: BTreeMap<&str, usize> = BTreeMap::new();
    let mut level: Vec<&str> = vec![cause.name.as_str()];
    let mut k = 0;
    while !level.is_empty() {
        k += 1;
        let next: Vec<&str> = cause
            .before
            .keys()
            .map(String::as_str)
            .filter(|u| !dist.contains_key(u))
            .filter(|&u| {
                level
                    .iter()
                    .any(|&t| !d.things[number(t)].block && step(number(u), number(t)))
            })
            .collect();
        for &u in &next {
            dist.insert(u, k);
        }
        level = next;
    }
    dist
}

/// The lines into each definition asked, against `users` of it. `users` gives the answer
/// of `users D --json` at the later revision for a target `D` as `users` writes it,
/// without ordinals.
///
/// The froms of the rows into `D` (a row into any part of `D`, each end's address
/// without ordinals, the parts of `D` left out) with a use are `users`' `answer`, `D`
/// left out; those whose rows into `D` have implied uses and no use are its `implied`.
/// A row with only imports is neither.
///
/// A thing of `not_yet` is in a file the later revision's table did not cover: its names
/// were not followed, so it starts no row with a use, and `users` counts its names as
/// not covered, never in `answer` or `implied`. Both are asserted, so such a thing is
/// never taken as one that uses nothing: it is in neither list on both sides. A user
/// that is not a present thing can start no row; it is set aside and returned, and each
/// one set aside must be counted in `left_out`.
fn check_users(
    d: &Described,
    targets: &[String],
    users: &mut dyn FnMut(&str) -> Value,
) -> Vec<String> {
    let what = &d.what;
    let present: BTreeSet<String> = d
        .things
        .iter()
        .filter(|t| t.present)
        .map(|t| without_ordinals(&t.address))
        .collect();
    let not_yet: BTreeSet<String> = d
        .listed("not_yet")
        .iter()
        .map(|a| without_ordinals(a))
        .collect();
    // For each end without ordinals, each from with its uses and implied uses.
    let mut into: BTreeMap<String, BTreeMap<String, (u64, u64)>> = BTreeMap::new();
    for r in &d.rows {
        if r.n[0] == 0 && r.n[5] == 0 {
            continue;
        }
        let (from, to) = (
            without_ordinals(d.address(r.from)),
            without_ordinals(d.address(r.to)),
        );
        assert!(
            !not_yet.contains(&from),
            "{what}: {from} is not yet known, but starts the row to {to} {:?}",
            r.n
        );
        let entry = into.entry(to).or_default().entry(from).or_default();
        entry.0 += r.n[0];
        entry.1 += r.n[5];
    }
    let mut set_aside = Vec::new();
    for target in targets {
        let answer = users(target);
        let (mut answer_of, mut implied_of) = (BTreeSet::new(), BTreeSet::new());
        for (list, key) in [(&mut answer_of, "answer"), (&mut implied_of, "implied")] {
            for user in strings(&answer[key], &format!("{what}: users {target}: {key}")) {
                assert!(
                    !not_yet.contains(&user),
                    "{what}: users {target}: {key} lists {user}, which is not yet known"
                );
                if user == *target {
                    continue;
                }
                if present.contains(&user) {
                    list.insert(user);
                } else {
                    set_aside.push(format!("{user} (a user of {target})"));
                }
            }
        }
        let froms = into.get(target);
        let rows_with = |keep: &dyn Fn(u64, u64) -> bool| -> BTreeSet<String> {
            froms
                .into_iter()
                .flatten()
                .filter(|(from, (u, i))| *from != target && keep(*u, *i))
                .map(|(from, _)| from.clone())
                .collect()
        };
        same_set(
            &format!("{what}: users {target}: answer"),
            &rows_with(&|u, _| u > 0),
            &answer_of,
        );
        same_set(
            &format!("{what}: users {target}: implied"),
            &rows_with(&|u, i| u == 0 && i > 0),
            &implied_of,
        );
    }
    assert!(
        set_aside.is_empty() || d.left_out > 0,
        "{what}: users not drawn present, with no line left out: {:?}",
        &set_aside[..set_aside.len().min(SHOWN)]
    );
    set_aside
}

/// The definitions to ask `users` of: the present buildings of files of `language`, each
/// once without ordinals, `n` of them spread evenly by address (all when there are
/// fewer).
fn sample(d: &Described, language: &str, n: usize) -> Vec<String> {
    let all: Vec<String> = d
        .things
        .iter()
        .filter(|t| t.present && !t.block)
        .filter(|t| {
            t.file
                .as_ref()
                .is_some_and(|(b, _)| d.languages[*b] == language)
        })
        .map(|t| without_ordinals(&t.address))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if all.len() <= n {
        return all;
    }
    (0..n).map(|i| all[i * all.len() / n].clone()).collect()
}

/// Whether the file at `path` is `within` or under it.
fn kept(within: &str, path: &str) -> bool {
    path == within
        || path
            .strip_prefix(within)
            .is_some_and(|r| r.starts_with('/'))
}

/// The description narrowed to `within` against the whole one: every present thing of it
/// is in a file under `within`; its rows are exactly the whole one's with both ends drawn
/// in it, each with the same numbers; `left_out` is the rows of the whole one (with those
/// it left out) less those given; the names not followed are the whole one's of what is
/// drawn; each `through` is the whole one's when that is drawn, else `null`. Returns the
/// rows given and the rows left out.
fn check_narrowed(whole: &Described, narrowed: &Described, within: &str) -> (usize, u64) {
    let what = &narrowed.what;
    for t in narrowed.things.iter().filter(|t| t.present) {
        let path = t.file.as_ref().map(|(_, p)| p.as_str());
        assert!(
            path.is_some_and(|p| kept(within, p)),
            "{what}: {} is drawn, in the file {path:?}, not under {within}",
            t.address
        );
    }
    let drawn = narrowed.present();
    let mut expected = whole.rows_by_address();
    expected.retain(|(from, to), _| {
        drawn.contains_key(from.as_str()) && drawn.contains_key(to.as_str())
    });
    same_map(
        &format!("{what}: the rows against those of the whole description with both ends drawn"),
        &expected,
        &narrowed.rows_by_address(),
    );
    let all = whole.rows.len() as u64 + whole.left_out;
    assert_eq!(
        narrowed.left_out,
        all - narrowed.rows.len() as u64,
        "{what}: left_out is not the {} rows of the whole description and the {} it left \
         out, less the {} given",
        whole.rows.len(),
        whole.left_out,
        narrowed.rows.len()
    );
    let unfollowed = |d: &Described| -> BTreeMap<String, u64> {
        d.v["lines"]["unfollowed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    d.address(e[0].as_u64().unwrap() as usize).to_string(),
                    e[1].as_u64().unwrap(),
                )
            })
            .collect()
    };
    let mut wanted = unfollowed(whole);
    wanted.retain(|a, _| drawn.contains_key(a.as_str()));
    same_map(
        &format!("{what}: unfollowed"),
        &wanted,
        &unfollowed(narrowed),
    );
    let before_whole: BTreeMap<(String, String), Option<String>> = causes(whole)
        .into_iter()
        .flat_map(|c| {
            let name = c.name;
            c.before
                .into_iter()
                .map(move |(d, b)| ((name.clone(), d), b))
        })
        .collect();
    for c in causes(narrowed) {
        for (def, before) in &c.before {
            let key = (c.name.clone(), def.clone());
            let whole_before = before_whole.get(&key).unwrap_or_else(|| {
                panic!(
                    "{what}: cause {}: {def} is not under it in the whole description",
                    c.name
                )
            });
            let expected = whole_before
                .clone()
                .filter(|b| drawn.contains_key(b.as_str()));
            assert_eq!(
                before, &expected,
                "{what}: cause {}: through of {def}; the whole description has {whole_before:?}",
                c.name
            );
        }
    }
    (narrowed.rows.len(), narrowed.left_out)
}

// ---------------------------------------------------------------------------------------
// The checks on a small tree, with the stand-in indexer.
// ---------------------------------------------------------------------------------------

const SMALL_A: &str = "def f():\n    return 1\n";
const SMALL_A_EDITED: &str = "def f():\n    y = 3\n    return 1 + y\n";
const SMALL_B: &str = "from a import f\n\n\ndef g():\n    return f()\n";
/// `h` calls `g`, which calls `f`; `k` calls the class `K`, which has a constructor; the
/// property `P.v` is in two parts: its getter calls `g`, and its setter's decorator names
/// the getter.
const SMALL_C: &str = "from b import g\n\n\nclass K:\n    def __init__(self):\n        pass\n\n\n\
                       def h():\n    return g()\n\n\ndef k():\n    return K()\n\n\n\
                       class P:\n    @property\n    def v(self):\n        return g()\n\n    \
                       @v.setter\n    def v(self, x):\n        pass\n";

fn small_index(a: &str) -> Vec<u8> {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    FakeIndex::new(python, &[("a.py", a), ("b.py", SMALL_B), ("c.py", SMALL_C)])
        .module(At("b.py", "a", 1), "a")
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("b.py", "f", 2), "a.py:f")
        .module(At("c.py", "b", 1), "b")
        .refer(At("c.py", "g", 1), "b.py:g")
        .refer(At("c.py", "g", 2), "b.py:g")
        .refer(At("c.py", "K", 2), "c.py:K")
        .local(At("c.py", "self", 1), 1)
        .outside(At("c.py", "property", 1), "builtins/property#")
        .local(At("c.py", "self", 2), 2)
        .refer(At("c.py", "g", 3), "b.py:g")
        .refer(At("c.py", "v", 2), "c.py:P.v")
        .outside(At("c.py", "setter", 1), "builtins/property#setter().")
        .local(At("c.py", "self", 3), 3)
        .local(At("c.py", "x", 1), 4)
        .scip()
}

/// Each check on a small tree of three files in two commits, `f` edited in the second:
/// `h` and the getter of `P.v` reach `f` in two steps, the setter of `P.v` in three, the
/// first of them to the getter, a step between two parts of one definition, which is no
/// row; `k` uses the constructor of `K` only by implication; and the path `c.py` cuts the
/// chains of `h` and of both parts of `P.v`. What the checks count is pinned, so that none
/// of them passes by checking nothing.
#[test]
fn the_checks_hold_on_a_small_tree() {
    let mut h = History::new();
    for (key, a) in [("one", SMALL_A), ("two", SMALL_A_EDITED)] {
        for (path, text) in [("a.py", a), ("b.py", SMALL_B), ("c.py", SMALL_C)] {
            h.write(path, text);
        }
        h.fake(key, small_index(a));
        h.commit(key);
    }
    let city = |args: &[&str]| -> Value {
        let mut all = vec!["city", "HEAD~1", "HEAD", "--deps", "--json"];
        all.extend_from_slice(args);
        json_of(h.run_fake(&all, 0).stdout.as_bytes(), "city")
    };
    let v = city(&[]);
    let d = Described::read(&v, "small");
    check_rows(&d);
    assert_eq!(check_sums(&d), (2, 0), "{}", v["lines"]);
    let chains = check_chains(&d, false);
    assert!(
        chains.chains >= 4 && chains.longest == 3 && chains.cut == 0 && chains.parts == 1,
        "{chains:?}: {}",
        v["reach"]
    );
    let targets = sample(&d, "python", SAMPLE);
    assert_eq!(
        targets,
        [
            "a.py:f",
            "b.py:g",
            "c.py:K",
            "c.py:K.__init__",
            "c.py:P",
            "c.py:P.v",
            "c.py:h",
            "c.py:k"
        ]
    );
    let mut users = |target: &str| -> Value {
        let out = h.run_fake(&["users", target, "--at", "HEAD", "--json"], 0);
        json_of(out.stdout.as_bytes(), "users")
    };
    assert!(check_users(&d, &targets, &mut users).is_empty());
    // The rows the comparison rests on: `k` is implied in `K.__init__`'s users.
    let rows = d.rows_by_address();
    assert_eq!(
        rows[&("c.py:k".to_string(), "c.py:K.__init__".to_string())][5],
        1
    );
    let narrowed_v = city(&["c.py"]);
    let narrowed = Described::read(&narrowed_v, "small, c.py");
    check_rows(&narrowed);
    check_sums(&narrowed);
    let cut = check_chains(&narrowed, true);
    assert!(
        cut.cut >= 1 && cut.parts == 1,
        "{cut:?}: {}",
        narrowed_v["reach"]
    );
    let (given, left_out) = check_narrowed(&d, &narrowed, "c.py");
    assert!(given > 0 && left_out > 0, "{}", narrowed_v["lines"]);
}

// ---------------------------------------------------------------------------------------
// The proofs on httpx.
// ---------------------------------------------------------------------------------------

static HEAVY: Mutex<()> = Mutex::new(());

/// The lock every test on httpx holds: one runs the program at a time, on the one store.
fn heavy() -> MutexGuard<'static, ()> {
    HEAVY.lock().unwrap_or_else(|e| e.into_inner())
}

/// The indexer `LEYLINE_SCIP_PYTHON` names, found as the command line finds it; else says
/// why the test skips, or fails when `LEYLINE_REQUIRE_TOOLS` is set.
fn indexer(test: &str) -> Option<OsString> {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = sorcerer_leyline_deps::config_of(python).expect("python has deps.toml");
    let why = match std::env::var_os("LEYLINE_SCIP_PYTHON") {
        None => "LEYLINE_SCIP_PYTHON is not set".to_string(),
        Some(program) => match sorcerer_leyline_deps::find(config) {
            Ok(_) => return Some(program),
            Err(e) => e.reason(),
        },
    };
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} needs the indexer and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: skipped: {why}");
    None
}

/// The store the tests share, in `target/lines-corpus/httpx/`, emptied once in a run.
fn store() -> PathBuf {
    static STORE: OnceLock<PathBuf> = OnceLock::new();
    STORE
        .get_or_init(|| {
            let dir = under_target(
                "the work folder",
                &target_dir().join("lines-corpus").join("httpx"),
            );
            if dir.exists() {
                std::fs::remove_dir_all(&dir).unwrap();
            }
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("store.db")
        })
        .clone()
}

/// `leyline -C <httpx> --store <store> <args>`, with `LEYLINE_HOME` the corpora's and the
/// indexer `program`, expecting success: stdout.
fn run(program: &OsStr, store: &Path, args: &[&str], threads: Option<u32>) -> Vec<u8> {
    let mut cmd = common::leyline_program();
    cmd.env("LEYLINE_HOME", corpus_home())
        .env("LEYLINE_SCIP_PYTHON", program)
        .arg("-C")
        .arg(corpus("httpx"))
        .arg("--store")
        .arg(store)
        .args(args);
    if let Some(n) = threads {
        cmd.env("RAYON_NUM_THREADS", n.to_string());
    }
    let out = cmd.output().expect("run leyline");
    assert!(
        out.status.success(),
        "leyline {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

const CITY: [&str; 5] = ["city", RELEASE_FROM, RELEASE_TO, "--deps", "--json"];

/// The description between the two releases, made once in a run.
fn described(program: &OsStr, store: &Path) -> &'static [u8] {
    static DESCRIBED: OnceLock<Vec<u8>> = OnceLock::new();
    DESCRIBED.get_or_init(|| {
        let started = Instant::now();
        let out = run(program, store, &CITY, None);
        println!(
            "city {RELEASE_FROM} {RELEASE_TO} --deps: {} bytes, {:.1}s (the indexer included \
             when the store was empty)",
            out.len(),
            started.elapsed().as_secs_f64()
        );
        out
    })
}

const HTTPX: &str = "httpx 0.27.0..0.28.1";

/// For 200 definitions spread evenly by address, the lines into each start at exactly
/// the definitions `users` gives for it at the later release, itself left out, and the
/// implied ones at exactly its `implied`.
#[test]
#[ignore]
fn lines_into_a_definition_start_at_its_users() {
    let test = "lines_into_a_definition_start_at_its_users";
    let Some(program) = indexer(test) else {
        return;
    };
    let _heavy = heavy();
    let store = store();
    let v = json_of(described(&program, &store), "city --deps");
    let d = Described::read(&v, HTTPX);
    check_rows(&d);
    let targets = sample(&d, "python", SAMPLE);
    assert_eq!(
        targets.len(),
        SAMPLE,
        "{HTTPX}: fewer definitions than asked"
    );
    let started = Instant::now();
    let mut users = |target: &str| -> Value {
        let args = ["users", target, "--at", RELEASE_TO, "--json"];
        json_of(
            &run(&program, &store, &args, None),
            &format!("users {target}"),
        )
    };
    let set_aside = check_users(&d, &targets, &mut users);
    println!(
        "{test}: {} definitions compared with users in {:.1}s; {} users set aside as not \
         drawn (left_out {}): {:?}",
        targets.len(),
        started.elapsed().as_secs_f64(),
        set_aside.len(),
        d.left_out,
        &set_aside[..set_aside.len().min(SHOWN)]
    );
}

/// Every sum of `files` and `areas` equals the sum of the rows of `between` under it,
/// kind by kind; every row has `uses` the sum of `call`, `inherits` and `other`.
#[test]
#[ignore]
fn every_sum_is_the_sum_of_its_rows() {
    let test = "every_sum_is_the_sum_of_its_rows";
    let Some(program) = indexer(test) else {
        return;
    };
    let _heavy = heavy();
    let v = json_of(described(&program, &store()), "city --deps");
    let d = Described::read(&v, HTTPX);
    check_rows(&d);
    let (files, areas) = check_sums(&d);
    assert!(!d.rows.is_empty(), "{HTTPX}: no row");
    assert!(
        files > 0 && areas > 0,
        "{HTTPX}: {files} sums of files, {areas} of areas"
    );
    println!(
        "{test}: {} rows, {files} sums of files, {areas} of areas",
        d.rows.len()
    );
}

/// For every definition the change reaches, following `through` arrives at its cause;
/// each step is a row of `between` with a use or an implied use, or a step between two
/// parts of one definition, which is no row and is counted; every definition on the
/// way is listed under the same cause; no shorter chain runs through them.
#[test]
#[ignore]
fn every_chain_ends_at_its_cause_along_rows_of_the_description() {
    let test = "every_chain_ends_at_its_cause_along_rows_of_the_description";
    let Some(program) = indexer(test) else {
        return;
    };
    let _heavy = heavy();
    let v = json_of(described(&program, &store()), "city --deps");
    let d = Described::read(&v, HTTPX);
    check_rows(&d);
    let chains = check_chains(&d, false);
    assert!(
        chains.chains > 0,
        "{HTTPX}: no chain: {}",
        v["reach"]["causes"]
    );
    println!(
        "{test}: {} chains followed, the longest of {} steps; {} steps between two parts \
         of one definition, which are no row",
        chains.chains, chains.longest, chains.parts
    );
}

/// The first byte at which two outputs differ, with what stands around it in each.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    let at = a
        .iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    let around = |s: &[u8]| {
        String::from_utf8_lossy(&s[at.saturating_sub(100)..(at + 100).min(s.len())]).into_owned()
    };
    format!(
        "{} and {} bytes; the first difference at byte {at}:\n{}\n---\n{}",
        a.len(),
        b.len(),
        around(a),
        around(b)
    )
}

/// `city --deps` between the two releases gives the same bytes twice, and with one
/// thread.
#[test]
#[ignore]
fn two_runs_give_the_same_bytes() {
    let test = "two_runs_give_the_same_bytes";
    let Some(program) = indexer(test) else {
        return;
    };
    let _heavy = heavy();
    let store = store();
    let first = described(&program, &store);
    let again = run(&program, &store, &CITY, None);
    let one_thread = run(&program, &store, &CITY, Some(1));
    assert!(
        first == again,
        "{HTTPX}: city --deps is not the same twice: {}",
        first_difference(first, &again)
    );
    assert!(
        first == one_thread.as_slice(),
        "{HTTPX}: city --deps is not the same with RAYON_NUM_THREADS=1: {}",
        first_difference(first, &one_thread)
    );
    let v = json_of(first, "city --deps");
    let rows = v["lines"]["between"].as_array().map_or(0, Vec::len);
    assert!(rows > 0, "{HTTPX}: no row of lines: {}", v["lines"]);
    println!(
        "{test}: {} bytes, {rows} rows, three times alike",
        first.len()
    );
}

/// With the path `httpx/_transports`, every row names two things drawn; the rows are
/// the whole description's with both ends drawn; `left_out` equals the rows without the
/// path less those given; every `through` is the whole one's, or `null` where that is
/// not drawn; the sums and the chains hold as without a path.
#[test]
#[ignore]
fn with_a_path_no_row_names_a_thing_that_is_not_drawn() {
    let test = "with_a_path_no_row_names_a_thing_that_is_not_drawn";
    let Some(program) = indexer(test) else {
        return;
    };
    let _heavy = heavy();
    let store = store();
    let whole_v = json_of(described(&program, &store), "city --deps");
    let whole = Described::read(&whole_v, HTTPX);
    let args = ["city", RELEASE_FROM, RELEASE_TO, PATH, "--deps", "--json"];
    let narrowed_v = json_of(&run(&program, &store, &args, None), "city --deps, a path");
    assert_eq!(narrowed_v["within"], PATH);
    let narrowed = Described::read(&narrowed_v, &format!("{HTTPX}, {PATH}"));
    check_rows(&narrowed);
    check_sums(&narrowed);
    let chains = check_chains(&narrowed, true);
    let (given, left_out) = check_narrowed(&whole, &narrowed, PATH);
    assert!(
        given > 0 && left_out > 0,
        "{HTTPX}, {PATH}: {given} rows given, {left_out} left out"
    );
    println!(
        "{test}: {given} rows given, {left_out} left out (the whole description: {} rows, \
         {} left out); {} chains, {} of them cut; {} steps between two parts of one \
         definition, which are no row",
        whole.rows.len(),
        whole.left_out,
        chains.chains,
        chains.cut,
        chains.parts
    );
}
