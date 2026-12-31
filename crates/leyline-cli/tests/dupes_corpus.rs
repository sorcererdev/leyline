//! `dupes` measured (design section 8): the probe tree checked row by row with the real
//! parser, and what the tuning and the comparison with the oracle read.
//!
//! `the_duplication_probe_holds_every_row` runs with the other tests and needs only
//! `git`. The others are ignored: they need `target/corpora/httpx` and
//! `target/corpora/olifant` (`scripts/fetch-corpora.sh`), and write stores, listings and
//! reports under `{out}`, which is `LEYLINE_DUPES_OUT` (under this repository's
//! `target/`) when set, else `target/dupes-corpus`. The corpus clones are only read.
//!
//! The second project is read when `LEYLINE_SECOND_PROJECT` (its working tree) and
//! `LEYLINE_SECOND_COMMIT` are both set, and skipped quietly otherwise. No message of
//! these tests names a path, an address or a commit of it: every failure about it is a
//! fixed sentence.
//!
//! Run: `cargo test --release -p sorcerer-leyline --test dupes_corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use serde_json::Value;
use sorcerer_leyline_dupes::{
    ALIKE_RUN, Def, Level, Params, Report, Section, definitions, exact_sets, mostly_values, report,
    whole_sizes,
};
use sorcerer_leyline_history::params::DUPES_MIN_SIZE;
use sorcerer_leyline_history::{CommitId, Options, Repo, lineages_at};
use sorcerer_leyline_platform::paths;
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

use common::corpora::{HTTPX_COMMIT, corpus, target_dir, target_dir_from_env};
use common::run_in;

/// The release of httpx measured.
const HTTPX_RELEASE: &str = "0.28.1";

/// The four cuts of `--level`, tightest first; the last is the default.
const LEVELS: [Level; 4] = [Level::Identical, Level::Names, Level::Values, Level::Alike];

static HEAVY: Mutex<()> = Mutex::new(());

/// The lock every corpus test holds, so that no two write one store at once.
fn heavy() -> MutexGuard<'static, ()> {
    HEAVY.lock().unwrap_or_else(|e| e.into_inner())
}

/// A level as the JSON names it.
fn key(level: Level) -> &'static str {
    match level {
        Level::Identical => "identical",
        Level::Names => "names",
        Level::Values => "values",
        Level::Alike => "alike",
    }
}

// ---------------------------------------------------------------------------------------
// The probe
// ---------------------------------------------------------------------------------------

fn spike_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/2026-11-duplication")
}

