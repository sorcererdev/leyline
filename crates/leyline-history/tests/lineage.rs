//! Walking history into lineages: each test scripts a history with `TestRepo`, indexes
//! it, and asserts lineage ids and events.

use std::collections::BTreeMap;

use sorcerer_leyline_history::{
    CommitId, Error, HistorySummary, IgnoreSet, Options, Repo, copy_work_on_this_thread, events_at,
    file_lineages, history_parses_on_this_thread, index_history, index_tree, lineages_at,
    tree_listings_on_this_thread,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::{FileDefs, Hash};
use sorcerer_leyline_store::{
    CommitRecord, Event, EventKind, FileState, Holder, LineageId, LineageStore, Oid, SqliteStore,
    Store, StoreError,
};
use sorcerer_leyline_testkit::{Snapshot, TestRepo};

mod common;

use EventKind::*;
use common::{assert_invariants, indexed, open_store};

const TWO_FNS: &str = "def f():\n    return 1\n\n\ndef g():\n    return 2\n";
/// `f` with a statement added: its `shape` and `skeleton` both change.
const F_EDITED: &str = "def f():\n    print(1)\n    return 1\n\n\ndef g():\n    return 2\n";
/// `g` with a statement added.
const G_EDITED: &str = "def f():\n    return 1\n\n\ndef g():\n    print(2)\n    return 2\n";
/// Both edits.
const BOTH_EDITED: &str =
    "def f():\n    print(1)\n    return 1\n\n\ndef g():\n    print(2)\n    return 2\n";

struct H {
    r: TestRepo,
    repo: Repo,
    dir: tempfile::TempDir,
    store: SqliteStore,
}

impl H {
    fn new() -> H {
        let r = TestRepo::new();
        let repo = Repo::discover(r.path()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = open_store(&dir, "store.db");
        H {
            r,
            repo,
            dir,
            store,
        }
    }

    fn id(&self, hex: &str) -> CommitId {
        self.repo.resolve(hex).unwrap()
    }

    fn index(&mut self, tips: &[&str]) -> HistorySummary {
        self.index_with(tips, &Options::default())
    }

    fn index_with(&mut self, tips: &[&str], options: &Options) -> HistorySummary {
        let tips: Vec<CommitId> = tips.iter().map(|t| self.id(t)).collect();
        let summary =
            index_history(&self.repo, &mut self.store, grammars(), &tips, options).unwrap();
        assert_invariants(&self.repo, &self.store, &tips, options);
        summary
    }

    /// The lineage of `path:name` at a commit.
    fn lineage(&self, commit: &str, path: &str, name: &str) -> LineageId {
        lineage_in(&self.repo, &self.store, &self.id(commit), path, name)
    }

    fn events(&self, lineage: LineageId) -> Vec<Event> {
        self.store.events(lineage).unwrap()
    }

    /// A lineage's events as (commit, kind).
    fn kinds(&self, lineage: LineageId) -> Vec<(Oid, EventKind)> {
        self.events(lineage)
            .into_iter()
            .map(|e| (e.commit, e.kind))
            .collect()
    }

    fn oid(&self, hex: &str) -> Oid {
        self.id(hex).0
    }

    /// The events recorded at one commit, over every lineage present at any commit.
    fn events_at(&self, tip: &str, commit: &str) -> Vec<Event> {
        let at = self.oid(commit);
        all_events(&self.repo, &self.store, &self.id(tip))
            .into_values()
            .flatten()
            .filter(|e| e.commit == at)
            .collect()
    }
}

fn lineage_in(
    repo: &Repo,
    store: &SqliteStore,
    commit: &CommitId,
    path: &str,
    name: &str,
) -> LineageId {
    lineages_at(repo, store, commit, &Options::default())
        .unwrap()
        .into_iter()
        .find(|t| t.def.path == path && t.def.def.name == name)
        .unwrap_or_else(|| panic!("no {path}:{name} at the commit"))
        .lineage
}

/// Every lineage present at `at` or any of its ancestors, with its events as seen from
/// `at`.
fn all_events(repo: &Repo, store: &SqliteStore, at: &CommitId) -> BTreeMap<LineageId, Vec<Event>> {
    let mut out = BTreeMap::new();
    for c in repo.walk(std::slice::from_ref(at)).unwrap() {
        for t in lineages_at(repo, store, &c.id, &Options::default()).unwrap() {
            out.entry(t.lineage)
                .or_insert_with(|| events_at(repo, store, t.lineage, at).unwrap());
        }
    }
    out
}

/// Stores for `repo` indexed three ways: `a` then `b`, both at once, `b` then `a`; each
/// then with `then`, and checked for the invariants at every commit.
fn three_orders(
    repo: &Repo,
    dir: &tempfile::TempDir,
    a: &CommitId,
    b: &CommitId,
    then: &[CommitId],
) -> Vec<SqliteStore> {
    let orders: [Vec<Vec<CommitId>>; 3] = [
        vec![vec![a.clone()], vec![b.clone()]],
        vec![vec![a.clone(), b.clone()]],
        vec![vec![b.clone()], vec![a.clone()]],
    ];
    let all: Vec<CommitId> = [a.clone(), b.clone()]
        .into_iter()
        .chain(then.iter().cloned())
        .collect();
    let mut stores = Vec::new();
    for (n, mut runs) in orders.into_iter().enumerate() {
        runs.push(then.to_vec());
        let (store, _) = indexed(repo, dir, &format!("s{n}.db"), &runs).unwrap();
        assert_invariants(repo, &store, &all, &Options::default());
        stores.push(store);
    }
    stores
}

fn summary(commits: u32, processed: u32, events: u32) -> HistorySummary {
    HistorySummary {
        commits,
        processed,
        already_done: commits - processed,
        events,
        shallow: false,
        rebuilt: false,
    }
}

#[test]
fn a_root_commit_creates_every_definition() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.write("b.py", "class C:\n    def m(self):\n        return 1\n");
    h.r.write("notes.txt", "notes\n");
    let c1 = h.r.commit("c1");
    // Modules, f, g; and C, C.m.
    assert_eq!(h.index(&[&c1]), summary(1, 1, 6));
    let tracked = lineages_at(&h.repo, &h.store, &h.id(&c1), &Options::default()).unwrap();
    let names: Vec<(&str, &str)> = tracked
        .iter()
        .map(|t| (t.def.path.as_str(), t.def.def.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("a.py", ""),
            ("a.py", "f"),
            ("a.py", "g"),
            ("b.py", ""),
            ("b.py", "C"),
            ("b.py", "C.m")
        ]
    );
    for t in &tracked {
        let expected = LineageId::derive(&h.oid(&c1), &t.def.path, &t.def.def.name);
        assert_eq!(t.lineage, expected);
        let events = h.events(t.lineage);
        assert_eq!(events.len(), 1);
        let e = &events[0];
        assert_eq!((e.kind, e.seq, &e.commit), (Created, 0, &h.oid(&c1)));
        assert_eq!(
            (e.path.as_str(), e.name.as_str()),
            (t.def.path.as_str(), t.def.def.name.as_str())
        );
        assert_eq!((&e.from, &e.copied_from, e.guess), (&None, &None, None));
    }
}

#[test]
fn an_edit_continues_the_lineage() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    h.r.write("a.py", F_EDITED);
    let c2 = h.r.commit("c2");
    h.index(&[&c2]);
    let f = h.lineage(&c1, "a.py", "f");
    assert_eq!(h.lineage(&c2, "a.py", "f"), f);
    assert_eq!(
        h.kinds(f),
        [(h.oid(&c1), Created), (h.oid(&c2), BodyChanged)]
    );
    let g = h.lineage(&c2, "a.py", "g");
    assert_eq!(h.kinds(g), [(h.oid(&c1), Created)]);
}

#[test]
fn a_file_gaining_a_function_records_members_changed() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    h.r.write("a.py", format!("{TWO_FNS}\n\ndef h():\n    return 3\n"));
    let c2 = h.r.commit("c2");
    h.index(&[&c2]);
    let module = h.lineage(&c1, "a.py", "");
    assert_eq!(h.lineage(&c2, "a.py", ""), module);
    assert_eq!(
        h.kinds(module),
        [(h.oid(&c1), Created), (h.oid(&c2), MembersChanged)]
    );
    let f = h.lineage(&c2, "a.py", "f");
    assert_eq!(h.kinds(f), [(h.oid(&c1), Created)]);
}

/// The parameters `index_history` records, as `lineage_params` computes them, from the
/// constants' fingerprint text: then the default ignore set, then each language's
/// name, normalisation version and the fingerprint of its data files.
fn recorded_params(fingerprint: &[u8]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(fingerprint);
    h.update(&IgnoreSet::empty().fingerprint());
    for lang in sorcerer_leyline_lang::all() {
        h.update(lang.name.as_bytes());
        h.update(&[0]);
        h.update(&lang.config.normalization_version.to_le_bytes());
        h.update(&lang.data_fingerprint());
    }
    h.finalize().into()
}

#[test]
fn changing_the_events_version_recomputes() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.commit("c1");
    h.r.write("a.py", format!("{TWO_FNS}\n\ndef h():\n    return 3\n"));
    let c2 = h.r.commit("c2");
    h.index(&[&c2]);
    let events = |h: &H| -> Vec<Event> {
        let module = h.lineage(&c2, "a.py", "");
        h.events(module)
    };
    let before = events(&h);
    let current = sorcerer_leyline_history::params::fingerprint();
    let text = String::from_utf8(current.clone()).unwrap();
    assert_eq!(text.lines().last(), Some("EVENTS_VERSION=7"));
    // Recording the current parameters again changes nothing: this is the formula.
    h.store.begin_lineages(&recorded_params(&current)).unwrap();
    let s = h.index(&[&c2]);
    assert_eq!((s.processed, s.already_done), (0, 2));
    // A store built before EVENTS_VERSION, whose fingerprint lacked that line, is
    // recomputed in full.
    let old = text.strip_suffix("EVENTS_VERSION=7\n").unwrap();
    h.store
        .begin_lineages(&recorded_params(old.as_bytes()))
        .unwrap();
    let s = h.index(&[&c2]);
    assert_eq!((s.processed, s.already_done), (2, 0));
    assert_eq!(events(&h), before);
}

#[test]
fn a_rename_keeps_the_lineage_id() {
    let mut h = H::new();
    let body = "    total = 0\n    for i in items:\n        total += i\n    return total\n";
    h.r.write(
        "a.py",
        format!("def f(items):\n{body}\n\ndef g():\n    return 2\n"),
    );
    let c1 = h.r.commit("c1");
    h.r.write(
        "a.py",
        format!("def h(items):\n{body}\n\ndef g():\n    return 2\n"),
    );
    let c2 = h.r.commit("c2");
    h.index(&[&c2]);
    let l = h.lineage(&c2, "a.py", "h");
    assert_eq!(l, LineageId::derive(&h.oid(&c1), "a.py", "f"));
    let events = h.events(l);
    assert_eq!(events.len(), 2);
    assert_eq!((events[0].kind, events[0].name.as_str()), (Created, "f"));
    assert_eq!((events[1].kind, events[1].name.as_str()), (Renamed, "h"));
    assert_eq!(events[1].commit, h.oid(&c2));
    assert_eq!(events[1].from, Some(("a.py".into(), "f".into())));
}

/// Pass 3's score for definition `o` of `old` and `n` of `new`, two Python sources,
/// when their skeletons differ.
fn similarity_of(path: (&str, &str), old: &str, o: &str, new: &str, n: &str) -> f64 {
    use sorcerer_leyline_lang::{Budget, Grammars, for_path, parse_file};
    let a = parse_file(
        grammars().ready(for_path(path.0).unwrap()).unwrap(),
        old.as_bytes(),
        Budget::unlimited(),
    )
    .unwrap();
    let b = parse_file(
        grammars().ready(for_path(path.1).unwrap()).unwrap(),
        new.as_bytes(),
        Budget::unlimited(),
    )
    .unwrap();
    let index = |p: &sorcerer_leyline_lang::ParsedFile, name: &str| {
        p.defs().defs.iter().position(|d| d.name == name).unwrap()
    };
    let (i, j) = (index(&a, o), index(&b, n));
    assert_ne!(a.defs().defs[i].skeleton, b.defs().defs[j].skeleton);
    let (x, y) = (
        a.shingles(i).unwrap().unwrap(),
        b.shingles(j).unwrap().unwrap(),
    );
    sorcerer_leyline_lang::similarity(&x, &y)
}

