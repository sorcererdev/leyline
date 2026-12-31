//! The history of a real repository handed in as changes, one commit after another: what
//! goes on from what is as the history crate says it of the same commits. Ignored: it needs
//! the clone made by `scripts/fetch-corpora.sh sorcerer-ide`. The times are a report only.
//!
//! Run: `cargo test --release -p sorcerer-leyline-record --test replay -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{VIEW, held, new_id, open, person};
use sorcerer_leyline_history::{CommitInfo, Options, Repo, index_history};
use sorcerer_leyline_lang::Grammars;
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_record::{
    Cause, Certainty, Change, FileHeads, HandedIn, Link, LocalRecord, Record, SqliteRecord, StepId,
    Stored,
};
use sorcerer_leyline_store::{LineageId, LineageStore, SqliteStore};

/// A definition by its path and name.
type Address = (String, String);

/// What a definition goes on from, and whether that is a guess.
type From = Option<(Address, bool)>;

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn the_corpus_replayed_commit_by_commit() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let corpus = target.join("corpora/sorcerer-ide");
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let dir = tempfile::tempdir_in(&target).unwrap();
    let mut history = History::read(&repo, dir.path());
    let mut replay = Replay::new(dir.path());
    let mut told = Told::default();
    for commit in repo.walk(&[head]).unwrap() {
        assert!(commit.parents.len() < 2, "the corpus has no merge");
        let change = change(&repo, &commit);
        let by_history = history.goes_on_from(&commit, &change);
        let by_record = replay.goes_on_from(&change);
        told.compare(&by_history, &by_record);
    }
    told.print(&mut replay);
    assert_eq!(told.differ, Vec::<String>::new());
}

/// Every file of the commit that differs from its parent's.
fn change(repo: &Repo, commit: &CommitInfo) -> Change {
    let read = |blob| repo.read_blob(&blob).unwrap();
    let changed = repo.changed_paths(commit.parents.first(), &commit.id);
    let files = changed.unwrap().into_iter().map(|file| HandedIn {
        path: file.path,
        before: held(file.old.map(read)),
        after: file.new.map(read),
    });
    Change {
        id: new_id(),
        files: files.collect(),
        author: person("Ann"),
        at_unix_ms: commit.author_time * 1_000,
        cause: Cause::InACommit(commit.id.0.clone()),
    }
}

/// What the lineages of the history crate say.
struct History {
    store: SqliteStore,
    at: BTreeMap<LineageId, Address>,
    files: BTreeMap<String, Vec<LineageId>>,
}

impl History {
    fn read(repo: &Repo, dir: &Path) -> History {
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let mut store = SqliteStore::open(&dir.join("store.db"), &languages).unwrap();
        let head = repo.resolve("HEAD").unwrap();
        index_history(
            repo,
            &mut store,
            testing::grammars(),
            &[head],
            &Options::default(),
        )
        .unwrap();
        History {
            store,
            at: BTreeMap::new(),
            files: BTreeMap::new(),
        }
    }

    fn goes_on_from(&mut self, commit: &CommitInfo, change: &Change) -> BTreeMap<Address, From> {
        let mut from = BTreeMap::new();
        let before = self.at.clone();
        for file in &change.files {
            for lineage in self.files.remove(&file.path).unwrap_or_default() {
                self.at.remove(&lineage);
            }
        }
        for HandedIn { path, after, .. } in &change.files {
            let state = self.store.file_state(&commit.id.0, path).unwrap();
            let (Some(state), Some(after)) = (state, after) else {
                continue;
            };
            let language = sorcerer_leyline_lang::for_path(path).unwrap();
            let defs =
                sorcerer_leyline_lang::analyze(testing::grammars().ready(language).unwrap(), after)
                    .defs;
            for (lineage, def) in state.lineages.iter().zip(defs) {
                let address = (path.clone(), def.name);
                let was = before.get(lineage).cloned();
                let guess = was.is_some() && self.is_a_guess(*lineage, commit);
                self.at.insert(*lineage, address.clone());
                from.insert(address, was.map(|was| (was, guess)));
            }
            self.files.insert(path.clone(), state.lineages);
        }
        from
    }

    fn is_a_guess(&self, lineage: LineageId, commit: &CommitInfo) -> bool {
        let events = self.store.events(lineage).unwrap();
        let mut here = events.iter().filter(|event| event.commit == commit.id.0);
        here.any(|event| event.guess.is_some())
    }
}