/// Every file under `dir`, as paths relative to `root` with `/`, in order.
fn files_under(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files_under(root, &path, out);
        } else {
            let rel = path.strip_prefix(root).unwrap();
            out.push(
                rel.components()
                    .map(|c| c.as_os_str().to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
}

/// A member of a family as `dupes --json` gives it.
#[derive(Debug)]
struct Found {
    address: String,
    /// `exact`: its set number and level.
    exact: Option<(u64, String)>,
}

/// A family as `dupes --json` gives it.
#[derive(Debug)]
struct FoundFamily {
    section: &'static str,
    level: String,
    likeness: Option<f64>,
    members: Vec<Found>,
}

impl FoundFamily {
    fn has(&self, address: &str) -> bool {
        self.members.iter().any(|m| m.address == address)
    }

    fn line(&self) -> String {
        let members: Vec<String> = self
            .members
            .iter()
            .map(|m| match &m.exact {
                Some((set, level)) => format!("{} [set {set} {level}]", m.address),
                None => m.address.clone(),
            })
            .collect();
        format!("{} {}: {}", self.section, self.level, members.join(", "))
    }
}

/// The families of a `dupes --json` output, both sections.
fn found_families(json: &Value) -> Vec<FoundFamily> {
    let mut out = Vec::new();
    for section in ["code", "tests"] {
        for f in json[section]["families"].as_array().expect("families") {
            out.push(FoundFamily {
                section,
                level: f["level"].as_str().expect("a level").to_string(),
                likeness: f["likeness"].as_f64(),
                members: f["definitions"]
                    .as_array()
                    .expect("definitions")
                    .iter()
                    .map(|d| Found {
                        address: d["address"].as_str().expect("an address").to_string(),
                        exact: d.get("exact").map(|e| {
                            (
                                e["set"].as_u64().expect("a set number"),
                                e["level"].as_str().expect("a set level").to_string(),
                            )
                        }),
                    })
                    .collect(),
            });
        }
    }
    out
}

/// Why `row` does not hold of `families`, or `None` when it holds.
fn check_row(row: &[&str], families: &[FoundFamily]) -> Option<String> {
    fn holding<'f>(
        families: &'f [FoundFamily],
        a: &'f str,
    ) -> impl Iterator<Item = &'f FoundFamily> {
        families.iter().filter(move |f| f.has(a))
    }
    let holding = |a| holding(families, a);
    match row {
        ["together", level, members @ ..] if members.len() >= 2 => {
            let wanted: BTreeSet<&str> = members.iter().copied().collect();
            let exact = families
                .iter()
                .filter(|f| {
                    f.members
                        .iter()
                        .map(|m| m.address.as_str())
                        .collect::<BTreeSet<_>>()
                        == wanted
                        && f.level == *level
                })
                .count();
            (exact != 1).then(|| format!("{exact} families have exactly these members at {level}"))
        }
        ["apart", a, b] => {
            let both = holding(a).filter(|f| f.has(b)).count();
            (both > 0).then(|| format!("{both} families hold both"))
        }
        ["unlisted", a] => {
            let n = holding(a).count();
            (n > 0).then(|| format!("it is in {n} families"))
        }
        ["section", section @ ("code" | "tests"), a] => {
            let sections: Vec<&str> = holding(a).map(|f| f.section).collect();
            if sections.is_empty() {
                Some("it is in no family".to_string())
            } else if sections.iter().any(|s| s != section) {
                Some(format!("its families are under {sections:?}"))
            } else {
                None
            }
        }
        ["inside", level, members @ ..] if members.len() >= 2 => {
            let ok = families.iter().any(|f| {
                if f.level != "alike" || !members.iter().all(|a| f.has(a)) {
                    return false;
                }
                let exact = |a: &str| f.members.iter().find(|m| m.address == a)?.exact.clone();
                let Some((set, set_level)) = exact(members[0]) else {
                    return false;
                };
                set_level == *level
                    && members
                        .iter()
                        .all(|a| exact(a) == Some((set, set_level.clone())))
                    && f.members
                        .iter()
                        .filter(|m| m.exact.as_ref().is_some_and(|e| e.0 == set))
                        .count()
                        == members.len()
            });
            (!ok).then(|| {
                format!("no alike family holds these as one set at {level}, and no others in it")
            })
        }
        _ => Some("not a row of a known kind".to_string()),
    }
}

/// The addresses a row names.
fn row_addresses<'r>(row: &[&'r str]) -> Vec<&'r str> {
    match row {
        ["together" | "inside" | "section", _, rest @ ..] => rest.to_vec(),
        ["apart" | "unlisted", rest @ ..] => rest.to_vec(),
        _ => Vec::new(),
    }
}