#[test]
fn a_lineage_carries_on_through_a_link_by_name() {
    // A module-level function becomes a method of a class in another file, its name
    // given a leading underscore and its body half rewritten; nothing uses it.
    let check_tags = "def check_tags(configs, **kwargs):\n    errors = []\n    for config in configs:\n        for tag in config.tags:\n            if not tag.isidentifier():\n                errors.append(\"bad tag \" + tag)\n    if kwargs.get(\"strict\") and errors:\n        raise ValueError(errors)\n    return errors\n";
    let engine = "class Engine:\n    def _check_tags(self):\n        errors = []\n        for config in self.configs:\n            for tag in config.tags:\n                if not tag.isidentifier():\n                    errors.append(\"unknown tag \" + tag)\n        self.log.debug(len(errors))\n        return errors\n";
    let score = similarity_of(
        ("a.py", "b.py"),
        check_tags,
        "check_tags",
        engine,
        "Engine._check_tags",
    );
    assert!((0.25..0.55).contains(&score), "{score}");
    let mut h = H::new();
    h.r.write("a.py", check_tags);
    let c1 = h.r.commit("c1");
    h.r.remove("a.py");
    h.r.write("b.py", engine);
    let c2 = h.r.commit("c2");
    h.index(&[&c2]);
    let l = h.lineage(&c2, "b.py", "Engine._check_tags");
    assert_eq!(l, h.lineage(&c1, "a.py", "check_tags"));
    let events = h.events(l);
    let first = &events[0];
    assert_eq!(
        (
            first.kind,
            &first.commit,
            first.path.as_str(),
            first.name.as_str()
        ),
        (Created, &h.oid(&c1), "a.py", "check_tags")
    );
    let at_c2: Vec<&Event> = events.iter().filter(|e| e.commit == h.oid(&c2)).collect();
    assert_eq!(at_c2.len(), events.len() - 1);
    assert!(
        at_c2
            .iter()
            .any(|e| e.from == Some(("a.py".into(), "check_tags".into()))),
        "{at_c2:?}"
    );
    assert!(at_c2.iter().all(|e| e.guess == Some(score)), "{at_c2:?}");
}

#[test]
fn a_deletion_ends_it_and_a_later_same_name_is_a_new_lineage() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    h.r.write("a.py", "def f():\n    return 1\n");
    let c2 = h.r.commit("c2");
    h.r.write("a.py", TWO_FNS);
    let c3 = h.r.commit("c3");
    h.index(&[&c3]);
    let old = h.lineage(&c1, "a.py", "g");
    let events = h.events(old);
    assert_eq!(
        events
            .iter()
            .map(|e| (e.commit.clone(), e.kind, e.name.as_str()))
            .collect::<Vec<_>>(),
        [(h.oid(&c1), Created, "g"), (h.oid(&c2), Deleted, "g")]
    );
    let new = h.lineage(&c3, "a.py", "g");
    assert_ne!(new, old);
    assert_eq!(new, LineageId::derive(&h.oid(&c3), "a.py", "g"));
    let events = h.events(new);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].kind, events[0].copied_from), (Created, None));
}

/// main: c0 - a1 - a2 (branch A); c0 - b1 - b2 (branch B).
fn two_branches(r: &TestRepo) -> (String, String) {
    r.write("a.py", TWO_FNS);
    r.write(
        "s.py",
        "def total(items):\n    t = 0\n    for i in items:\n        t += i\n    return t\n",
    );
    r.commit("c0");
    r.branch("A");
    r.write("a.py", F_EDITED);
    r.commit("a1");
    r.write("n.py", "def fresh():\n    return 3\n");
    let a = r.commit("a2");
    r.switch("main");
    r.branch("B");
    r.write("a.py", G_EDITED);
    r.commit("b1");
    r.mv("s.py", "t.py");
    r.write(
        "t.py",
        "def sum_all(items):\n    t = 0\n    for i in items:\n        t += i\n    return t\n",
    );
    let b = r.commit("b2");
    (a, b)
}

#[test]
fn lineage_ids_do_not_depend_on_indexing_order() {
    let r = TestRepo::new();
    let (a, b) = two_branches(&r);
    let repo = Repo::discover(r.path()).unwrap();
    let (ta, tb) = (repo.resolve(&a).unwrap(), repo.resolve(&b).unwrap());
    let dir = tempfile::tempdir().unwrap();
    // Compared as seen from each tip, in the order given: not sorted.
    let results: Vec<_> = three_orders(&repo, &dir, &ta, &tb, &[])
        .iter()
        .map(|store| (all_events(&repo, store, &ta), all_events(&repo, store, &tb)))
        .collect();
    assert!(results[0].0.len() > 6, "{}", results[0].0.len());
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn indexing_twice_does_nothing() {
    let mut h = H::new();
    let (a, b) = two_branches(&h.r);
    let first = h.index(&[&a, &b]);
    assert_eq!(
        (first.commits, first.processed, first.already_done),
        (5, 5, 0)
    );
    assert!(first.events > 0);
    assert_eq!(h.index(&[&a, &b]), summary(5, 0, 0));
}

/// A store opened again under the same language data keeps what it has: the second run
/// parses no blob and processes no commit. Opened under other data for one language
/// (its data files changed, with no new normalisation version), it has neither that
/// language's definitions nor any lineage, and the run computes them again, the same.
#[test]
fn a_store_is_kept_under_the_same_language_data_and_extracted_again_under_other() {
    let mut h = H::new();
    let (a, b) = two_branches(&h.r);
    let first = h.index(&[&a, &b]);
    let tip = h.id(&a);
    let tree = index_tree(&h.repo, &mut h.store, grammars(), &tip, &Options::default()).unwrap();
    let events = all_events(&h.repo, &h.store, &tip);
    let path = h.dir.path().join("store.db");

    // The same data files.
    h.store = open_store(&h.dir, "store.db");
    let parses = history_parses_on_this_thread();
    assert_eq!(h.index(&[&a, &b]), summary(5, 0, 0));
    assert_eq!(history_parses_on_this_thread(), parses);
    let warm = index_tree(&h.repo, &mut h.store, grammars(), &tip, &Options::default()).unwrap();
    assert_eq!((warm.parsed, warm.cached), (0, tree.files));

    // Other data files for the language of these files.
    let other: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| {
            let mut data = l.data_fingerprint();
            if sorcerer_leyline_lang::for_path("a.py").is_some_and(|p| p.name == l.name) {
                data[0] ^= 1;
            }
            (l.name, l.config.normalization_version, data)
        })
        .collect();
    h.store = SqliteStore::open(&path, &other).unwrap();
    assert!(matches!(
        lineages_at(&h.repo, &h.store, &tip, &Options::default()),
        Err(Error::NotIndexed(_) | Error::HistoryNotIndexed(_))
    ));
    let cold = index_tree(&h.repo, &mut h.store, grammars(), &tip, &Options::default()).unwrap();
    assert_eq!((cold.parsed, cold.cached), (tree.files, 0));
    let parses = history_parses_on_this_thread();
    assert_eq!(h.index(&[&a, &b]), first);
    assert!(history_parses_on_this_thread() > parses);
    assert_eq!(all_events(&h.repo, &h.store, &tip), events);
}

#[test]
fn an_interrupted_index_resumes() {
    let r = TestRepo::new();
    let mut commits = Vec::new();
    r.write("a.py", TWO_FNS);
    commits.push(r.commit("c0"));
    r.write("a.py", F_EDITED);
    commits.push(r.commit("c1"));
    r.write("b.py", "def h():\n    return 3\n");
    commits.push(r.commit("c2"));
    r.write("a.py", BOTH_EDITED);
    commits.push(r.commit("c3"));
    r.remove("b.py");
    commits.push(r.commit("c4"));
    r.write("a.py", "def f():\n    return 1\n");
    commits.push(r.commit("c5"));
    let repo = Repo::discover(r.path()).unwrap();
    let ids: Vec<CommitId> = commits.iter().map(|c| repo.resolve(c).unwrap()).collect();
    let tip = ids.last().unwrap().clone();
    let dir = tempfile::tempdir().unwrap();
    let mut halves = open_store(&dir, "halves.db");
    let first = index_history(
        &repo,
        &mut halves,
        grammars(),
        &ids[2..3],
        &Options::default(),
    )
    .unwrap();
    assert_eq!((first.commits, first.processed), (3, 3));
    let second = index_history(
        &repo,
        &mut halves,
        grammars(),
        std::slice::from_ref(&tip),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(
        (second.commits, second.processed, second.already_done),
        (6, 3, 3)
    );
    let mut whole = open_store(&dir, "whole.db");
    let once = index_history(
        &repo,
        &mut whole,
        grammars(),
        std::slice::from_ref(&tip),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(once.events, first.events + second.events);
    // Linear history: the stored order is the same, so compare it unsorted too.
    let unsorted = |store: &SqliteStore| -> BTreeMap<LineageId, Vec<Event>> {
        all_events(&repo, store, &tip)
            .into_keys()
            .map(|l| (l, store.events(l).unwrap()))
            .collect()
    };
    assert_eq!(unsorted(&halves), unsorted(&whole));
    for c in &ids {
        for path in ["a.py", "b.py"] {
            assert_eq!(
                file_lineages(&repo, &halves, c, path).unwrap(),
                file_lineages(&repo, &whole, c, path).unwrap()
            );
        }
    }
}

/// base: a.py (f, g), b.py; main edits f, feat edits g and b.py.
fn edits_on_both_sides(h: &H) -> (String, String, String) {
    h.r.write("a.py", TWO_FNS);
    h.r.write("b.py", "def k():\n    return 4\n");
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", G_EDITED);
    h.r.commit("feat g");
    h.r.write("b.py", "def k():\n    print(4)\n    return 4\n");
    let feat = h.r.commit("feat k");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    let main = h.r.commit("main f");
    (base, feat, main)
}

#[test]
fn a_clean_merge_produces_no_events() {
    let mut h = H::new();
    let (base, feat, main) = edits_on_both_sides(&h);
    let m = h.r.merge("feat", "merge");
    assert_eq!(h.r.git(&["show", &format!("{m}:a.py")]) + "\n", BOTH_EDITED);
    h.index(&[&main, &feat]);
    assert_eq!(h.index(&[&m]), summary(5, 1, 0));
    assert!(h.events_at(&m, &m).is_empty());
    let (f, g, k) = (
        h.lineage(&m, "a.py", "f"),
        h.lineage(&m, "a.py", "g"),
        h.lineage(&m, "b.py", "k"),
    );
    let feat_g = h.r.git(&["rev-parse", "feat~1"]);
    assert_eq!(
        h.kinds(f),
        [(h.oid(&base), Created), (h.oid(&main), BodyChanged)]
    );
    assert_eq!(
        h.kinds(g),
        [(h.oid(&base), Created), (h.oid(&feat_g), BodyChanged)]
    );
    assert_eq!(
        h.kinds(k),
        [(h.oid(&base), Created), (h.oid(&feat), BodyChanged)]
    );
}

const SHOP_ALPHA: &str =
    "    def alpha(self, x):\n        total = x * 2 + 1\n        return total + self.helper(x)\n";
const SHOP_BETA: &str =
    "    def beta(self, y):\n        value = y - 3\n        return value // 2\n";
const SHOP_GAMMA: &str =
    "    def gamma(self, z):\n        items = [z, z + 1]\n        return len(items) * 3\n";
const TAIL: &str = "def tail(z):\n    items = [z, z + 1, z + 2]\n    return len(items)\n";

/// `Shop` with these methods in this order, then `tail`, far enough apart that git
/// merges an edit of one with an edit of the other.
fn shop(methods: &[&str], tail: &str) -> String {
    format!("class Shop:\n{}\n\n\n\n{tail}", methods.join("\n"))
}

/// base: `Shop` (alpha, beta, gamma) and `tail`; feat swaps alpha and beta; main edits
/// `tail`.
fn reordered_on_a_branch(h: &H) -> (String, String, String) {
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("s.py", shop(&[SHOP_BETA, SHOP_ALPHA, SHOP_GAMMA], TAIL));
    let feat = h.r.commit("swap alpha and beta");
    h.r.switch("main");
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited));
    let main = h.r.commit("edit tail");
    (base, feat, main)
}

/// A reorder made on a branch is recorded on the branch, and a merge that only takes
/// it records nothing.
#[test]
fn a_clean_merge_does_not_repeat_a_reorder() {
    let mut h = H::new();
    let (base, feat, main) = reordered_on_a_branch(&h);
    let m = h.r.merge("feat", "merge");
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    assert_eq!(
        h.kinds(shop),
        [(h.oid(&base), Created), (h.oid(&feat), Reordered)]
    );
    assert!(h.events_at(&m, &m).is_empty(), "{:#?}", h.events_at(&m, &m));
    let _ = main;
}

/// The same, merged the other way round: the reorder is the first parent's, so the
/// match against it shows none.
#[test]
fn a_reorder_on_the_first_parent_is_not_repeated_either() {
    let mut h = H::new();
    let (base, feat, _) = reordered_on_a_branch(&h);
    h.r.switch("feat");
    let m = h.r.merge("main", "merge");
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    assert_eq!(
        h.kinds(shop),
        [(h.oid(&base), Created), (h.oid(&feat), Reordered)]
    );
}

