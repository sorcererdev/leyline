//! The properties of design section 11, through the binary: a mechanical rename and a
//! mechanical module move change nothing in meaning, and the output depends only on the
//! history, not on the thread count, the indexing order or an interrupted index.
//!
//! `mechanical_rename_property` reads the httpx corpus and is ignored like the tests of
//! `corpus.rs`. Run it with:
//! `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test properties mechanical_rename_property -- --ignored`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::{Value, json};
use sorcerer_leyline_testkit::{Snapshot, TestRepo};

/// `montjoie -C <repo> --store <store> <args>` with `threads` worker threads; stdout.
fn montjoie(repo: &Path, store: &Path, args: &[&str], threads: u32) -> String {
    let home = common::empty_home();
    let out = Command::new(env!("CARGO_BIN_EXE_montjoie"))
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args)
        .env("RAYON_NUM_THREADS", threads.to_string())
        .env("MONTJOIE_SCIP_PYTHON", common::NO_INDEXER)
        .env("MONTJOIE_HOME", home.path())
        .output()
        .expect("run montjoie");
    assert!(
        out.status.success(),
        "montjoie {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// Address to `shape` of every definition at `rev`.
fn shapes(repo: &Path, store: &Path, rev: &str) -> BTreeMap<String, String> {
    let v: Value =
        serde_json::from_str(&montjoie(repo, store, &["defs", "--json", "--at", rev], 8)).unwrap();
    v["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["address"].as_str().unwrap().to_string(),
                d["shape"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The file part of an address.
fn path_of(address: &str) -> &str {
    address.split_once(':').map_or(address, |(p, _)| p)
}

/// `text` with every whole-word occurrence of `old` replaced by `new` (a word is a run
/// of ASCII letters, digits and underscores).
fn replace_word(text: &str, old: &str, new: &str) -> String {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = text[at..].find(old) {
        let start = at + found;
        let end = start + old.len();
        let before = start == 0 || !word(bytes[start - 1]);
        let after = end == bytes.len() || !word(bytes[end]);
        out.push_str(&text[at..start]);
        out.push_str(if before && after { new } else { old });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// The `diff --json --no-deps` of two commits, parsed, with `from` and `to` removed.
fn diff(repo: &Path, store: &Path, a: &str, b: &str) -> Value {
    let mut v: Value = serde_json::from_str(&montjoie(
        repo,
        store,
        &["diff", a, b, "--json", "--no-deps"],
        8,
    ))
    .unwrap();
    let o = v.as_object_mut().unwrap();
    o.remove("from");
    o.remove("to");
    v
}

/// What `diff` must say of a mechanical rename from `before` to `after` (two commits'
/// shapes): the renamed definitions under `moved` (`references_updated` when their own
/// text changed, by a recursive call), every other definition whose text changed under
/// `references_updated`, nothing else, and the other changed files as formatting only.
fn mechanical_diff(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    renamed: &[(String, String)],
    changed_files: &BTreeSet<String>,
) -> Value {
    let mut moved: Vec<(String, Value)> = renamed
        .iter()
        .map(|(from, to)| {
            let own = before[from] != after[to];
            (
                to.clone(),
                json!({ "from": from, "to": to, "references_updated": own, "guess": null }),
            )
        })
        .collect();
    moved.sort_by(|a, b| a.0.cmp(&b.0));
    let updated: Vec<String> = after
        .iter()
        .filter(|(address, shape)| before.get(*address).is_some_and(|old| old != *shape))
        .map(|(address, _)| address.clone())
        .collect();
    let listed: BTreeSet<&str> = updated
        .iter()
        .map(|a| path_of(a))
        .chain(renamed.iter().map(|(_, to)| path_of(to)))
        .collect();
    let formatting = changed_files
        .iter()
        .filter(|f| !listed.contains(f.as_str()))
        .count();
    json!({
        "added": [],
        "removed": [],
        "changed": [],
        "reordered": [],
        "moved": moved.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "references_updated": updated
            .iter()
            .map(|a| json!({ "address": a, "guess": null }))
            .collect::<Vec<_>>(),
        "formatting_only_files": formatting,
        "dependency_half": { "languages": [common::no_indexer("python")] },
        "through_dependency": null
    })
}

/// A snapshot of `files` with no parent, or with the given one.
fn snapshot(parents: Vec<usize>, files: &BTreeMap<String, String>) -> Snapshot {
    Snapshot {
        parents,
        files: files.iter().map(|(p, c)| (p.clone(), c.clone())).collect(),
    }
}

// ---------------------------------------------------------------------------------------
// Mechanical rename over the httpx corpus

const HTTPX_COMMIT: &str = "26d48e0634e6ee9cdc0533996db289ce4b430177";

/// Ten functions and methods of httpx whose names are unique in the package and appear
/// in no string: (file, qualified name).
const RENAMED: [(&str, &str); 10] = [
    ("httpx/_client.py", "BaseClient._build_auth"),
    ("httpx/_client.py", "BaseClient._enforce_trailing_slash"),
    ("httpx/_multipart.py", "_format_form_param"),
    ("httpx/_models.py", "Response._get_content_decoder"),
    ("httpx/_client.py", "_port_or_default"),
    ("httpx/_models.py", "_normalize_header_key"),
    ("httpx/_utils.py", "get_environment_proxies"),
    ("httpx/_utils.py", "primitive_value_to_str"),
    ("httpx/_utils.py", "peek_filelike_length"),
    ("httpx/_transports/default.py", "map_httpcore_exceptions"),
];

fn httpx_files() -> BTreeMap<String, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/corpora/httpx");
    assert!(
        root.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        root.display()
    );
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(args)
            .output()
            .expect("run git");
        assert!(out.status.success(), "git {args:?} failed");
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["ls-tree", "-r", "--name-only", HTTPX_COMMIT, "httpx"])
        .lines()
        .filter(|p| p.ends_with(".py"))
        .map(|p| {
            (
                p.to_string(),
                git(&["show", &format!("{HTTPX_COMMIT}:{p}")]),
            )
        })
        .collect()
}

#[test]
#[ignore = "needs the corpora: scripts/fetch-corpora.sh"]
fn mechanical_rename_property() {
    let files = httpx_files();
    for (file, qualified) in RENAMED {
        let (container, name) = qualified.rsplit_once('.').unwrap_or(("", qualified));
        let new_name = format!("{name}_renamed");
        let renamed: BTreeMap<String, String> = files
            .iter()
            .map(|(p, c)| (p.clone(), replace_word(c, name, &new_name)))
            .collect();
        let changed_files: BTreeSet<String> = files
            .keys()
            .filter(|p| files[*p] != renamed[*p])
            .cloned()
            .collect();
        let r = TestRepo::new();
        let ids = r.import(&[snapshot(vec![], &files), snapshot(vec![0], &renamed)]);
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        let before = shapes(r.path(), &store, &ids[0]);
        let after = shapes(r.path(), &store, &ids[1]);
        let from = format!("{file}:{qualified}");
        let to = if container.is_empty() {
            format!("{file}:{new_name}")
        } else {
            format!("{file}:{container}.{new_name}")
        };
        assert!(
            before.contains_key(&from) && after.contains_key(&to),
            "{from} -> {to}"
        );
        let expected = mechanical_diff(&before, &after, &[(from.clone(), to)], &changed_files);
        assert!(
            !expected["references_updated"]
                .as_array()
                .unwrap()
                .is_empty(),
            "{from} has callers"
        );
        assert_eq!(
            diff(r.path(), &store, &ids[0], &ids[1]),
            expected,
            "renaming {from}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// Mechanical module move over a small package

/// The three modules of the fixture that move, as (old name, new name), and what each
/// defines.
const MODULES: [(&str, &str, &str); 3] = [
    (
        "wording",
        "phrasing",
        "def clean(text):\n    words = text.split()\n    return \" \".join(w.strip() for w in words)\n\n\n\
         def initials(text):\n    parts = clean(text).split(\" \")\n    return \"\".join(p[0] for p in parts if p)\n",
    ),
    (
        "numeric",
        "amounts",
        "def parse_amount(raw):\n    digits = raw.replace(\",\", \"\")\n    return round(float(digits), 2)\n\n\n\
         def to_cents(raw):\n    value = parse_amount(raw)\n    return int(value * 100)\n",
    ),
    (
        "calendar_util",
        "days",
        "def parse_day(raw):\n    year, month, day = raw.split(\"-\")\n    return int(year), int(month), int(day)\n",
    ),
];

/// The importers of the fixture, given the three modules' current names. With
/// `qualified`, some import a module and call through its name (`import pkg.m` then
/// `pkg.m.f()`, `from pkg import m` then `m.f()`); without, every importer uses
/// `from pkg.m import f` and names the module only in that line.
fn importers(names: [&str; 3], qualified: bool) -> BTreeMap<String, String> {
    let [w, n, c] = names;
    let mut files = BTreeMap::new();
    if qualified {
        files.insert(
            "app/report.py".to_string(),
            format!(
                "import pkg.{w}\nfrom pkg import {n}\n\n\ndef line(name, raw):\n    \
                 return pkg.{w}.clean(name) + \" \" + str({n}.to_cents(raw))\n"
            ),
        );
        files.insert(
            "app/cli.py".to_string(),
            format!(
                "from pkg.{c} import parse_day\nimport pkg.{n}\n\n\ndef main(args):\n    \
                 day = parse_day(args[0])\n    return day, pkg.{n}.parse_amount(args[1])\n"
            ),
        );
        files.insert(
            "pkg/export.py".to_string(),
            format!(
                "from pkg import {c}, {w}\n\n\ndef row(name, raw_day):\n    \
                 return [{w}.initials(name), {c}.parse_day(raw_day)]\n"
            ),
        );
    } else {
        files.insert(
            "app/report.py".to_string(),
            format!(
                "from pkg.{w} import clean\nfrom pkg.{n} import to_cents\n\n\ndef line(name, raw):\n    \
                 return clean(name) + \" \" + str(to_cents(raw))\n"
            ),
        );
        files.insert(
            "app/cli.py".to_string(),
            format!(
                "from pkg.{c} import parse_day\nfrom pkg.{n} import parse_amount\n\n\ndef main(args):\n    \
                 day = parse_day(args[0])\n    return day, parse_amount(args[1])\n"
            ),
        );
        files.insert(
            "pkg/export.py".to_string(),
            format!(
                "from pkg.{c} import parse_day\nfrom pkg.{w} import initials\n\n\ndef row(name, raw_day):\n    \
                 return [initials(name), parse_day(raw_day)]\n"
            ),
        );
    }
    files
}

/// The whole fixture, given the three modules' current names.
fn package(names: [&str; 3], qualified: bool) -> BTreeMap<String, String> {
    let mut files = importers(names, qualified);
    files.insert("pkg/__init__.py".to_string(), String::new());
    files.insert("app/__init__.py".to_string(), String::new());
    for (name, (_, _, source)) in names.iter().zip(MODULES) {
        files.insert(format!("pkg/{name}.py"), source.to_string());
    }
    files
}

fn module_move_property(qualified: bool) {
    let original = [MODULES[0].0, MODULES[1].0, MODULES[2].0];
    for (i, (old, new, _)) in MODULES.iter().enumerate() {
        let mut names = original;
        names[i] = new;
        let before_files = package(original, qualified);
        let after_files = package(names, qualified);
        let changed_files: BTreeSet<String> = after_files
            .iter()
            .filter(|(p, c)| before_files.get(*p) != Some(c))
            .map(|(p, _)| p.clone())
            .collect();
        let r = TestRepo::new();
        let ids = r.import(&[
            snapshot(vec![], &before_files),
            snapshot(vec![0], &after_files),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        let before = shapes(r.path(), &store, &ids[0]);
        let after = shapes(r.path(), &store, &ids[1]);
        let module = (format!("pkg/{old}.py"), format!("pkg/{new}.py"));
        // The moved module's own file is a rename, not a formatting change.
        let mut others = changed_files.clone();
        others.remove(&module.1);
        let expected = mechanical_diff(&before, &after, &[module], &others);
        assert!(
            !expected["references_updated"]
                .as_array()
                .unwrap()
                .is_empty(),
            "{old} has importers"
        );
        assert_eq!(
            diff(r.path(), &store, &ids[0], &ids[1]),
            expected,
            "moving pkg/{old}.py to pkg/{new}.py"
        );
    }
}

#[test]
fn mechanical_module_move_property() {
    module_move_property(true);
}

/// The part of `mechanical_module_move_property` that holds today: importers that name
/// the moved module only in `from pkg.m import f`.
#[test]
fn mechanical_module_move_property_from_imports() {
    module_move_property(false);
}

// ---------------------------------------------------------------------------------------
// Determinism over a generated history

/// xorshift64*, seeded through splitmix64.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    /// A number in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    }
}

/// A function of the generated history: its name, a number that varies its body, and the
/// function in the same file it calls, if any.
#[derive(Clone)]
struct Func {
    name: String,
    variant: u32,
    calls: Option<String>,
}

impl Func {
    fn source(&self) -> String {
        let v = self.variant;
        let call = match &self.calls {
            Some(callee) => format!("    out.extend({callee}(items))\n"),
            None => String::new(),
        };
        format!(
            "def {}(items):\n    out = []\n    for item in items:\n        if item > {v}:\n            \
             out.append(item * {v})\n{call}    return out, len(out) + {v}\n",
            self.name
        )
    }
}

/// The files of one side of the generated history, by path.
#[derive(Clone)]
struct State {
    files: BTreeMap<String, Vec<Func>>,
    fresh: u32,
}

impl State {
    fn render(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .map(|(p, fs)| {
                let text: Vec<String> = fs.iter().map(Func::source).collect();
                (p.clone(), text.join("\n\n"))
            })
            .collect()
    }

    fn paths_under(&self, dir: &str) -> Vec<String> {
        self.files
            .keys()
            .filter(|p| p.starts_with(dir))
            .cloned()
            .collect()
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        format!("{prefix}{}", self.fresh)
    }

    /// One random change to the files under `dir`, named with `prefix` so that two sides
    /// never invent the same name.
    fn step(&mut self, rng: &mut Rng, dir: &str, prefix: &str) {
        let paths = self.paths_under(dir);
        let path = paths[rng.below(paths.len())].clone();
        let n = self.files[&path].len();
        let i = rng.below(n);
        match rng.below(7) {
            // Edit a body.
            0 => self.files.get_mut(&path).unwrap()[i].variant += 1,
            // Rename a function and its calls.
            1 => {
                let old = self.files[&path][i].name.clone();
                let new = self.fresh(&format!("{prefix}f"));
                for f in self.files.get_mut(&path).unwrap() {
                    if f.name == old {
                        f.name = new.clone();
                    }
                    if f.calls.as_deref() == Some(&old) {
                        f.calls = Some(new.clone());
                    }
                }
            }
            // Move a function, without callers, to another file (perhaps a new one).
            2 if n > 1 => {
                let name = self.files[&path][i].name.clone();
                let called = self.files[&path]
                    .iter()
                    .any(|f| f.calls.as_deref() == Some(&name));
                let mut f = self.files.get_mut(&path).unwrap().remove(i);
                if called || f.calls.is_some() {
                    f.calls = None;
                    for g in self.files.get_mut(&path).unwrap() {
                        if g.calls.as_deref() == Some(&name) {
                            g.calls = None;
                        }
                    }
                }
                let others: Vec<String> = paths.iter().filter(|p| **p != path).cloned().collect();
                let dest = if others.is_empty() || rng.below(4) == 0 {
                    format!("{dir}{}.py", self.fresh("mod"))
                } else {
                    others[rng.below(others.len())].clone()
                };
                self.files.entry(dest).or_default().push(f);
            }
            // Add a function, perhaps calling the last one.
            3 => {
                let calls = self.files[&path].last().map(|f| f.name.clone());
                let name = self.fresh(&format!("{prefix}f"));
                let variant = 10 + rng.below(50) as u32;
                let calls = if rng.below(2) == 0 { calls } else { None };
                self.files.get_mut(&path).unwrap().push(Func {
                    name,
                    variant,
                    calls,
                });
            }
            // Delete a function; its callers stop calling it.
            4 if n > 1 => {
                let gone = self.files.get_mut(&path).unwrap().remove(i).name;
                for f in self.files.get_mut(&path).unwrap() {
                    if f.calls.as_deref() == Some(&gone) {
                        f.calls = None;
                    }
                }
            }
            // Rename the file.
            5 => {
                let fs = self.files.remove(&path).unwrap();
                let to = format!("{dir}{}.py", self.fresh("mod"));
                self.files.insert(to, fs);
            }
            // Swap two functions.
            _ if n > 1 => {
                let j = (i + 1) % n;
                self.files.get_mut(&path).unwrap().swap(i, j);
            }
            _ => self.files.get_mut(&path).unwrap()[i].variant += 1,
        }
    }
}

/// A 60-commit history: 20 commits on `main`, then `main` and `branch-a` alternate for 36
/// (each side changes only its own directory, so the merge is the union), a merge, and
/// 3 more commits on `main`. Returns the repository and the commit ids.
fn generated_history() -> (TestRepo, Vec<String>) {
    let mut rng = Rng::new(13);
    let mut state = State {
        files: BTreeMap::new(),
        fresh: 0,
    };
    for (dir, prefix) in [("m/", "m"), ("a/", "a")] {
        for _ in 0..2 {
            let path = format!("{dir}{}.py", state.fresh("mod"));
            let mut fs = Vec::new();
            for k in 0..3 {
                fs.push(Func {
                    name: state.fresh(&format!("{prefix}f")),
                    variant: 10 + rng.below(50) as u32,
                    calls: if k > 0 && rng.below(2) == 0 {
                        Some(fs.last().map(|f: &Func| f.name.clone()).unwrap())
                    } else {
                        None
                    },
                });
            }
            state.files.insert(path, fs);
        }
    }
    let mut commits = vec![snapshot(vec![], &state.render())];
    for k in 1..20 {
        let (dir, prefix) = if k % 2 == 0 { ("m/", "m") } else { ("a/", "a") };
        state.step(&mut rng, dir, prefix);
        commits.push(snapshot(vec![k - 1], &state.render()));
    }
    let (mut main, mut side) = (state.clone(), state);
    let (mut main_tip, mut side_tip) = (19, 19);
    for k in 20..56 {
        if k % 2 == 0 {
            main.step(&mut rng, "m/", "m");
            commits.push(snapshot(vec![main_tip], &main.render()));
            main_tip = k;
        } else {
            side.step(&mut rng, "a/", "a");
            commits.push(snapshot(vec![side_tip], &side.render()));
            side_tip = k;
        }
    }
    // The merge: `main`'s files under m/ and `branch-a`'s under a/.
    main.files.retain(|p, _| p.starts_with("m/"));
    for (p, fs) in &side.files {
        if p.starts_with("a/") {
            main.files.insert(p.clone(), fs.clone());
        }
    }
    main.fresh = main.fresh.max(side.fresh);
    commits.push(snapshot(vec![main_tip, side_tip], &main.render()));
    for k in 57..60 {
        let (dir, prefix) = if k % 2 == 0 { ("m/", "m") } else { ("a/", "a") };
        main.step(&mut rng, dir, prefix);
        commits.push(snapshot(vec![k - 1], &main.render()));
    }
    assert_eq!(commits.len(), 60);
    let r = TestRepo::new();
    let ids = r.import(&commits);
    r.git(&["update-ref", "refs/heads/main", &ids[59]]);
    r.git(&["update-ref", "refs/heads/branch-a", &ids[side_tip]]);
    (r, ids)
}

/// The addresses of every definition at HEAD.
fn addresses_at_head(repo: &Path, store: &Path, threads: u32) -> Vec<String> {
    let v: Value =
        serde_json::from_str(&montjoie(repo, store, &["defs", "--json"], threads)).unwrap();
    v["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["address"].as_str().unwrap().to_string())
        .collect()
}

/// `lineage --json` for every definition at HEAD, concatenated, from an indexed store.
fn every_lineage(repo: &Path, store: &Path, threads: u32) -> String {
    let addresses = addresses_at_head(repo, store, threads);
    assert!(addresses.len() > 10, "{addresses:?}");
    addresses
        .iter()
        .map(|a| montjoie(repo, store, &["lineage", a, "--json"], threads))
        .collect()
}

fn fresh_store(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    dir.path().join(format!("{name}.db"))
}

#[test]
fn output_is_identical_across_threads_and_indexing_orders() {
    let started = Instant::now();
    let (r, ids) = generated_history();
    let dir = tempfile::tempdir().unwrap();
    let orders: [&[&str]; 3] = [&["HEAD"], &["branch-a", "HEAD"], &["HEAD", "branch-a"]];
    let configs: Vec<(u32, &[&str])> = [1, 8]
        .into_iter()
        .flat_map(|threads| orders.map(|order| (threads, order)))
        .collect();
    // Each configuration has its own store, so they run side by side.
    let repo = r.path();
    let outputs: Vec<(String, String)> = std::thread::scope(|scope| {
        let runs: Vec<_> = configs
            .iter()
            .map(|&(threads, order)| {
                let (ids, dir) = (&ids, &dir);
                scope.spawn(move || {
                    let store = fresh_store(dir, &format!("{threads}-{}", order.join("-")));
                    for rev in order {
                        montjoie(repo, &store, &["index", rev], threads);
                    }
                    let lineages = every_lineage(repo, &store, threads);
                    let diff = montjoie(
                        repo,
                        &store,
                        &["diff", &ids[0], "HEAD", "--json", "--no-deps"],
                        threads,
                    );
                    (lineages, diff)
                })
            })
            .collect();
        runs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (lineages, diff) = &outputs[0];
    // The output says something: events beyond creation, and a diff that lists changes.
    assert!(lineages.contains("\"kind\": \"renamed\""), "{lineages}");
    assert!(lineages.contains("\"kind\": \"moved\""), "{lineages}");
    assert!(
        lineages.contains("\"kind\": \"body_changed\""),
        "{lineages}"
    );
    let v: Value = serde_json::from_str(diff).unwrap();
    assert!(!v["changed"].as_array().unwrap().is_empty(), "{diff}");
    for ((threads, order), (l, d)) in configs.iter().zip(&outputs).skip(1) {
        assert!(
            l == lineages,
            "lineages differ with {threads} threads, order {order:?}"
        );
        assert!(
            d == diff,
            "diff differs with {threads} threads, order {order:?}"
        );
    }
    eprintln!(
        "output_is_identical_across_threads_and_indexing_orders: {:.1} s",
        started.elapsed().as_secs_f64()
    );
}

#[test]
fn an_interrupted_index_matches_an_uninterrupted_one_through_the_binary() {
    let started = Instant::now();
    let (r, ids) = generated_history();
    let dir = tempfile::tempdir().unwrap();
    let interrupted = fresh_store(&dir, "interrupted");
    // A commit on `branch-a` midway through the two branches: an index that stopped
    // there, then resumed.
    let mid = &ids[39];
    let first: Value = serde_json::from_str(&montjoie(
        r.path(),
        &interrupted,
        &["index", mid, "--json"],
        8,
    ))
    .unwrap();
    assert!(first["commits"].as_u64().unwrap() < 60, "{first}");
    let second: Value = serde_json::from_str(&montjoie(
        r.path(),
        &interrupted,
        &["index", "HEAD", "--json"],
        8,
    ))
    .unwrap();
    assert_eq!(second["commits"], 60);
    assert_eq!(second["already_done"], first["commits"]);
    let whole = fresh_store(&dir, "whole");
    montjoie(r.path(), &whole, &["index", "HEAD"], 8);
    let repo = r.path();
    let (resumed, fresh) = std::thread::scope(|scope| {
        let resumed = scope.spawn(|| every_lineage(repo, &interrupted, 8));
        let fresh = scope.spawn(|| every_lineage(repo, &whole, 8));
        (resumed.join().unwrap(), fresh.join().unwrap())
    });
    assert!(
        resumed == fresh,
        "an interrupted index gives other lineages"
    );
    eprintln!(
        "an_interrupted_index_matches_an_uninterrupted_one_through_the_binary: {:.1} s",
        started.elapsed().as_secs_f64()
    );
}

// ---------------------------------------------------------------------------------------
// Guesses are shown

/// Every event that carries a guess is in `lineage`'s default human output, with its
/// score: for each definition at HEAD, the lines of each commit that end with a score
/// are as many as that commit's events with a guess in `lineage --json` (which carries
/// every event), and the scores are the same. Returns how many guessed events were of
/// the kinds the default output otherwise leaves out.
fn guesses_are_shown(repo: &Path, store: &Path) -> usize {
    let mut quiet = 0;
    for address in addresses_at_head(repo, store, 8) {
        let v: Value =
            serde_json::from_str(&montjoie(repo, store, &["lineage", &address, "--json"], 8))
                .unwrap();
        let human = montjoie(repo, store, &["lineage", &address], 8);
        // (short commit, score as printed), sorted.
        let mut expected: Vec<(String, String)> = Vec::new();
        for e in v["events"].as_array().unwrap() {
            let Some(guess) = e["guess"].as_f64() else {
                continue;
            };
            let kind = e["kind"].as_str().unwrap();
            if ["references_updated", "members_changed", "moved_with_parent"].contains(&kind) {
                quiet += 1;
            }
            expected.push((
                e["commit"].as_str().unwrap()[..7].to_string(),
                format!("{guess:.2}"),
            ));
        }
        let mut shown: Vec<(String, String)> = human
            .lines()
            .skip(1)
            .filter_map(|line| {
                let (_, score) = line.rsplit_once("  (guess ")?;
                let commit = line.split("  ").nth(1)?;
                Some((commit.to_string(), score.strip_suffix(')')?.to_string()))
            })
            .collect();
        expected.sort();
        shown.sort();
        assert_eq!(shown, expected, "{address}:\n{human}");
    }
    quiet
}

#[test]
fn every_guess_is_shown_in_the_default_lineage() {
    let dir = tempfile::tempdir().unwrap();
    let (r, _) = generated_history();
    guesses_are_shown(r.path(), &fresh_store(&dir, "generated"));
    // A history made to have guessed events of the kinds otherwise left out.
    let (r, _, _) = common::guessed_class();
    let quiet = guesses_are_shown(r.path(), &fresh_store(&dir, "scripted"));
    assert!(quiet >= 2, "only {quiet} guessed events of the quiet kinds");
}