#[test]
fn the_duplication_probe_holds_every_row() {
    let spike = spike_dir();
    let probe = spike.join("probe");
    let mut files = Vec::new();
    files_under(&probe, &probe, &mut files);
    assert!(!files.is_empty(), "the probe tree is empty");
    let repo = TestRepo::new();
    for rel in &files {
        repo.write(rel, std::fs::read(probe.join(rel)).unwrap());
    }
    repo.commit("the probe");
    let store = tempfile::tempdir().unwrap();
    let out = run_in(&store.path().join("s.db"), &repo, &["dupes", "--json"], 0);
    let json: Value = serde_json::from_str(&out.stdout).expect("JSON output");
    let families = found_families(&json);

    let expected = std::fs::read_to_string(spike.join("expected-families.tsv")).unwrap();
    let mut failures = Vec::new();
    let mut rows = 0;
    for (n, line) in expected.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        rows += 1;
        let row: Vec<&str> = line.split('\t').collect();
        if let Some(why) = check_row(&row, &families) {
            let mut text = format!("line {}: {}: {why}", n + 1, row.join(" "));
            let mut shown = BTreeSet::new();
            for a in row_addresses(&row) {
                for (i, f) in families.iter().enumerate().filter(|(_, f)| f.has(a)) {
                    if shown.insert(i) {
                        text.push_str(&format!("\n    found: {}", f.line()));
                    }
                }
            }
            failures.push(text);
        }
    }
    assert!(rows > 0, "expected-families.tsv has no rows");
    assert!(
        failures.is_empty(),
        "{} of {rows} rows of the probe do not hold:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---------------------------------------------------------------------------------------
// The corpora
// ---------------------------------------------------------------------------------------

/// `{out}`: `LEYLINE_DUPES_OUT`, else `target/dupes-corpus`, created.
fn out_dir() -> PathBuf {
    target_dir_from_env("LEYLINE_DUPES_OUT").unwrap_or_else(|| {
        let dir = target_dir().join("dupes-corpus");
        std::fs::create_dir_all(&dir).unwrap();
        paths::canonical(&dir).unwrap()
    })
}

/// A project measured: its name in the outputs, its working tree and its commit.
struct Project {
    name: &'static str,
    dir: PathBuf,
    commit: String,
    /// Whether its paths, addresses and commit may be printed.
    shown: bool,
}

impl Project {
    fn httpx() -> Project {
        let dir = corpus("httpx");
        let repo = Repo::discover(&dir).unwrap();
        let commit = repo.resolve(HTTPX_RELEASE).unwrap().0.to_hex();
        assert_eq!(
            commit, HTTPX_COMMIT,
            "httpx's {HTTPX_RELEASE} is not the pinned commit"
        );
        Project {
            name: "httpx",
            dir,
            commit,
            shown: true,
        }
    }

    fn olifant() -> Project {
        let dir = corpus("olifant");
        let commit = Repo::discover(&dir)
            .unwrap()
            .resolve("HEAD")
            .unwrap()
            .0
            .to_hex();
        Project {
            name: "olifant",
            dir,
            commit,
            shown: true,
        }
    }

    /// The second project, when its two variables are set.
    fn second() -> Option<Project> {
        let (Some(dir), Some(commit)) = (
            std::env::var_os("LEYLINE_SECOND_PROJECT"),
            std::env::var("LEYLINE_SECOND_COMMIT").ok(),
        ) else {
            eprintln!("LEYLINE_SECOND_PROJECT and LEYLINE_SECOND_COMMIT are not both set");
            return None;
        };
        Some(Project {
            name: "second",
            dir: PathBuf::from(dir),
            commit,
            shown: false,
        })
    }

    /// A failure about this project: `what` with its name, or for the second project a
    /// fixed sentence only.
    fn fail(&self, what: &str, detail: &str) -> ! {
        if self.shown {
            panic!("{}: {what}: {detail}", self.name)
        } else {
            panic!("the second project: {what}")
        }
    }
}

/// A project indexed and read: its definitions with their lines.
struct Read {
    defs: Vec<Def>,
    /// The first and last line of each definition.
    lines: Vec<(u32, u32)>,
    /// The path of each definition's file.
    paths: Vec<String>,
}

fn store_path(p: &Project, out: &Path) -> PathBuf {
    out.join(format!("{}-store.db", p.name))
}

/// Indexes `p`'s history to its commit in `{out}/{name}-store.db` with the binary, as
/// `dupes` does before it reads.
fn index_project(p: &Project, out: &Path) {
    let store_path = store_path(p, out);
    let output = Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_SCIP_PYTHON", common::NO_INDEXER)
        .env("LEYLINE_HOME", common::corpora::corpus_home())
        .arg("-C")
        .arg(&p.dir)
        .arg("--store")
        .arg(&store_path)
        .args(["index", &p.commit])
        .output()
        .unwrap_or_else(|e| p.fail("the binary cannot be run", &e.to_string()));
    if !output.status.success() {
        p.fail("the index failed", &String::from_utf8_lossy(&output.stderr));
    }
}

/// `p`'s definitions at its commit, indexed, under runs of `run`, as `dupes` reads them.
fn read_project(p: &Project, out: &Path, run: usize) -> Read {
    let store_path = store_path(p, out);
    let repo = Repo::discover(&p.dir)
        .unwrap_or_else(|e| p.fail("it is not a git repository", &e.to_string()));
    let commit: CommitId = repo
        .resolve(&p.commit)
        .unwrap_or_else(|e| p.fail("its commit does not resolve", &e.to_string()));
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let store = SqliteStore::open(&store_path, &languages)
        .unwrap_or_else(|e| p.fail("its store cannot be opened", &e.to_string()));
    // None of the measured trees has a `.leyline/ignore`; the command's default options.
    let options = Options::default();
    let defs = definitions(
        &repo,
        &store,
        sorcerer_leyline_lang::adapters::testing::grammars(),
        &commit,
        &options,
        run,
    )
    .unwrap_or_else(|e| p.fail("its definitions cannot be read", &e.to_string()));
    let stored = lineages_at(&repo, &store, &commit, &options)
        .unwrap_or_else(|e| p.fail("its lineages cannot be read", &e.to_string()));
    if stored.len() != defs.len() {
        p.fail("the definitions and the lineages differ in number", "");
    }
    let mut lines = Vec::with_capacity(defs.len());
    let mut paths = Vec::with_capacity(defs.len());
    for (d, t) in defs.iter().zip(&stored) {
        if sorcerer_leyline_lang::address(&t.def.path, &t.def.def.name) != d.address {
            p.fail("the definitions and the lineages are not in one order", "");
        }
        lines.push((t.def.def.start_line, t.def.def.end_line));
        paths.push(t.def.path.clone());
    }
    Read { defs, lines, paths }
}

/// The projects of the corpus tests, the second when its variables are set.
fn projects(olifant: bool) -> Vec<Project> {
    let mut out = vec![Project::httpx()];
    out.extend(Project::second());
    if olifant {
        out.push(Project::olifant());
    }
    out
}

/// The listing for the oracle (constraints, "Two formats").
fn exact_listing(r: &Read) -> String {
    let params = Params::new(u64::from(DUPES_MIN_SIZE));
    let whole = whole_sizes(&r.defs);
    let data = mostly_values(&r.defs, &params);
    let mut set_of: BTreeMap<usize, usize> = BTreeMap::new();
    for (n, set) in exact_sets(&r.defs, Level::Values, &params)
        .iter()
        .enumerate()
    {
        for &m in &set.members {
            set_of.insert(m, n + 1);
        }
    }
    // A function in a set is listed whatever its own size: a set is taken whole, and
    // may hold one under the floor (design 13, item 5).
    let mut rows: Vec<(&str, u32, String)> = (0..r.defs.len())
        .filter(|&i| {
            r.defs[i].kind == "function"
                && r.paths[i].ends_with(".py")
                && (whole[i] >= u64::from(DUPES_MIN_SIZE) || set_of.contains_key(&i))
        })
        .map(|i| {
            let (first, last) = r.lines[i];
            let set = set_of.get(&i).map_or("-".to_string(), |s| s.to_string());
            let line = format!(
                "{}\t{first}\t{last}\t{}\t{set}\n",
                r.paths[i],
                u8::from(data[i])
            );
            (r.paths[i].as_str(), first, line)
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, _, line)| line).collect()
}

#[test]
#[ignore]
fn list_exact_sets() {
    let _lock = heavy();
    let out = out_dir();
    for p in projects(false) {
        index_project(&p, &out);
        let r = read_project(&p, &out, ALIKE_RUN);
        let listing = exact_listing(&r);
        std::fs::write(out.join(format!("{}-exact.tsv", p.name)), &listing).unwrap();
        eprintln!("{}: {} functions listed", p.name, listing.lines().count());
    }
}

/// `LEYLINE_DUPES_PARAMS`: `run,threshold,min_size,share`, or `None` when unset.
fn tuning() -> Option<(usize, Params)> {
    let value = std::env::var("LEYLINE_DUPES_PARAMS").ok()?;
    let form = "LEYLINE_DUPES_PARAMS must be run,threshold,min_size,share: four numbers \
                such as 5,0.8,50,0.5, the run a whole number of at least 1, the min_size \
                a whole number, the threshold and the share from 0 to 1";
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    let [run, threshold, min_size, share] = parts[..] else {
        panic!("{form}");
    };
    let run: usize = run.parse().ok().filter(|&r| r >= 1).expect(form);
    let unit = |s: &str| s.parse::<f64>().ok().filter(|v| (0.0..=1.0).contains(v));
    let threshold = unit(threshold).expect(form);
    let share = unit(share).expect(form);
    let min_size: u64 = min_size.parse().expect(form);
    Some((
        run,
        Params {
            min_size: u64::from(DUPES_MIN_SIZE),
            alike_min_size: min_size,
            threshold,
            values_share: share,
        },
    ))
}

/// One line of `{name}-levels.txt`: a cut, a section, and its counts.
fn levels_line(cut: Level, name: &str, s: &Section) -> String {
    format!(
        "{}\t{name}\t{}\t{}\t{}\n",
        key(cut),
        s.families.len(),
        s.definitions,
        s.lines_repeated
    )
}

/// `{name}-levels.txt`: each cut's counts, then the families of each level at the
/// default cut.
fn levels_text(reports: &[(Level, Report)]) -> String {
    let mut out = String::from("# cut\tsection\tfamilies\tdefinitions\tlines_repeated\n");
    for (cut, r) in reports {
        out.push_str(&levels_line(*cut, "code", &r.code));
        out.push_str(&levels_line(*cut, "tests", &r.tests));
    }
    let (_, default) = reports.last().expect("the default cut");
    out.push_str("# at the default cut (alike): level\tsection\tfamilies\n");
    for level in LEVELS {
        for (name, s) in [("code", &default.code), ("tests", &default.tests)] {
            let n = s.families.iter().filter(|f| f.level == level).count();
            out.push_str(&format!("{}\t{name}\t{n}\n", key(level)));
        }
    }
    out
}

/// `{name}-families.tsv`: one line a member of a family at the default cut.
fn families_text(r: &Read, default: &Report) -> String {
    let mut out = String::new();
    for (name, s) in [("code", &default.code), ("tests", &default.tests)] {
        for (n, f) in s.families.iter().enumerate() {
            let likeness = f.likeness.map_or("-".to_string(), |l| format!("{l:.4}"));
            for m in &f.members {
                let (first, last) = r.lines[m.def];
                let set = m.exact.map_or("-".to_string(), |(set, _)| set.to_string());
                out.push_str(&format!(
                    "{name}\t{}\t{}\t{likeness}\t{}\t{first}\t{last}\t{set}\n",
                    n + 1,
                    key(f.level),
                    r.defs[m.def].address,
                ));
            }
        }
    }
    out
}

#[test]
#[ignore]
fn duplication_reports() {
    let _lock = heavy();
    let out = out_dir();
    let tuned = tuning();
    let (run, params) = tuned
        .clone()
        .unwrap_or_else(|| (ALIKE_RUN, Params::new(u64::from(DUPES_MIN_SIZE))));
    let suffix = match &tuned {
        Some((run, p)) => format!(
            "-{run}-{}-{}-{}",
            p.threshold, p.alike_min_size, p.values_share
        ),
        None => String::new(),
    };
    for p in projects(true) {
        // Indexed first, so that the time is of what `dupes` does after the index.
        index_project(&p, &out);
        let t = Instant::now();
        let r = read_project(&p, &out, run);
        let reports: Vec<(Level, Report)> = LEVELS
            .iter()
            .map(|&cut| (cut, report(&r.defs, cut, &params)))
            .collect();
        let took = t.elapsed();
        let (_, default) = reports.last().unwrap();
        let levels = levels_text(&reports);
        std::fs::write(out.join(format!("{}{suffix}-levels.txt", p.name)), &levels).unwrap();
        std::fs::write(
            out.join(format!("{}{suffix}-families.tsv", p.name)),
            families_text(&r, default),
        )
        .unwrap();
        eprintln!(
            "{}: {} definitions; read and reported at four cuts in {:.2} s",
            p.name,
            r.defs.len(),
            took.as_secs_f64()
        );
    }
}

// ---------------------------------------------------------------------------------------
// Many alike definitions
// ---------------------------------------------------------------------------------------

/// A small fixed generator (xorshift64*), so the tree is the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// How many statement shapes [`statement`] knows.
const SHAPES: u64 = 10;

/// A statement of shape `shape`, indented four spaces, with names and numbers from `rng`.
fn statement(shape: u64, rng: &mut Rng) -> String {
    let a = rng.below(10);
    let b = rng.below(10);
    let n = rng.below(1000);
    match shape {
        0 => format!("    t{a} = t{b} + {n}\n"),
        1 => format!("    if t{a} > {n}:\n        t{b} = t{a} - 1\n"),
        2 => format!("    out.append(t{a} * {n})\n"),
        3 => format!("    for i in range({n}):\n        t{a} += i\n"),
        4 => format!("    t{a} = helper(t{b}, key=\"k{n}\")\n"),
        5 => format!("    while t{a} < {n}:\n        t{a} = t{a} * 2 + t{b}\n"),
        6 => format!("    t{a}, t{b} = t{b}, t{a}\n"),
        7 => format!("    assert t{a} != {n}, \"m{n}\"\n"),
        8 => format!("    with open(name) as fh:\n        t{a} = fh.read({n})\n"),
        _ => format!(
            "    try:\n        t{a} = int(t{b})\n    except ValueError:\n        t{a} = {n}\n"
        ),
    }
}

#[test]
#[ignore]
fn two_thousand_alike_definitions_finish() {
    const FUNCTIONS: usize = 2000;
    const STATEMENTS: usize = 40;
    const OWN: usize = 2;
    const PER_FILE: usize = 50;
    let mut rng = Rng(0x6d6f_6e74_6a6f_6965);
    let common: Vec<(u64, String)> = (0..STATEMENTS)
        .map(|_| {
            let shape = rng.below(SHAPES);
            (shape, statement(shape, &mut rng))
        })
        .collect();
    let repo = TestRepo::new();
    for file in 0..FUNCTIONS / PER_FILE {
        let mut text = String::new();
        for f in file * PER_FILE..(file + 1) * PER_FILE {
            // Its own few: statements of another shape in two places. Two give a lowest
            // likeness of some 0.7 between two functions; four bring most pairs down to
            // the threshold, where the joining was a hundred times slower when written.
            let mut own: BTreeMap<usize, String> = BTreeMap::new();
            while own.len() < OWN {
                let at = rng.below(STATEMENTS as u64) as usize;
                let shape = (common[at].0 + 1 + rng.below(SHAPES - 1)) % SHAPES;
                own.insert(at, statement(shape, &mut rng));
            }
            text.push_str(&format!("def f_{f:04}(name, out, helper):\n"));
            for v in 0..10 {
                text.push_str(&format!("    t{v} = {v}\n"));
            }
            for (at, (_, s)) in common.iter().enumerate() {
                text.push_str(own.get(&at).unwrap_or(s));
            }
            text.push_str("    return out\n\n\n");
        }
        repo.write(&format!("gen/m{file:02}.py"), text);
    }
    repo.commit("generated");
    let store = tempfile::tempdir().unwrap();
    let store = store.path().join("s.db");
    run_in(&store, &repo, &["index"], 0);
    let t = Instant::now();
    let out = run_in(&store, &repo, &["dupes", "--json"], 0);
    let took = t.elapsed();
    let json: Value = serde_json::from_str(&out.stdout).expect("JSON output");
    let families = found_families(&json);
    let alike: Vec<&FoundFamily> = families.iter().filter(|f| f.level == "alike").collect();
    let lowest = alike
        .iter()
        .filter_map(|f| f.likeness)
        .fold(f64::INFINITY, f64::min);
    eprintln!(
        "{FUNCTIONS} alike definitions: dupes took {:.2} s after the index; {} families, \
         {} alike, the largest alike of {} members, the lowest likeness {lowest:.3}",
        took.as_secs_f64(),
        families.len(),
        alike.len(),
        alike.iter().map(|f| f.members.len()).max().unwrap_or(0)
    );
    assert!(
        !alike.is_empty(),
        "no alike family among the generated definitions"
    );
}