/// A merge that puts the members in an order no parent has did reorder them: the
/// event stays.
#[test]
fn a_merge_that_reorders_in_its_own_way_records_it() {
    let mut h = H::new();
    let (base, feat, _) = reordered_on_a_branch(&h);
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write("s.py", shop(&[SHOP_GAMMA, SHOP_BETA, SHOP_ALPHA], &edited));
    });
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    assert_eq!(
        h.kinds(shop),
        [
            (h.oid(&base), Created),
            (h.oid(&feat), Reordered),
            (h.oid(&m), Reordered)
        ]
    );
}

/// The other parent has the merge's order for the members it holds, but lacks one the
/// merge reordered: it does not explain the merge's order, so the event stays.
#[test]
fn a_merge_reorder_is_kept_when_the_other_parent_lacks_a_member() {
    let mut h = H::new();
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("s.py", shop(&[SHOP_BETA, SHOP_ALPHA], TAIL));
    let feat = h.r.commit("swap alpha and beta, delete gamma");
    h.r.switch("main");
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited));
    h.r.commit("edit tail");
    // The merge keeps gamma, and puts it first.
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write("s.py", shop(&[SHOP_GAMMA, SHOP_BETA, SHOP_ALPHA], &edited));
    });
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    let kinds = h.kinds(shop);
    assert_eq!(kinds.first(), Some(&(h.oid(&base), Created)));
    assert!(kinds.contains(&(h.oid(&feat), Reordered)), "{kinds:?}");
    assert!(kinds.contains(&(h.oid(&m), Reordered)), "{kinds:?}");
}

const SHOP_BETA_AGAIN: &str = "    def beta(self, rows):\n        kept = [r for r in rows if r.ok]\n        return sorted(kept)\n";

/// base: `Shop` (alpha, beta, gamma); feat deletes `beta`, then writes another `beta`
/// (a lineage of its own) at `at` among (alpha, gamma); main edits `tail`. The merge
/// takes feat's `beta`, and puts it first.
fn beta_again_on_a_branch(h: &H, at: usize) -> (String, String) {
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_GAMMA], TAIL));
    h.r.commit("delete beta");
    let mut methods = vec![SHOP_ALPHA, SHOP_GAMMA];
    methods.insert(at, SHOP_BETA_AGAIN);
    h.r.write("s.py", shop(&methods, TAIL));
    let feat = h.r.commit("another beta");
    h.r.switch("main");
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited));
    h.r.commit("edit tail");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write(
            "s.py",
            shop(&[SHOP_BETA_AGAIN, SHOP_ALPHA, SHOP_GAMMA], &edited),
        );
    });
    (feat, m)
}

/// The merge puts first a member it takes from the other parent, which has it in the
/// middle: the members the first parent's container keeps (alpha, gamma) are in the
/// other parent's order, but the merge's order is its own, and the event stays.
#[test]
fn a_merge_that_moves_a_member_it_took_from_the_other_parent_records_the_reorder() {
    let mut h = H::new();
    let (feat, m) = beta_again_on_a_branch(&h, 1);
    h.index(&[&m]);
    // The merge's `beta` is feat's, another lineage than main's.
    assert_eq!(
        h.lineage(&m, "s.py", "Shop.beta"),
        h.lineage(&feat, "s.py", "Shop.beta")
    );
    let shop = h.lineage(&m, "s.py", "Shop");
    let kinds = h.kinds(shop);
    assert!(kinds.contains(&(h.oid(&m), Reordered)), "{kinds:?}");
}

/// The same, where the other parent already has it first: the merge's order is that
/// parent's, and the merge records no reorder.
#[test]
fn a_merge_that_keeps_the_other_parents_order_of_a_member_it_took_records_none() {
    let mut h = H::new();
    let (_, m) = beta_again_on_a_branch(&h, 0);
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    let kinds = h.kinds(shop);
    assert!(!kinds.contains(&(h.oid(&m), Reordered)), "{kinds:?}");
}

const SHOP_GAMMA_AGAIN: &str = "    def gamma(self, rows):\n        kept = [r for r in rows if r.ok]\n        return sorted(kept)\n";
const SHOP_DELTA: &str = "    def delta(self, rows):\n        kept = [r for r in rows if r.ok]\n        return sorted(kept)\n";

/// One commit of a history written as data: its parents and `s.py`.
fn snapshot(parents: &[usize], s_py: String) -> Snapshot {
    Snapshot {
        parents: parents.to_vec(),
        files: vec![("s.py".to_string(), s_py)],
    }
}

/// base: `Shop` (alpha, beta, gamma); main edits `tail`; feat2 deletes `gamma`; feat3
/// deletes it and writes another `gamma` (a lineage of its own) last. The same tree,
/// `Shop` (gamma, alpha, beta) with feat3's `gamma` first, is committed as a merge of
/// (main, feat2, feat3) and as a merge of (main, feat3): no strategy of git makes it.
/// Returns (feat3, the octopus, the merge of two).
fn gamma_again_put_first(h: &H) -> (String, String, String) {
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    let merged = shop(&[SHOP_GAMMA_AGAIN, SHOP_ALPHA, SHOP_BETA], &edited);
    let ids = h.r.import(&[
        snapshot(&[], shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA], TAIL)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA], TAIL)),
        snapshot(&[3], shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA_AGAIN], TAIL)),
        snapshot(&[1, 2, 4], merged.clone()),
        snapshot(&[1, 4], merged),
    ]);
    (ids[4].clone(), ids[5].clone(), ids[6].clone())
}

/// A merge of three parents puts first a member it takes from the third, which has it
/// last. The second parent has the members the first parent's container keeps in the
/// merge's order, but it does not hold the one that moved: no parent has the merge's
/// order, and the event stays, as it does at the merge of two with the same tree.
#[test]
fn an_octopus_that_moves_a_member_it_took_from_a_third_parent_records_the_reorder() {
    let mut h = H::new();
    let (feat3, octopus, two) = gamma_again_put_first(&h);
    h.index(&[&octopus, &two]);
    for m in [&two, &octopus] {
        assert_eq!(
            h.lineage(m, "s.py", "Shop.gamma"),
            h.lineage(&feat3, "s.py", "Shop.gamma")
        );
        let shop = h.lineage(m, "s.py", "Shop");
        let kinds = h.kinds(shop);
        assert!(kinds.contains(&(h.oid(m), Reordered)), "{kinds:?}");
    }
}

/// The same three parents, merged into the order the third parent has: that parent
/// alone has every member in the merge's order, and the merge records no reorder.
#[test]
fn an_octopus_that_keeps_one_parents_order_records_no_reorder() {
    let mut h = H::new();
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    let ids = h.r.import(&[
        snapshot(&[], shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA], TAIL)),
        snapshot(&[0], shop(&[SHOP_ALPHA, SHOP_BETA], TAIL)),
        snapshot(&[3], shop(&[SHOP_GAMMA_AGAIN, SHOP_BETA, SHOP_ALPHA], TAIL)),
        snapshot(
            &[1, 2, 4],
            shop(&[SHOP_GAMMA_AGAIN, SHOP_BETA, SHOP_ALPHA], &edited),
        ),
    ]);
    let (feat3, m) = (&ids[4], &ids[5]);
    h.index(&[m]);
    let shop = h.lineage(m, "s.py", "Shop");
    assert_eq!(
        h.kinds(shop).last(),
        Some(&(h.oid(feat3), Reordered)),
        "{:?}",
        h.kinds(shop)
    );
}

/// The other parent adds a member in the middle and the merge puts it first. The first
/// parent has no member there, so the match against it sees one added and none moved;
/// but the parent that has the member has it elsewhere, and no parent has the merge's
/// order: the merge reordered.
#[test]
fn a_merge_that_moves_a_member_the_other_parent_added_records_the_reorder() {
    let mut h = H::new();
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_GAMMA], TAIL));
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_DELTA, SHOP_GAMMA], TAIL));
    let feat = h.r.commit("delta in the middle");
    h.r.switch("main");
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_GAMMA], &edited));
    h.r.commit("edit tail");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write("s.py", shop(&[SHOP_DELTA, SHOP_ALPHA, SHOP_GAMMA], &edited));
    });
    h.index(&[&m]);
    assert_eq!(
        h.lineage(&m, "s.py", "Shop.delta"),
        h.lineage(&feat, "s.py", "Shop.delta")
    );
    let shop = h.lineage(&m, "s.py", "Shop");
    let kinds = h.kinds(shop);
    assert!(kinds.contains(&(h.oid(&m), Reordered)), "{kinds:?}");
}

/// The other parent changes the class's own line; the merge takes that line, so the
/// class is the other parent's, address and content, and it reverses the members. No
/// parent has that order: the merge reordered.
#[test]
fn a_merge_that_takes_the_other_parents_container_and_reorders_it_records_the_reorder() {
    let mut h = H::new();
    let based = |methods: &[&str], tail: &str| {
        shop(methods, tail).replace("class Shop:", "class Shop(Base):")
    };
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("s.py", based(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    let feat = h.r.commit("a base class");
    h.r.switch("main");
    let edited = TAIL.replace("len(items)", "len(items) + 1");
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], &edited));
    h.r.commit("edit tail");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write("s.py", based(&[SHOP_GAMMA, SHOP_BETA, SHOP_ALPHA], &edited));
    });
    h.index(&[&m]);
    let shop = h.lineage(&m, "s.py", "Shop");
    assert_eq!(shop, h.lineage(&feat, "s.py", "Shop"));
    // The change of the class's own line is the other parent's; the order is the merge's.
    assert_eq!(
        h.kinds(shop)[1..],
        [(h.oid(&feat), BodyChanged), (h.oid(&m), Reordered)]
    );
}

/// Each side adds a member, at either end, and git merges them: the merge's order
/// differs from no parent's order of the members they share, so nothing is reordered,
/// though no parent has every member.
#[test]
fn a_clean_merge_of_members_added_on_both_sides_records_no_reorder() {
    let mut h = H::new();
    h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write(
        "s.py",
        shop(&[SHOP_DELTA, SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL),
    );
    h.r.commit("delta first");
    h.r.switch("main");
    let epsilon = SHOP_DELTA.replace("delta", "epsilon");
    h.r.write(
        "s.py",
        shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA, &epsilon], TAIL),
    );
    h.r.commit("epsilon last");
    let m = h.r.merge("feat", "merge");
    assert_eq!(
        h.r.git(&["show", &format!("{m}:s.py")]) + "\n",
        shop(
            &[SHOP_DELTA, SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA, &epsilon],
            TAIL
        )
    );
    h.index(&[&m]);
    // The class has a member more than either parent's: that, and nothing else.
    let at_m: Vec<EventKind> = h.events_at(&m, &m).iter().map(|e| e.kind).collect();
    assert_eq!(at_m, [MembersChanged]);
}

/// One side swaps two members, the other adds one, and git merges them. Whichever side
/// is the first parent, the merge's order differs from one parent's and no parent has
/// every member in it: the merge repeats the `reordered` the branch recorded. A repeat
/// is the price of never dropping the event on the strength of part of an order.
#[test]
fn a_clean_merge_repeats_a_reorder_when_no_parent_has_every_member() {
    for swapped_first in [false, true] {
        let mut h = H::new();
        h.r.write("s.py", shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA], TAIL));
        h.r.commit("base");
        h.r.branch("feat");
        h.r.write("s.py", shop(&[SHOP_BETA, SHOP_ALPHA, SHOP_GAMMA], TAIL));
        let feat = h.r.commit("swap alpha and beta");
        h.r.switch("main");
        h.r.write(
            "s.py",
            shop(&[SHOP_ALPHA, SHOP_BETA, SHOP_GAMMA, SHOP_DELTA], TAIL),
        );
        h.r.commit("delta last");
        let m = if swapped_first {
            h.r.switch("feat");
            h.r.merge("main", "merge")
        } else {
            h.r.merge("feat", "merge")
        };
        assert_eq!(
            h.r.git(&["show", &format!("{m}:s.py")]) + "\n",
            shop(&[SHOP_BETA, SHOP_ALPHA, SHOP_GAMMA, SHOP_DELTA], TAIL)
        );
        h.index(&[&m]);
        let shop = h.lineage(&m, "s.py", "Shop");
        let kinds = h.kinds(shop);
        assert!(kinds.contains(&(h.oid(&feat), Reordered)), "{kinds:?}");
        assert!(
            kinds.contains(&(h.oid(&m), Reordered)),
            "swapped side first: {swapped_first}; {kinds:?}"
        );
    }
}