/// What the record says when the same commits are handed in.
struct Replay {
    record: LocalRecord,
    look: SqliteRecord,
    files: BTreeMap<String, FileHeads>,
    times: Vec<Duration>,
    /// The paths that had a text which did not parse: their definitions were left where
    /// they were, and the history crate's went on.
    kept_whole: BTreeSet<String>,
    kept_whole_now: usize,
}

impl Replay {
    fn new(dir: &Path) -> Replay {
        Replay {
            record: LocalRecord::open(&dir.join("record.db"), VIEW).unwrap(),
            look: open(dir),
            files: BTreeMap::new(),
            times: Vec::new(),
            kept_whole: BTreeSet::new(),
            kept_whole_now: 0,
        }
    }

    fn goes_on_from(&mut self, change: &Change) -> BTreeMap<Address, From> {
        let started = Instant::now();
        let made = self
            .record
            .record_change(testing::grammars(), change)
            .unwrap();
        self.times.push(started.elapsed());
        assert_eq!(made.nobodys, [], "the parent's files are what was there");
        assert_eq!(
            self.record
                .record_change(testing::grammars(), &again(change))
                .unwrap(),
            Default::default()
        );

        let before = self.living();
        let mut from = BTreeMap::new();
        for HandedIn { path, after, .. } in &change.files {
            let heads = self.look.heads(&VIEW, path).unwrap();
            self.files.remove(path);
            let Some(heads) = heads.filter(|_| after.is_some()) else {
                continue;
            };
            let file = self.record.definition_at(path, "").unwrap().unwrap();
            let text = self.record.text(&file.step.text.unwrap()).unwrap();
            assert_eq!(Some(text), after.clone().map(Stored::Bytes));
            if !heads.parsed {
                self.kept_whole.insert(path.clone());
                self.kept_whole_now += 1;
            } else if sorcerer_leyline_lang::for_path(path).is_some()
                && !self.kept_whole.contains(path)
            {
                for step in &heads.steps {
                    let (address, was) = self.from(step, &before);
                    from.insert(address, was);
                }
            }
            self.files.insert(path.clone(), heads);
        }
        from
    }

    /// Each step that a file is at, and where.
    fn living(&self) -> BTreeMap<StepId, Address> {
        let mut living = BTreeMap::new();
        for heads in self.files.values() {
            for said in self.look.said(&heads.steps).unwrap() {
                living.insert(said.step, (said.place.path, said.place.name));
            }
        }
        living
    }

    fn from(&self, step: &StepId, before: &BTreeMap<StepId, Address>) -> (Address, From) {
        let kept = self.look.step(step).unwrap().unwrap();
        let address = (kept.step.place.path, kept.step.place.name);
        if let Some(was) = before.get(step) {
            return (address, Some((was.clone(), false)));
        }
        let parents = kept.step.parents.as_slice();
        let went = parents.iter().find(|parent| parent.link == Link::Went);
        // From a step that says it was gone it comes back; for the lineages it is new.
        let from = went.and_then(|went| {
            let was = before.get(&went.step)?;
            Some((was.clone(), went.certainty == Certainty::Guessed))
        });
        (address, from)
    }
}

/// The change handed in once more, by who has its texts already.
fn again(change: &Change) -> Change {
    let mut change = change.clone();
    change.id = new_id();
    for file in &mut change.files {
        file.before = held(file.after.clone());
    }
    change
}

#[derive(Default)]
struct Told {
    same: usize,
    guesses: usize,
    new: usize,
    left_out: usize,
    differ: Vec<String>,
}

impl Told {
    fn compare(&mut self, history: &BTreeMap<Address, From>, record: &BTreeMap<Address, From>) {
        for (address, expected) in history {
            let Some(got) = record.get(address) else {
                self.left_out += 1;
                continue;
            };
            // A link without an event has none to say that it was a guess.
            let place = |from: &From| from.as_ref().map(|(was, _)| was.clone());
            match place(got) == place(expected) {
                true => self.same += 1,
                false => self
                    .differ
                    .push(format!("{address:?}: {got:?}, not {expected:?}")),
            }
            self.guesses += usize::from(got.as_ref().is_some_and(|(_, guess)| *guess));
            self.new += usize::from(got.is_none());
        }
    }

    fn print(&self, replay: &mut Replay) {
        let times = &mut replay.times;
        times.sort();
        println!(
            "{} texts did not parse; {} definitions of changed files go on as in the history: {} new, {} by a guess; {} \
             of files that did not parse at some time left out",
            replay.kept_whole_now, self.same, self.new, self.guesses, self.left_out
        );
        println!(
            "{} changes: half under {:?}, the longest {:?}",
            times.len(),
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