#[test]
fn a_definition_created_on_a_branch_keeps_its_id_after_the_merge() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("n.py", "def fresh():\n    return 3\n");
    h.r.write("a.py", format!("{TWO_FNS}\n\ndef k():\n    return 4\n"));
    let fc = h.r.commit("feat");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    h.r.commit("main");
    let m = h.r.merge("feat", "merge");
    h.index(&[&m]);
    let at_merge = file_lineages(&h.repo, &h.store, &h.id(&m), "n.py")
        .unwrap()
        .unwrap();
    let at_branch = file_lineages(&h.repo, &h.store, &h.id(&fc), "n.py")
        .unwrap()
        .unwrap();
    assert_eq!(at_merge.lineages, at_branch.lineages);
    assert_eq!(
        h.lineage(&m, "n.py", "fresh"),
        LineageId::derive(&h.oid(&fc), "n.py", "fresh")
    );
    // A definition added on the branch to a file both sides changed.
    let k = h.lineage(&m, "a.py", "k");
    assert_eq!(k, LineageId::derive(&h.oid(&fc), "a.py", "k"));
    assert_eq!(h.kinds(k), [(h.oid(&fc), Created)]);
    let at_m = h.events_at(&m, &m);
    assert!(at_m.is_empty(), "{at_m:#?}");
}

#[test]
fn a_merge_that_writes_new_code_has_events_at_the_merge() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.write("b.py", "def k():\n    return 4\n");
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", G_EDITED);
    let fc = h.r.commit("feat");
    h.r.switch("main");
    h.r.write("b.py", "def k():\n    print(4)\n    return 4\n");
    h.r.commit("main");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write("a.py", BOTH_EDITED);
    });
    h.index(&[&m]);
    let f = h.lineage(&m, "a.py", "f");
    assert_eq!(f, LineageId::derive(&h.oid(&base), "a.py", "f"));
    assert_eq!(
        h.kinds(f),
        [(h.oid(&base), Created), (h.oid(&m), BodyChanged)]
    );
    let g = h.lineage(&m, "a.py", "g");
    assert_eq!(
        h.kinds(g),
        [(h.oid(&base), Created), (h.oid(&fc), BodyChanged)]
    );
    let at_merge: Vec<(LineageId, EventKind)> = h
        .events_at(&m, &m)
        .into_iter()
        .map(|e| (e.lineage, e.kind))
        .collect();
    assert_eq!(at_merge, [(f, BodyChanged)]);
}

#[test]
fn an_octopus_merge_takes_states_from_each_parent() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let base = h.r.commit("base");
    h.r.branch("b1");
    h.r.write("x.py", "def x():\n    return 1\n");
    let c1 = h.r.commit("b1");
    h.r.switch("main");
    h.r.branch("b2");
    h.r.write("y.py", "def y():\n    return 2\n");
    h.r.write("a.py", G_EDITED);
    let c2 = h.r.commit("b2");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    let c0 = h.r.commit("main");
    let m = h.r.merge_resolved(&["b1", "b2"], "octopus", |_| {});
    assert_eq!(h.r.git(&["show", &format!("{m}:a.py")]) + "\n", BOTH_EDITED);
    h.index(&[&m]);
    let state = |c: &str, path: &str| {
        file_lineages(&h.repo, &h.store, &h.id(c), path)
            .unwrap()
            .unwrap()
            .lineages
    };
    assert_eq!(state(&m, "x.py"), state(&c1, "x.py"));
    assert_eq!(state(&m, "y.py"), state(&c2, "y.py"));
    assert_eq!(
        state(&m, "x.py")[1],
        LineageId::derive(&h.oid(&c1), "x.py", "x")
    );
    assert_eq!(
        state(&m, "y.py")[1],
        LineageId::derive(&h.oid(&c2), "y.py", "y")
    );
    let g = h.lineage(&m, "a.py", "g");
    assert_eq!(
        h.kinds(g),
        [(h.oid(&base), Created), (h.oid(&c2), BodyChanged)]
    );
    let f = h.lineage(&m, "a.py", "f");
    assert_eq!(
        h.kinds(f),
        [(h.oid(&base), Created), (h.oid(&c0), BodyChanged)]
    );
    assert!(h.events_at(&m, &m).is_empty());
}

#[test]
fn merging_unrelated_histories_keeps_both_sets_of_lineages() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let ra = h.r.commit("root a");
    h.r.orphan("other");
    h.r.write("b.py", "def k():\n    return 4\n");
    let rb = h.r.commit("root b");
    h.r.switch("main");
    let m = h.r.merge_unrelated("other", "merge");
    let s = h.index(&[&m]);
    assert_eq!((s.commits, s.processed), (3, 3));
    for (root, path, name) in [(&ra, "a.py", "f"), (&ra, "a.py", "g"), (&rb, "b.py", "k")] {
        assert_eq!(
            h.lineage(&m, path, name),
            LineageId::derive(&h.oid(root), path, name)
        );
    }
    assert!(h.events_at(&m, &m).is_empty());
}

#[test]
fn a_deletion_on_a_branch_is_not_repeated_at_the_merge() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", "def f():\n    return 1\n");
    let fc = h.r.commit("feat drops g");
    h.r.switch("main");
    h.r.write(
        "a.py",
        "def f():\n    print(1)\n    return 1\n\n\ndef g():\n    return 2\n",
    );
    h.r.commit("main edits f");
    let m = h.r.merge("feat", "merge");
    assert_eq!(
        h.r.git(&["show", &format!("{m}:a.py")]) + "\n",
        "def f():\n    print(1)\n    return 1\n"
    );
    h.index(&[&m]);
    let g = h.lineage(&base, "a.py", "g");
    assert_eq!(h.kinds(g), [(h.oid(&base), Created), (h.oid(&fc), Deleted)]);
}

#[test]
fn commits_that_touch_nothing_readable_produce_no_events_and_no_parsing() {
    let mut h = H::new();
    let options = Options {
        ignore: IgnoreSet::parse("vendor/\n").unwrap(),
        ..Options::default()
    };
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    let before = history_parses_on_this_thread();
    h.index_with(&[&c1], &options);
    assert!(
        history_parses_on_this_thread() > before,
        "the root is parsed"
    );
    h.r.write("README.txt", "readme\n");
    let readme = h.r.commit("readme");
    h.r.write("vendor/x.py", TWO_FNS);
    let ignored = h.r.commit("ignored");
    h.r.git(&["update-index", "--chmod=+x", "a.py"]);
    let chmod = h.r.commit_index("chmod");
    let empty = h.r.commit("empty");
    let before = history_parses_on_this_thread();
    for c in [&readme, &ignored, &chmod, &empty] {
        assert_eq!(h.index_with(&[c], &options).events, 0);
    }
    assert_eq!(history_parses_on_this_thread(), before);
    assert_eq!(h.index_with(&[&empty], &options), summary(5, 0, 0));
}

#[test]
fn file_lineages_at_an_unchanged_commit_finds_the_earlier_state() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.commit("c1");
    h.r.write("a.py", F_EDITED);
    let c2 = h.r.commit("c2");
    let mut last = c2.clone();
    for n in 3..=9 {
        h.r.write("b.py", format!("def b():\n    return {n}\n"));
        last = h.r.commit(&format!("c{n}"));
    }
    h.index(&[&last]);
    let recorded = h.store.file_state(&h.oid(&c2), "a.py").unwrap();
    assert!(recorded.is_some());
    assert_eq!(h.store.file_state(&h.oid(&last), "a.py").unwrap(), None);
    assert_eq!(
        file_lineages(&h.repo, &h.store, &h.id(&last), "a.py").unwrap(),
        recorded
    );
    assert_eq!(
        file_lineages(&h.repo, &h.store, &h.id(&last), "missing.py").unwrap(),
        None
    );
}

#[test]
fn the_same_content_re_added_later_is_a_different_state() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.write("b.py", "def b():\n    return 1\n");
    let c1 = h.r.commit("c1");
    h.r.write("b.py", "def b():\n    return 2\n");
    h.r.commit("c2");
    h.r.remove("a.py");
    h.r.commit("c3");
    h.r.write("b.py", "def b():\n    return 4\n");
    h.r.commit("c4");
    h.r.write("a.py", TWO_FNS);
    let c5 = h.r.commit("c5");
    h.r.write("b.py", "def b():\n    return 6\n");
    let c6 = h.r.commit("c6");
    h.index(&[&c6]);
    let at = |c: &str| {
        file_lineages(&h.repo, &h.store, &h.id(c), "a.py")
            .unwrap()
            .unwrap()
    };
    let (s1, s5, s6) = (at(&c1), at(&c5), at(&c6));
    assert_eq!(s1.blob, s5.blob);
    assert_ne!(s1.lineages, s5.lineages);
    assert_eq!(s6, s5);
    assert_eq!(h.store.file_state(&h.oid(&c5), "a.py").unwrap(), Some(s5));
}

#[test]
fn lineages_at_before_indexing_is_an_error() {
    let h = H::new();
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    let got = lineages_at(&h.repo, &h.store, &h.id(&c1), &Options::default());
    assert!(
        matches!(got, Err(Error::HistoryNotIndexed(_))),
        "{:?}",
        got.err()
    );
    let got = file_lineages(&h.repo, &h.store, &h.id(&c1), "a.py");
    assert!(matches!(got, Err(Error::HistoryNotIndexed(_))), "{got:?}");
}

#[test]
fn an_ignored_path_has_no_lineages_and_changing_the_ignore_set_recomputes() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.write("gen/x.py", "def x():\n    return 1\n");
    h.r.commit("c1");
    h.r.write("gen/x.py", "def x():\n    return 2\n");
    let c2 = h.r.commit("c2");
    let ignoring = Options {
        ignore: IgnoreSet::parse("gen/\n").unwrap(),
        ..Options::default()
    };
    assert_eq!(h.index_with(&[&c2], &ignoring), summary(2, 2, 3));
    let paths = |h: &H, options: &Options| -> Vec<String> {
        lineages_at(&h.repo, &h.store, &h.id(&c2), options)
            .unwrap()
            .into_iter()
            .map(|t| t.def.path)
            .collect()
    };
    assert_eq!(paths(&h, &ignoring), ["a.py", "a.py", "a.py"]);
    assert_eq!(
        file_lineages(&h.repo, &h.store, &h.id(&c2), "gen/x.py").unwrap(),
        None
    );
    // Without the ignore set every commit is processed again.
    let all = Options::default();
    let s = h.index_with(&[&c2], &all);
    assert_eq!((s.processed, s.already_done), (2, 0));
    assert_eq!(
        paths(&h, &all),
        ["a.py", "a.py", "a.py", "gen/x.py", "gen/x.py"]
    );
    assert!(
        file_lineages(&h.repo, &h.store, &h.id(&c2), "gen/x.py")
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_shallow_history_sets_shallow() {
    let r = TestRepo::new();
    for n in 0..4 {
        r.write("a.py", format!("def f():\n    return {n}\n"));
        r.commit(&format!("c{n}"));
    }
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", r.path().display()),
        clone.to_str().unwrap(),
    ]);
    let repo = Repo::discover(&clone).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir, "store.db");
    let s = index_history(
        &repo,
        &mut store,
        grammars(),
        std::slice::from_ref(&head),
        &Options::default(),
    )
    .unwrap();
    assert!(s.shallow);
    assert_eq!((s.commits, s.processed), (2, 2));
    let boundary = repo.walk(std::slice::from_ref(&head)).unwrap()[0]
        .id
        .clone();
    assert_eq!(
        lineage_in(&repo, &store, &head, "a.py", "f"),
        LineageId::derive(&boundary.0, "a.py", "f")
    );
}

/// A shallow clone of a four-commit history whose second commit edits `compute`,
/// indexed while shallow, then deepened: the store held `compute` as created at the old
/// boundary. The next index run clears it and computes it again, and the store answers
/// as one that never saw the shallow clone.
#[test]
fn a_deepened_shallow_clone_is_rebuilt() {
    let r = four_commits_the_second_editing_compute();
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    clone_two_deep(&r, &clone);
    let in_clone = |args: &[&str]| {
        let mut all = vec!["-C", clone.to_str().unwrap()];
        all.extend_from_slice(args);
        r.git(&all)
    };
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir, "store.db");
    let (repo, head, s) = index_the_clone(&clone, &mut store);
    assert!(s.shallow && !s.rebuilt);
    assert_eq!((s.commits, s.processed), (2, 2));
    let boundary = repo.walk(std::slice::from_ref(&head)).unwrap()[0]
        .id
        .clone();
    assert_eq!(
        lineage_in(&repo, &store, &head, "a.py", "compute"),
        LineageId::derive(&boundary.0, "a.py", "compute")
    );
    // Still shallow: nothing is stale, nothing is redone.
    let (_, _, s) = index_the_clone(&clone, &mut store);
    assert!(s.shallow && !s.rebuilt);
    assert_eq!((s.processed, s.already_done), (0, 2));

    // One commit deeper: the old boundary now has its parent, a new boundary.
    in_clone(&["fetch", "--quiet", "--deepen", "1"]);
    let (repo, head, s) = index_the_clone(&clone, &mut store);
    assert!(s.shallow && s.rebuilt);
    assert_eq!((s.commits, s.processed, s.already_done), (3, 3, 0));
    let boundary = repo.walk(std::slice::from_ref(&head)).unwrap()[0]
        .id
        .clone();
    assert_eq!(
        lineage_in(&repo, &store, &head, "a.py", "compute"),
        LineageId::derive(&boundary.0, "a.py", "compute")
    );

    // The whole history: the same answers as a store that never saw the shallow clone.
    in_clone(&["fetch", "--quiet", "--unshallow"]);
    let (repo, head, s) = index_the_clone(&clone, &mut store);
    assert!(!s.shallow && s.rebuilt);
    assert_eq!((s.commits, s.processed, s.already_done), (4, 4, 0));
    answers_as_a_store_that_never_saw_the_shallow_clone(&repo, &store, &head, &dir);
    // And once more: nothing is stale now.
    let (_, _, s) = index_the_clone(&clone, &mut store);
    assert!(!s.rebuilt);
    assert_eq!((s.processed, s.already_done), (0, 4));
}

/// Four commits: `compute` made at the first and edited at the second, then two on
/// another file.
fn four_commits_the_second_editing_compute() -> TestRepo {
    let r = TestRepo::new();
    r.write("a.py", big("compute"));
    r.commit("c0");
    r.write("a.py", big("compute").replace("y * 2", "y * 3"));
    r.commit("c1 edits compute");
    r.write("b.py", other("spare"));
    r.commit("c2");
    r.write("b.py", other("spare").replace("a * 3", "a * 5"));
    r.commit("c3");
    r
}

/// A clone of `r` at `clone`, two commits deep.
fn clone_two_deep(r: &TestRepo, clone: &std::path::Path) {
    let url = format!("file://{}", r.path().display());
    r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &url,
        clone.to_str().unwrap(),
    ]);
}

/// Indexes the history of the clone's HEAD into `store`; the repository, HEAD and the
/// summary.
fn index_the_clone(
    clone: &std::path::Path,
    store: &mut SqliteStore,
) -> (Repo, CommitId, HistorySummary) {
    let repo = Repo::discover(clone).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let s = index_history(
        &repo,
        store,
        grammars(),
        std::slice::from_ref(&head),
        &Options::default(),
    )
    .unwrap();
    (repo, head, s)
}

/// The whole history indexed into a fresh store answers as `store` does: for `compute`,
/// for every event, and for the lineages held at every commit.
fn answers_as_a_store_that_never_saw_the_shallow_clone(
    repo: &Repo,
    store: &SqliteStore,
    head: &CommitId,
    dir: &tempfile::TempDir,
) {
    let mut fresh = open_store(dir, "fresh.db");
    index_history(
        repo,
        &mut fresh,
        grammars(),
        std::slice::from_ref(head),
        &Options::default(),
    )
    .unwrap();
    let root = repo.walk(std::slice::from_ref(head)).unwrap()[0].id.clone();
    let compute = lineage_in(repo, store, head, "a.py", "compute");
    assert_eq!(compute, LineageId::derive(&root.0, "a.py", "compute"));
    assert_eq!(
        store
            .events(compute)
            .unwrap()
            .iter()
            .map(|e| e.kind)
            .collect::<Vec<_>>(),
        [Created, BodyChanged]
    );
    assert_eq!(
        all_events(repo, store, head),
        all_events(repo, &fresh, head)
    );
    for c in repo.walk(std::slice::from_ref(head)).unwrap() {
        let held = |s: &SqliteStore| -> Vec<(String, String, LineageId)> {
            lineages_at(repo, s, &c.id, &Options::default())
                .unwrap()
                .into_iter()
                .map(|t| (t.def.path, t.def.def.name, t.lineage))
                .collect()
        };
        assert_eq!(held(store), held(&fresh));
    }
}

#[test]
fn a_file_over_budget_fails_naming_it_and_writes_nothing() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let c1 = h.r.commit("c1");
    let options = Options {
        file_budget_seconds: 0.0,
        ..Options::default()
    };
    let tip = h.id(&c1);
    let got = index_history(&h.repo, &mut h.store, grammars(), &[tip], &options);
    assert!(
        matches!(&got, Err(Error::OverBudget { path, .. }) if path == "a.py"),
        "{got:?}"
    );
    assert!(!h.store.has_commit(&h.oid(&c1)).unwrap());
    let _ = &h.dir;
}

#[test]
fn a_merged_module_whose_shell_equals_a_branch_has_no_event() {
    let mut h = H::new();
    h.r.write("a.py", "def f():\n    return 1\n");
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", TWO_FNS);
    let fc = h.r.commit("feat adds g");
    h.r.switch("main");
    h.r.write("a.py", "def f():\n    print(1)\n    return 1\n");
    let mc = h.r.commit("main edits f");
    let m = h.r.merge("feat", "merge");
    assert_eq!(h.r.git(&["show", &format!("{m}:a.py")]) + "\n", F_EDITED);
    h.index(&[&m]);
    let at_m = h.events_at(&m, &m);
    assert!(at_m.is_empty(), "{at_m:#?}");
    let module = h.lineage(&m, "a.py", "");
    assert_eq!(module, h.lineage(&mc, "a.py", ""));
    assert_eq!(h.lineage(&m, "a.py", "g"), h.lineage(&fc, "a.py", "g"));
}

#[test]
fn file_lineages_follows_first_parents_whatever_the_indexing_order() {
    let r = TestRepo::new();
    let same = "def x():\n    return 1\n";
    r.write("base.py", "def b():\n    return 0\n");
    r.commit("base");
    r.branch("A");
    r.write("x.py", same);
    let a = r.commit("A adds x");
    r.switch("main");
    r.branch("B");
    r.write("x.py", same);
    let b = r.commit("B adds x");
    r.switch("A");
    let m = r.merge("B", "merge");
    r.write("base.py", "def b():\n    return 9\n");
    let later = r.commit("later");
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for store in three_orders(&repo, &dir, &id(&a), &id(&b), &[id(&later)]) {
        let at = |c: &str| {
            file_lineages(&repo, &store, &id(c), "x.py")
                .unwrap()
                .unwrap()
                .lineages
        };
        assert_ne!(at(&a), at(&b));
        assert_eq!(at(&m), at(&a));
        assert_eq!(at(&later), at(&a));
    }
}

#[test]
fn events_at_leaves_out_unmerged_branches() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", F_EDITED);
    let fc = h.r.commit("feat edits f");
    h.r.switch("main");
    h.r.write("b.py", "def k():\n    return 4\n");
    let main = h.r.commit("main");
    h.index(&[&main, &fc]);
    let f = h.lineage(&base, "a.py", "f");
    let kinds = |at: &str| -> Vec<(Oid, EventKind)> {
        events_at(&h.repo, &h.store, f, &h.id(at))
            .unwrap()
            .into_iter()
            .map(|e| (e.commit, e.kind))
            .collect()
    };
    assert_eq!(kinds(&main), [(h.oid(&base), Created)]);
    assert_eq!(
        kinds(&fc),
        [(h.oid(&base), Created), (h.oid(&fc), BodyChanged)]
    );
}

#[test]
fn events_at_a_merge_do_not_depend_on_indexing_order() {
    let r = TestRepo::new();
    let body = |a: &str, d: &str| {
        format!("def f(items):\n    a = 1\n{a}    b = 2\n    c = 3\n    d = 4\n{d}    return a\n")
    };
    r.write("a.py", body("", ""));
    r.commit("base");
    r.branch("A");
    r.write("a.py", body("    print(a)\n", ""));
    let a = r.commit("A edits f");
    r.switch("main");
    r.branch("B");
    r.write("a.py", body("", "    print(d)\n"));
    let b = r.commit("B edits f");
    r.switch("A");
    let m = r.merge("B", "merge");
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let results: Vec<Vec<Event>> = three_orders(&repo, &dir, &id(&a), &id(&b), &[id(&m)])
        .iter()
        .map(|store| {
            let f = lineage_in(&repo, store, &id(&m), "a.py", "f");
            events_at(&repo, store, f, &id(&m)).unwrap()
        })
        .collect();
    // Created, an edit on each branch, and the merge's own.
    assert_eq!(results[0].len(), 4, "{:#?}", results[0]);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

#[test]
fn a_deletion_on_an_unmerged_branch_does_not_hide_one_at_a_merge() {
    let r = TestRepo::new();
    r.write("a.py", TWO_FNS);
    r.write("b.py", "def k():\n    return 4\n");
    r.commit("base");
    r.branch("X");
    r.write("a.py", "def f():\n    return 1\n");
    let x = r.commit("X drops g");
    r.switch("main");
    r.branch("Y");
    r.write("b.py", "def k():\n    print(4)\n    return 4\n");
    r.commit("Y edits k");
    r.switch("main");
    r.write("a.py", F_EDITED);
    let main = r.commit("main edits f");
    // The resolution drops g, which neither parent dropped.
    let m = r.merge_resolved(&["Y"], "merge", |r| {
        r.write("a.py", "def f():\n    print(1)\n    return 1\n");
    });
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for store in three_orders(&repo, &dir, &id(&x), &id(&main), &[id(&m)]) {
        let g = lineage_in(&repo, &store, &id(&main), "a.py", "g");
        let kinds: Vec<(Oid, EventKind)> = events_at(&repo, &store, g, &id(&m))
            .unwrap()
            .into_iter()
            .map(|e| (e.commit, e.kind))
            .collect();
        assert_eq!(kinds.last(), Some(&(id(&m).0, Deleted)), "{kinds:?}");
    }
}

/// (commit, kind) of a lineage's events as seen from `at`.
fn kinds_at(h: &H, lineage: LineageId, at: &str) -> Vec<(Oid, EventKind)> {
    events_at(&h.repo, &h.store, lineage, &h.id(at))
        .unwrap()
        .into_iter()
        .map(|e| (e.commit, e.kind))
        .collect()
}

#[test]
fn a_merge_that_drops_a_file_the_other_parent_never_had_deletes_its_definitions() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", G_EDITED);
    h.r.commit("feat edits g");
    h.r.switch("main");
    h.r.write("n.py", "def h():\n    return 3\n");
    let main = h.r.commit("main adds n.py");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.remove("n.py");
    });
    h.index(&[&m]);
    for name in ["", "h"] {
        let l = h.lineage(&main, "n.py", name);
        assert_eq!(
            kinds_at(&h, l, &m),
            [(h.oid(&main), Created), (h.oid(&m), Deleted)],
            "n.py:{name}"
        );
    }
}

#[test]
fn a_file_deleted_on_a_branch_is_not_deleted_again_at_the_merge() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.write("x.py", "def x():\n    return 1\n");
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.remove("x.py");
    let fc = h.r.commit("feat deletes x.py");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    h.r.commit("main edits a.py");
    let m = h.r.merge("feat", "merge");
    h.index(&[&m]);
    for name in ["", "x"] {
        let l = h.lineage(&base, "x.py", name);
        assert_eq!(
            kinds_at(&h, l, &m),
            [(h.oid(&base), Created), (h.oid(&fc), Deleted)],
            "x.py:{name}"
        );
    }
}

/// base: a.py (f, g); feat moves a.py to b.py; main edits f.
/// Returns (base, feat).
fn moved_on_a_branch_edited_on_main(h: &H) -> (String, String) {
    h.r.write("a.py", TWO_FNS);
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.mv("a.py", "b.py");
    let fc = h.r.commit("feat moves a.py");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    h.r.commit("main edits f");
    (base, fc)
}

#[test]
fn a_merge_repeats_no_move_a_parent_already_recorded() {
    let mut h = H::new();
    let (_, fc) = moved_on_a_branch_edited_on_main(&h);
    let m = h.r.merge("feat", "merge");
    assert_eq!(h.r.git(&["show", &format!("{m}:b.py")]) + "\n", F_EDITED);
    h.index(&[&m]);
    let at_m = h.events_at(&m, &m);
    assert!(at_m.is_empty(), "{at_m:#?}");
    let f = h.lineage(&m, "b.py", "f");
    let moves: Vec<Oid> = events_at(&h.repo, &h.store, f, &h.id(&m))
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == MovedWithParent)
        .map(|e| e.commit)
        .collect();
    assert_eq!(moves, [h.oid(&fc)]);
}

#[test]
fn a_merge_that_rewrites_a_moved_definition_records_only_the_new_content() {
    let mut h = H::new();
    // `f` is tiny: moved and changed at once, the match alone would create it anew.
    let (base, _) = moved_on_a_branch_edited_on_main(&h);
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write(
            "b.py",
            "def f():\n    print(1)\n    print(1)\n    return 1\n\n\ndef g():\n    return 2\n",
        );
    });
    h.index(&[&m]);
    let f = h.lineage(&m, "b.py", "f");
    assert_eq!(f, LineageId::derive(&h.oid(&base), "a.py", "f"));
    let at_m: Vec<(LineageId, EventKind)> = h
        .events_at(&m, &m)
        .into_iter()
        .map(|e| (e.lineage, e.kind))
        .collect();
    assert_eq!(at_m, [(f, BodyChanged)]);
}

/// base: a.py (f, g); feat adds h; main edits f; the resolution rewrites h.
fn branch_definition_rewritten_at_merge(r: &TestRepo) -> (String, String, String) {
    r.write("a.py", TWO_FNS);
    r.commit("base");
    r.branch("feat");
    r.write("a.py", format!("{TWO_FNS}\n\ndef h():\n    return 3\n"));
    let fc = r.commit("feat adds h");
    r.switch("main");
    r.write("a.py", F_EDITED);
    let main = r.commit("main edits f");
    let m = r.merge_resolved(&["feat"], "merge", |r| {
        r.write(
            "a.py",
            format!(
                "{F_EDITED}\n\ndef h():\n    xs = [1, 2]\n    for x in xs:\n        print(x)\n"
            ),
        );
    });
    (fc, main, m)
}

#[test]
fn a_definition_from_a_branch_rewritten_by_the_merge_keeps_its_lineage() {
    let mut h = H::new();
    let (fc, _, m) = branch_definition_rewritten_at_merge(&h.r);
    h.index(&[&m]);
    let l = h.lineage(&m, "a.py", "h");
    assert_eq!(l, LineageId::derive(&h.oid(&fc), "a.py", "h"));
    let at_m: Vec<(LineageId, EventKind)> = h
        .events_at(&m, &m)
        .into_iter()
        .map(|e| (e.lineage, e.kind))
        .collect();
    assert_eq!(at_m, [(l, BodyChanged)]);
    let created = h
        .events(l)
        .into_iter()
        .filter(|e| e.kind == Created)
        .count();
    assert_eq!(created, 1);
}

#[test]
fn a_rewritten_branch_definition_does_not_depend_on_indexing_order() {
    let r = TestRepo::new();
    let (fc, main, m) = branch_definition_rewritten_at_merge(&r);
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let results: Vec<Vec<Event>> = three_orders(&repo, &dir, &id(&fc), &id(&main), &[id(&m)])
        .iter()
        .map(|store| {
            let l = lineage_in(&repo, store, &id(&m), "a.py", "h");
            events_at(&repo, store, l, &id(&m)).unwrap()
        })
        .collect();
    assert_eq!(results[0].len(), 2, "{:#?}", results[0]);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
}

/// The reviewer's script: main moves g to b.py; feat edits f; the resolution adds a
/// different g back to a.py and keeps main's b.py.
fn g_moved_on_main_and_re_added_by_the_merge(r: &TestRepo) -> (String, String, String, String) {
    r.write("a.py", TWO_FNS);
    let base = r.commit("base");
    r.branch("feat");
    r.write("a.py", F_EDITED);
    let fc = r.commit("feat edits f");
    r.switch("main");
    r.write("a.py", "def f():\n    return 1\n");
    r.write("b.py", "def g():\n    return 2\n");
    let main = r.commit("main moves g");
    let m = r.merge_resolved(&["feat"], "merge", |r| {
        r.write(
            "a.py",
            "def f():\n    print(1)\n    return 1\n\n\ndef g():\n    return 22\n",
        );
        r.write("b.py", "def g():\n    return 2\n");
    });
    (base, fc, main, m)
}

#[test]
fn a_lineage_held_elsewhere_in_the_merge_is_not_taken_by_address() {
    let mut h = H::new();
    let (base, _, _, m) = g_moved_on_main_and_re_added_by_the_merge(&h.r);
    h.index(&[&m]);
    let g = LineageId::derive(&h.oid(&base), "a.py", "g");
    assert_eq!(h.lineage(&m, "b.py", "g"), g);
    let again = h.lineage(&m, "a.py", "g");
    assert_eq!(again, LineageId::derive(&h.oid(&m), "a.py", "g"));
    let events = h.events(again);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].kind, events[0].copied_from), (Created, None));
}

/// feat moves g to b.py; main edits g in a.py; the resolution keeps both files as their
/// branches left them.
fn g_moved_on_feat_and_edited_on_main(r: &TestRepo) -> (String, String, String, String) {
    r.write("a.py", TWO_FNS);
    let base = r.commit("base");
    r.branch("feat");
    r.write("a.py", "def f():\n    return 1\n");
    r.write("b.py", "def g():\n    return 2\n");
    let fc = r.commit("feat moves g");
    r.switch("main");
    r.write("a.py", G_EDITED);
    let main = r.commit("main edits g");
    let m = r.merge_resolved(&["feat"], "merge", |r| {
        r.write("a.py", G_EDITED);
        r.write("b.py", "def g():\n    return 2\n");
    });
    (base, fc, main, m)
}

#[test]
fn a_file_taken_from_another_parent_does_not_duplicate_a_lineage() {
    let mut h = H::new();
    let (base, fc, _, m) = g_moved_on_feat_and_edited_on_main(&h.r);
    h.index(&[&m]);
    let g = LineageId::derive(&h.oid(&base), "a.py", "g");
    assert_eq!(h.lineage(&m, "a.py", "g"), g);
    let copy = h.lineage(&m, "b.py", "g");
    assert_eq!(copy, LineageId::derive(&h.oid(&m), "b.py", "g"));
    let events = h.events(copy);
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].kind, events[0].copied_from), (Created, None));
    // b.py's module is the branch's, held nowhere else, so it keeps its lineage.
    assert_eq!(h.lineage(&m, "b.py", ""), h.lineage(&fc, "b.py", ""));
}

#[test]
fn the_one_address_rule_does_not_depend_on_indexing_order() {
    type Script = fn(&TestRepo) -> (String, String, String, String);
    let scripts: [Script; 2] = [
        g_moved_on_main_and_re_added_by_the_merge,
        g_moved_on_feat_and_edited_on_main,
    ];
    for script in scripts {
        let r = TestRepo::new();
        let (_, fc, main, m) = script(&r);
        let repo = Repo::discover(r.path()).unwrap();
        let id = |hex: &str| repo.resolve(hex).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let results: Vec<Vec<(String, LineageId, Vec<Event>)>> =
            three_orders(&repo, &dir, &id(&fc), &id(&main), &[id(&m)])
                .iter()
                .map(|store| {
                    lineages_at(&repo, store, &id(&m), &Options::default())
                        .unwrap()
                        .into_iter()
                        .map(|t| {
                            let events = events_at(&repo, store, t.lineage, &id(&m)).unwrap();
                            (
                                format!("{}:{}", t.def.path, t.def.def.name),
                                t.lineage,
                                events,
                            )
                        })
                        .collect()
                })
                .collect();
        assert_eq!(results[0], results[1]);
        assert_eq!(results[0], results[2]);
    }
}

#[test]
fn a_criss_cross_merge_keeps_one_address_per_lineage() {
    let mut h = H::new();
    h.r.write("a.py", TWO_FNS);
    h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", G_EDITED);
    h.r.commit("feat edits g");
    h.r.switch("main");
    h.r.write("a.py", F_EDITED);
    h.r.commit("main edits f");
    h.r.branch("m1");
    let m1 = h.r.merge("feat", "m1");
    h.r.switch("feat");
    let m2 = h.r.merge("main", "m2");
    h.r.switch("m1");
    let m3 = h.r.merge("feat", "criss-cross");
    // The helper inside `index` checks every commit.
    h.index(&[&m3]);
    for c in [&m1, &m2, &m3] {
        assert!(h.events_at(c, c).is_empty(), "events at {c}");
    }
}

#[test]
fn a_lineage_the_first_parent_deleted_lives_on_where_the_merge_kept_it() {
    let mut h = H::new();
    let three = format!("{TWO_FNS}\n\ndef h():\n    return 3\n");
    h.r.write("a.py", &three);
    let base = h.r.commit("base");
    h.r.branch("feat");
    h.r.write("a.py", three.replace("return 1", "print(1)\n    return 1"));
    h.r.commit("feat edits f");
    h.r.switch("main");
    h.r.write("a.py", TWO_FNS);
    let main = h.r.commit("main deletes h");
    let m = h.r.merge_resolved(&["feat"], "merge", |r| {
        r.write(
            "a.py",
            format!("{F_EDITED}\n\ndef h():\n    print(3)\n    return 3\n"),
        );
    });
    h.r.write("a.py", F_EDITED);
    let later = h.r.commit("main deletes h again");
    h.index(&[&later]);
    let l = LineageId::derive(&h.oid(&base), "a.py", "h");
    assert_eq!(
        kinds_at(&h, l, &later),
        [
            (h.oid(&base), Created),
            (h.oid(&main), Deleted),
            (h.oid(&m), BodyChanged),
            (h.oid(&later), Deleted)
        ]
    );
}

/// The reviewer's script: feat moves g to b.py and adds a new g to a.py; main edits g;
/// the merge takes feat's new g in a.py and feat's b.py whole.
fn new_g_on_feat_old_g_moved(r: &TestRepo) -> (String, String, String, String) {
    r.write("a.py", "def g():\n    return 2\n");
    let base = r.commit("base");
    r.branch("feat");
    r.write("a.py", "def k0():\n    return 0\n");
    r.write("b.py", "def g():\n    return 2\n");
    r.commit("feat moves g");
    let new_g = "def g():\n    x = 9\n    y = x * 7\n    return y\n";
    r.write("a.py", format!("def k0():\n    return 0\n\n\n{new_g}"));
    let fc = r.commit("feat adds a new g");
    r.switch("main");
    r.write(
        "a.py",
        "def g():\n    print(2)\n    return 2\n\n\ndef k():\n    return 5\n",
    );
    let main = r.commit("main edits g");
    let m = r.merge_resolved(&["feat"], "merge", |r| {
        r.write("a.py", format!("{new_g}\n\ndef k():\n    return 5\n"));
        r.write("b.py", "def g():\n    return 2\n");
    });
    (base, fc, main, m)
}

#[test]
fn a_continued_definition_that_takes_another_lineage_releases_its_own() {
    let r = TestRepo::new();
    let (base, fc, main, m) = new_g_on_feat_old_g_moved(&r);
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let lg = LineageId::derive(&id(&base).0, "a.py", "g");
    let l2 = LineageId::derive(&id(&fc).0, "a.py", "g");
    for store in three_orders(&repo, &dir, &id(&fc), &id(&main), &[id(&m)]) {
        assert_eq!(lineage_in(&repo, &store, &id(&m), "a.py", "g"), l2);
        assert_eq!(lineage_in(&repo, &store, &id(&m), "b.py", "g"), lg);
        let created: Vec<String> = lineages_at(&repo, &store, &id(&m), &Options::default())
            .unwrap()
            .into_iter()
            .flat_map(|t| events_at(&repo, &store, t.lineage, &id(&m)).unwrap())
            .filter(|e| e.commit == id(&m).0 && e.kind == Created)
            .map(|e| format!("{}:{}", e.path, e.name))
            .collect();
        assert!(created.is_empty(), "{created:?}");
    }
}

#[test]
fn the_lineage_that_loses_an_address_is_deleted_at_the_merge() {
    let mut h = H::new();
    let with_h = format!("{TWO_FNS}\n\ndef h():\n    return 3\n");
    h.r.write("a.py", TWO_FNS);
    h.r.commit("base");
    h.r.branch("A");
    h.r.write("a.py", &with_h);
    h.r.write("c.py", "def c():\n    return 1\n");
    let a = h.r.commit("A adds h");
    h.r.switch("main");
    h.r.branch("B");
    h.r.write("a.py", &with_h);
    h.r.write("d.py", "def d():\n    return 1\n");
    let b = h.r.commit("B adds the same h");
    h.r.switch("A");
    let m = h.r.merge("B", "merge");
    h.index(&[&m]);
    let (ha, hb) = (
        LineageId::derive(&h.oid(&a), "a.py", "h"),
        LineageId::derive(&h.oid(&b), "a.py", "h"),
    );
    assert_eq!(h.lineage(&m, "a.py", "h"), ha);
    assert_eq!(
        kinds_at(&h, hb, &m),
        [(h.oid(&b), Created), (h.oid(&m), Deleted)]
    );
}

/// The reviewer's octopus script: b1 adds d.py; b2 and main each move f out of a.py (to
/// b.py and to c.py); the resolution puts f back in a.py, drops c.py and keeps b2's b.py.
fn f_moved_on_two_branches_and_put_back(r: &TestRepo) -> (String, String, String, String, String) {
    let f = "def f():\n    x = 9\n    y = x * 7\n    return y\n";
    let k = "def k():\n    return 5\n";
    r.write("a.py", format!("{f}\n\n{k}"));
    let base = r.commit("base");
    r.branch("b1");
    r.write("d.py", "def d():\n    return 1\n");
    let b1 = r.commit("b1 adds d.py");
    r.switch("main");
    r.branch("b2");
    r.write("a.py", k);
    r.write("b.py", f);
    let b2 = r.commit("b2 moves f to b.py");
    r.switch("main");
    r.write("a.py", k);
    r.write("c.py", f);
    let main = r.commit("main moves f to c.py");
    let m = r.merge_resolved(&["b1", "b2"], "octopus", |r| {
        r.write("a.py", format!("{f}\n\n{k}\n\ndef z():\n    return 9\n"));
        r.remove("c.py");
    });
    (base, b1, b2, main, m)
}

#[test]
fn a_definition_that_takes_back_its_own_lineage_keeps_it() {
    let r = TestRepo::new();
    let (base, b1, b2, main, m) = f_moved_on_two_branches_and_put_back(&r);
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let lf = LineageId::derive(&id(&base).0, "a.py", "f");
    for store in three_orders(&repo, &dir, &id(&b2), &id(&main), &[id(&b1), id(&m)]) {
        // main's f (moved to c.py) is the one the merge puts back: it keeps the lineage.
        assert_eq!(lineage_in(&repo, &store, &id(&m), "a.py", "f"), lf);
        let copy = lineage_in(&repo, &store, &id(&m), "b.py", "f");
        assert_eq!(copy, LineageId::derive(&id(&m).0, "b.py", "f"));
        let events = events_at(&repo, &store, copy, &id(&m)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].kind, events[0].copied_from), (Created, Some(lf)));
    }
}

/// Found by the generated histories: b1 deletes m beside f; b2 moves f to b.py; the
/// octopus takes c.py whole from b1 and b.py whole from b2, so f, which the first
/// parent holds in c.py, would be in both.
fn two_files_taken_whole_that_both_hold_f(r: &TestRepo) -> (String, String, String, String) {
    let f = "def f():\n    x = 9\n    y = x * 7\n    return y\n";
    let m = "def m():\n    return 1\n";
    r.write("c.py", format!("{f}\n\n{m}"));
    let base = r.commit("base");
    r.branch("b1");
    r.write("c.py", f);
    let b1 = r.commit("b1 deletes m");
    r.switch("main");
    r.branch("b2");
    r.write("c.py", m);
    r.write("b.py", f);
    let b2 = r.commit("b2 moves f to b.py");
    r.switch("main");
    r.write("d.py", "def d():\n    return 1\n");
    r.commit("main adds d.py");
    let merge = r.merge_resolved(&["b1", "b2"], "octopus", |r| {
        r.write("c.py", f);
        r.write("b.py", f);
    });
    (base, b1, b2, merge)
}

#[test]
fn a_file_taken_whole_keeps_what_the_first_parent_holds_there() {
    let r = TestRepo::new();
    let (base, b1, b2, m) = two_files_taken_whole_that_both_hold_f(&r);
    let repo = Repo::discover(r.path()).unwrap();
    let id = |hex: &str| repo.resolve(hex).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let lf = LineageId::derive(&id(&base).0, "c.py", "f");
    for store in three_orders(&repo, &dir, &id(&b1), &id(&b2), &[id(&m)]) {
        assert_eq!(lineage_in(&repo, &store, &id(&m), "c.py", "f"), lf);
        let copy = lineage_in(&repo, &store, &id(&m), "b.py", "f");
        assert_eq!(copy, LineageId::derive(&id(&m).0, "b.py", "f"));
        let events = events_at(&repo, &store, copy, &id(&m)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].kind, events[0].copied_from), (Created, Some(lf)));
    }
}

// A copy's source among the files the commit does not touch.

/// A function big enough not to be tiny, under any name.
fn big(name: &str) -> String {
    format!(
        "def {name}(x):\n    y = x + 1\n    for i in range(y):\n        y += i\n    return y * 2\n"
    )
}

/// Another big function, whose code differs from [`big`]'s.
fn other(name: &str) -> String {
    format!("def {name}(a, b):\n    while a < b:\n        a = a * 3 + b\n    return [a, b]\n")
}

impl H {
    /// `path:name` at `commit`, which created it: the `copied_from` of its `created`.
    fn copied_from(&self, commit: &str, path: &str, name: &str) -> Option<LineageId> {
        let lineage = self.lineage(commit, path, name);
        assert_eq!(lineage, LineageId::derive(&self.oid(commit), path, name));
        let events = self.events(lineage);
        assert_eq!(events[0].kind, Created, "{events:#?}");
        events[0].copied_from
    }
}

#[test]
fn a_copy_into_a_new_file_names_its_untouched_source() {
    let mut h = H::new();
    h.r.write("a.py", big("f"));
    let c1 = h.r.commit("c1");
    h.r.write("b.py", big("f"));
    let c2 = h.r.commit("copy f to b.py");
    h.index(&[&c2]);
    let f = h.lineage(&c1, "a.py", "f");
    assert_eq!(h.copied_from(&c2, "b.py", "f"), Some(f));
    // The original has no event.
    assert_eq!(h.kinds(f), [(h.oid(&c1), Created)]);
}

/// `cp a.py b.py`: the new file is a copy of the old one, and so is each definition
/// in it, whether or not the commit touches the source.
#[test]
fn a_copied_file_names_its_source() {
    let mut h = H::new();
    let text = format!("{}\n\n{}", big("f"), other("g"));
    h.r.write("a.py", &text);
    h.r.write("z.py", "LIMIT = 3\n");
    let c1 = h.r.commit("c1");
    h.r.write("b.py", &text);
    let c2 = h.r.commit("cp a.py b.py");
    // The same copy in a commit that also edits the source, where the matcher sees
    // both files.
    h.r.write("c.py", &text);
    h.r.write("a.py", format!("{text}\n\n{}", other("extra")));
    let c3 = h.r.commit("cp a.py c.py, and add a function to a.py");
    // A file that holds the same function and other code is not a copy of it.
    let mine = "def mine(rows):\n    return [r.strip() for r in rows if r]\n";
    h.r.write("d.py", format!("{}\n\n{mine}", big("f")));
    let c4 = h.r.commit("another file with f");
    h.index(&[&c4]);
    let module = h.lineage(&c1, "a.py", "");
    for (commit, path) in [(&c2, "b.py"), (&c3, "c.py")] {
        assert_eq!(h.copied_from(commit, path, ""), Some(module), "{path}");
        assert_eq!(
            h.copied_from(commit, path, "f"),
            Some(h.lineage(&c1, "a.py", "f")),
            "{path}"
        );
    }
    assert_eq!(h.copied_from(&c4, "d.py", ""), None);
    assert!(h.copied_from(&c4, "d.py", "f").is_some());
}

/// A file too small to tell apart from any other (an empty one, or one constant) is
/// not a copy of another file: for a module the tiny rule asks for the same name, and
/// a module's name is its path.
#[test]
fn a_tiny_file_is_not_a_copy_of_another() {
    let mut h = H::new();
    h.r.write("a.py", "");
    h.r.write("x.py", "X = 0\n");
    h.r.commit("c1");
    h.r.write("b.py", "");
    h.r.write("y.py", "X = 0\n");
    let c2 = h.r.commit("an empty file and a one-line file again");
    h.index(&[&c2]);
    assert_eq!(h.copied_from(&c2, "b.py", ""), None);
    assert_eq!(h.copied_from(&c2, "y.py", ""), None);
    // The constant itself has the same name: it is a copy.
    assert!(h.copied_from(&c2, "y.py", "X").is_some());
}

#[test]
fn a_copied_class_needs_the_same_members_to_be_a_copy() {
    let mut h = H::new();
    let class = |n_body: &str| {
        format!(
            "class C:\n    def m(self, x):\n        y = x + 1\n        for i in range(y):\n            y += i\n        return y\n\n    def n(self):\n        {n_body}\n"
        )
    };
    h.r.write("a.py", class("return 1"));
    let c1 = h.r.commit("c1");
    h.r.write("b.py", class("return 2"));
    let c2 = h.r.commit("a class with one member changed");
    h.r.write("c.py", class("return 1"));
    let c3 = h.r.commit("the class copied whole");
    h.index(&[&c3]);
    let at = |name: &str| h.lineage(&c1, "a.py", name);
    assert_eq!(h.copied_from(&c2, "b.py", "C"), None);
    // Each member is judged on its own: `m` is the same code.
    assert_eq!(h.copied_from(&c2, "b.py", "C.m"), Some(at("C.m")));
    assert_eq!(h.copied_from(&c2, "b.py", "C.n"), None);
    assert_eq!(h.copied_from(&c3, "c.py", "C"), Some(at("C")));
    assert_eq!(h.copied_from(&c3, "c.py", "C.m"), Some(at("C.m")));
    assert_eq!(h.copied_from(&c3, "c.py", "C.n"), Some(at("C.n")));
}

/// The tiny rule measures a definition with everything inside it. A class whose own
/// text is a few items (`class C:` and its members' places) but that is large in
/// whole, copied under another name with the same members, is a copy.
#[test]
fn a_class_large_in_whole_is_a_copy_under_another_name() {
    let mut h = H::new();
    let class = |name: &str| {
        format!(
            "class {name}:\n    def m(self, x):\n        y = x + 1\n        for i in range(y):\n            y += i\n        return y\n\n    def n(self):\n        return 1\n"
        )
    };
    h.r.write("a.py", class("C"));
    let c1 = h.r.commit("c1");
    h.r.write("b.py", format!("{}\n\nSPARE = 1\n", class("D")));
    let c2 = h.r.commit("the class again, as D");
    h.index(&[&c2]);
    // The class alone is under the size at which a definition is tiny.
    let tracked = lineages_at(&h.repo, &h.store, &h.id(&c1), &Options::default()).unwrap();
    let own = tracked.iter().find(|t| t.def.def.name == "C").unwrap();
    assert!(own.def.def.size < sorcerer_leyline_history::params::MIN_SIZE);
    assert_eq!(
        h.copied_from(&c2, "b.py", "D"),
        Some(h.lineage(&c1, "a.py", "C"))
    );
    // Its tiny method, `n`, has the same full name only under the same class name: as
    // `D.n` it is no copy of `C.n`.
    assert_eq!(h.copied_from(&c2, "b.py", "D.n"), None);
    assert_eq!(
        h.copied_from(&c2, "b.py", "D.m"),
        Some(h.lineage(&c1, "a.py", "C.m"))
    );
}

#[test]
fn a_tiny_copy_needs_the_same_name() {
    let mut h = H::new();
    h.r.write("a.py", "X = 0\n");
    let c1 = h.r.commit("c1");
    h.r.write("b.py", "Y = 0\n");
    let c2 = h.r.commit("another name");
    h.r.write("c.py", "X = 0\n");
    let c3 = h.r.commit("the same name");
    h.index(&[&c3]);
    assert_eq!(h.copied_from(&c2, "b.py", "Y"), None);
    assert_eq!(
        h.copied_from(&c3, "c.py", "X"),
        Some(h.lineage(&c1, "a.py", "X"))
    );
}

#[test]
fn a_source_in_an_ignored_file_is_not_a_source() {
    let mut h = H::new();
    h.r.write("gen/a.py", big("f"));
    let c1 = h.r.commit("c1");
    h.r.write("b.py", big("f"));
    let c2 = h.r.commit("copy f to b.py");
    // Indexed first without the ignore set: the store holds gen/a.py's definitions.
    h.index(&[&c2]);
    let f = h.lineage(&c1, "gen/a.py", "f");
    assert_eq!(h.copied_from(&c2, "b.py", "f"), Some(f));
    let ignoring = Options {
        ignore: IgnoreSet::parse("gen/\n").unwrap(),
        ..Options::default()
    };
    h.index_with(&[&c2], &ignoring);
    let copy = lineages_at(&h.repo, &h.store, &h.id(&c2), &ignoring)
        .unwrap()
        .into_iter()
        .find(|t| t.def.path == "b.py" && t.def.def.name == "f")
        .unwrap()
        .lineage;
    let events = h.events(copy);
    assert_eq!(
        (events.len(), events[0].kind, events[0].copied_from),
        (1, Created, None)
    );
}

#[test]
fn among_several_sources_the_same_name_then_the_nearest_path_wins() {
    let mut h = H::new();
    h.r.write("p/q/a.py", format!("{}\n\n{}", big("g"), big("h")));
    h.r.write("p/q/c.py", big("f"));
    h.r.write("p/r/a.py", big("f"));
    h.r.write("z.py", big("f"));
    let c1 = h.r.commit("c1");
    h.r.write("p/q/b.py", big("f"));
    let near = h.r.commit("a copy beside p/q");
    h.r.write("w/b.py", big("f"));
    let far = h.r.commit("a copy near none");
    h.r.write("p/q/d.py", big("k"));
    let renamed = h.r.commit("a copy under another name");
    h.index(&[&renamed]);
    let at = |path: &str, name: &str| Some(h.lineage(&c1, path, name));
    // The same name beats the nearer `g`; of the `f`s, p/q/c.py shares the most.
    assert_eq!(h.copied_from(&near, "p/q/b.py", "f"), at("p/q/c.py", "f"));
    // No path is nearer than another: the smallest path wins, here the earlier copy.
    assert_eq!(
        h.copied_from(&far, "w/b.py", "f"),
        Some(h.lineage(&near, "p/q/b.py", "f"))
    );
    // No name is the same: the nearest paths (p/q/a.py, p/q/b.py, p/q/c.py), then the
    // smallest, then the first in the file (g before h).
    assert_eq!(
        h.copied_from(&renamed, "p/q/d.py", "k"),
        at("p/q/a.py", "g")
    );
}

#[test]
fn a_source_on_an_unmerged_branch_is_not_a_source() {
    let r = TestRepo::new();
    r.write("a.py", TWO_FNS);
    r.commit("c0");
    r.branch("B");
    r.write("s.py", big("total"));
    let b = r.commit("b adds total");
    r.switch("main");
    r.write("m.py", big("total"));
    let m1 = r.commit("main adds total");
    r.write("t.py", big("total"));
    let m2 = r.commit("main copies its own total");
    let repo = Repo::discover(r.path()).unwrap();
    let (tb, tm) = (repo.resolve(&b).unwrap(), repo.resolve(&m2).unwrap());
    let dir = tempfile::tempdir().unwrap();
    for store in three_orders(&repo, &dir, &tb, &tm, &[]) {
        let created = |commit: &str, path: &str| {
            let commit = repo.resolve(commit).unwrap();
            let l = lineage_in(&repo, &store, &commit, path, "total");
            assert_eq!(l, LineageId::derive(&commit.0, path, "total"));
            let events = store.events(l).unwrap();
            assert_eq!(events[0].kind, Created);
            events[0].copied_from
        };
        assert_eq!(created(&b, "s.py"), None);
        assert_eq!(created(&m1, "m.py"), None);
        let source = lineage_in(&repo, &store, &repo.resolve(&m1).unwrap(), "m.py", "total");
        assert_eq!(created(&m2, "t.py"), Some(source));
    }
}

#[test]
fn a_copy_made_at_a_merge_names_a_source_in_the_first_parents_tree() {
    let r = TestRepo::new();
    r.write("a.py", big("f"));
    r.write("k.py", TWO_FNS);
    let base = r.commit("base");
    r.branch("feat");
    r.write("x.py", other("g"));
    let feat = r.commit("feat adds g");
    r.switch("main");
    r.write("k.py", F_EDITED);
    let main = r.commit("main edits k.py");
    // The resolution copies f (in a file the merge leaves as main had it) and g (in a
    // file only feat had, so not in the first parent's tree).
    let m = r.merge_resolved(&["feat"], "merge", |r| {
        r.write("b.py", big("f"));
        r.write("y.py", other("g"));
    });
    let repo = Repo::discover(r.path()).unwrap();
    let (tf, tm) = (repo.resolve(&feat).unwrap(), repo.resolve(&main).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let tmerge = repo.resolve(&m).unwrap();
    for store in three_orders(&repo, &dir, &tf, &tm, std::slice::from_ref(&tmerge)) {
        let copy = |path: &str, name: &str| {
            let l = lineage_in(&repo, &store, &tmerge, path, name);
            assert_eq!(l, LineageId::derive(&tmerge.0, path, name));
            let events = store.events(l).unwrap();
            assert_eq!(events.len(), 1);
            events[0].copied_from
        };
        let f = lineage_in(&repo, &store, &repo.resolve(&base).unwrap(), "a.py", "f");
        assert_eq!(copy("b.py", "f"), Some(f));
        assert_eq!(copy("y.py", "g"), None);
    }
}

#[test]
fn a_moved_function_is_not_a_copy() {
    let mut h = H::new();
    h.r.write("a.py", format!("{}\n\n{}", big("f"), big("h")));
    h.r.write("c.py", other("g"));
    let c1 = h.r.commit("c1");
    h.r.write("a.py", big("h"));
    h.r.write("b.py", big("f"));
    h.r.write("d.py", other("g"));
    let c2 = h.r.commit("move f to b.py, copy g to d.py");
    h.index(&[&c2]);
    let f = h.lineage(&c1, "a.py", "f");
    assert_eq!(h.lineage(&c2, "b.py", "f"), f);
    assert_eq!(h.kinds(f), [(h.oid(&c1), Created), (h.oid(&c2), Moved)]);
    assert_eq!(
        h.copied_from(&c2, "d.py", "g"),
        Some(h.lineage(&c1, "c.py", "g"))
    );
}

#[test]
fn a_commit_with_nothing_created_reads_no_tree() {
    let mut h = H::new();
    h.r.write("a.py", format!("{TWO_FNS}\n\n{}", big("k")));
    let c1 = h.r.commit("c1");
    h.index(&[&c1]);
    let listings = tree_listings_on_this_thread();
    h.r.write("a.py", format!("{F_EDITED}\n\n{}", big("k")));
    let edit = h.r.commit("an edit");
    h.index(&[&edit]);
    h.r.write("b.py", other("unique"));
    let fresh = h.r.commit("a new function held nowhere else");
    h.index(&[&fresh]);
    assert_eq!(tree_listings_on_this_thread(), listings);
    h.r.write("c.py", big("k"));
    let copy = h.r.commit("a copy of k");
    h.index(&[&copy]);
    assert_eq!(tree_listings_on_this_thread(), listings + 1);
    assert_eq!(
        h.copied_from(&copy, "c.py", "k"),
        Some(h.lineage(&c1, "a.py", "k"))
    );
}

/// The work the copy lookup does for a commit that adds `b.py` with `n` definitions
/// while an untouched `a.py` holds `2 * n` with the same code: `tiny` ones (`a = 1`,
/// named `a`, `a#2`, ...) or functions under `2 * n` names.
fn copy_lookup_work(n: usize, tiny: bool) -> u64 {
    let text = |count: usize, prefix: &str| -> String {
        if tiny {
            "a = 1\n".repeat(count)
        } else {
            (0..count)
                .map(|i| format!("{}\n", big(&format!("{prefix}_{i}"))))
                .collect()
        }
    };
    let h = H::new();
    h.r.write("a.py", text(2 * n, "held"));
    let c1 = h.r.commit("c1");
    h.r.write("b.py", text(n, "copy"));
    let c2 = h.r.commit("add b.py");
    let H {
        repo,
        mut store,
        dir,
        ..
    } = h;
    let tip = |rev: &str| vec![repo.resolve(rev).unwrap()];
    index_history(
        &repo,
        &mut store,
        grammars(),
        &tip(&c1),
        &Options::default(),
    )
    .unwrap();
    let before = copy_work_on_this_thread();
    index_history(
        &repo,
        &mut store,
        grammars(),
        &tip(&c2),
        &Options::default(),
    )
    .unwrap();
    let work = copy_work_on_this_thread() - before;
    // Every definition of b.py found its source in a.py: the first in candidate order.
    let c2 = repo.resolve(&c2).unwrap();
    let c1 = repo.resolve(&c1).unwrap();
    let held = lineages_at(&repo, &store, &c1, &Options::default()).unwrap();
    let source = |name: &str| {
        held.iter()
            .find(|t| t.def.path == "a.py" && t.def.def.name == name)
            .unwrap()
            .lineage
    };
    let created = lineages_at(&repo, &store, &c2, &Options::default()).unwrap();
    let mut copies = 0;
    for t in created
        .iter()
        .filter(|t| t.def.path == "b.py" && t.def.index > 0)
    {
        let events = store.events(t.lineage).unwrap();
        let expected = if tiny {
            source(&t.def.def.name)
        } else {
            source("held_0")
        };
        assert_eq!(events[0].copied_from, Some(expected), "{}", t.def.def.name);
        copies += 1;
    }
    assert_eq!(copies, n);
    drop(dir);
    work
}

#[test]
fn a_copy_lookup_among_thousands_of_holders_does_a_little_work_for_each() {
    for (tiny, n) in [(true, 400), (false, 200)] {
        let (a, b) = (copy_lookup_work(n, tiny), copy_lookup_work(2 * n, tiny));
        eprintln!("copy lookup, tiny {tiny}: {a} at {n}, {b} at {}", 2 * n);
        assert!(a <= 40 * n as u64, "tiny {tiny}: {a} at {n}");
        assert!(
            b * 10 <= a * 22,
            "tiny {tiny}: {a} at {n}, {b} at {}",
            2 * n
        );
    }
}

// A store whose rows do not fit each other.

/// A store that answers as `inner` does, except that the state recorded at one commit
/// for one path comes back without its last lineage: a row that holds too few.
struct Short {
    inner: SqliteStore,
    at: Option<(Oid, String)>,
}

impl Store for Short {
    fn blob_defs(&self, blob: &[u8], language: &str) -> Result<Option<FileDefs>, StoreError> {
        self.inner.blob_defs(blob, language)
    }
    fn put_blob_defs(&mut self, entries: &[(Vec<u8>, FileDefs)]) -> Result<(), StoreError> {
        self.inner.put_blob_defs(entries)
    }
    fn defs_like(
        &self,
        tree: &Hash,
        kind: &str,
        module: bool,
        name: Option<&str>,
    ) -> Result<Vec<Holder>, StoreError> {
        self.inner.defs_like(tree, kind, module, name)
    }
}

impl LineageStore for Short {
    fn begin_lineages(&mut self, params: &[u8; 32]) -> Result<(), StoreError> {
        self.inner.begin_lineages(params)
    }
    fn has_commit(&self, commit: &Oid) -> Result<bool, StoreError> {
        self.inner.has_commit(commit)
    }
    fn put_commit(&mut self, record: &CommitRecord) -> Result<(), StoreError> {
        self.inner.put_commit(record)
    }
    fn commit_parents(&self, commit: &Oid) -> Result<Option<(Vec<Oid>, i64)>, StoreError> {
        self.inner.commit_parents(commit)
    }
    fn commit_ord(&self, commit: &Oid) -> Result<Option<u64>, StoreError> {
        self.inner.commit_ord(commit)
    }
    fn file_state(&self, commit: &Oid, path: &str) -> Result<Option<FileState>, StoreError> {
        let mut state = self.inner.file_state(commit, path)?;
        if let (Some(s), Some((c, p))) = (&mut state, &self.at)
            && c == commit
            && p == path
        {
            s.lineages.pop();
        }
        Ok(state)
    }
    fn states_of(&self, path: &str, blob: &Oid) -> Result<Vec<Oid>, StoreError> {
        self.inner.states_of(path, blob)
    }
    fn events(&self, lineage: LineageId) -> Result<Vec<Event>, StoreError> {
        self.inner.events(lineage)
    }
    fn commits_missing_parents(&self) -> Result<Vec<Oid>, StoreError> {
        self.inner.commits_missing_parents()
    }
    fn clear_lineages(&mut self) -> Result<(), StoreError> {
        self.inner.clear_lineages()
    }
}

/// A merge reads the other parent's states. One that holds too few lineages for its
/// file's definitions is reported as a corrupt store, whether the merge mixes the file
/// with the first parent's or takes it whole; it never panics.
#[test]
fn a_state_with_too_few_lineages_is_a_corrupt_store_at_a_merge() {
    for whole in [false, true] {
        let h = H::new();
        let (_, feat, main) = edits_on_both_sides(&h);
        let m = if whole {
            // `a.py` as the other parent has it.
            h.r.merge_resolved(&["feat"], "merge", |r| {
                r.write("a.py", G_EDITED);
            })
        } else {
            h.r.merge("feat", "merge")
        };
        let H {
            repo, store, dir, ..
        } = h;
        let mut store = Short {
            inner: store,
            at: None,
        };
        let tips = |revs: &[&str]| -> Vec<CommitId> {
            revs.iter().map(|r| repo.resolve(r).unwrap()).collect()
        };
        index_history(
            &repo,
            &mut store,
            grammars(),
            &tips(&[&main, &feat]),
            &Options::default(),
        )
        .unwrap();
        // The state `feat~1` recorded for a.py, where it edited `g`.
        let edited = repo.resolve(&format!("{feat}~1")).unwrap();
        store.at = Some((edited.0, "a.py".to_string()));
        let result = index_history(
            &repo,
            &mut store,
            grammars(),
            &tips(&[&m]),
            &Options::default(),
        );
        assert!(
            matches!(result, Err(Error::Store(StoreError::Corrupt(_)))),
            "whole {whole}: {:?}",
            result.map(|s| s.processed)
        );
        drop(dir);
    }
}
