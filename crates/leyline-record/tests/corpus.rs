//! The full history of a real repository in the record: every version of every file is
//! read back equal. Ignored: it needs the clone made by
//! `scripts/fetch-corpora.sh sorcerer-ide`. Sizes and times are a report only.
//!
//! Run: `cargo test --release -p sorcerer-leyline-record --test corpus -- --ignored --nocapture`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use common::{note, person, place};
use sorcerer_leyline_history::{BlobId, Repo};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{FileParts, Grammars, TextId, analyze, for_path, one_part, parts};
use sorcerer_leyline_record::{
    Cut, HeldText, Note, NotedStep, Parents, Record, SqliteRecord, Step, StepId, Stored, export,
    import,
};

/// One commit's new version of a file, its parts with their names and kinds.
struct Version {
    path: String,
    blob: BlobId,
    parts: FileParts,
    names: Vec<(String, String)>,
    commit: usize,
}

#[test]
#[ignore = "needs target/corpora; run with --ignored --nocapture"]
fn the_corpus_fits() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let corpus = target.join("corpora/sorcerer-ide");
    assert!(
        corpus.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        corpus.display()
    );
    let repo = Repo::discover(&corpus).unwrap();
    let versions = versions(&repo);
    let dir = tempfile::tempdir_in(&target).unwrap();
    let file = dir.path().join("record.db");

    let mut record = SqliteRecord::open(&file).unwrap();
    put_texts(&mut record, &versions);
    drop(record);
    println!("the texts: a file of {} bytes", size(&file));

    let mut record = SqliteRecord::open(&file).unwrap();
    every_version_is_read_back(&repo, &record, &versions);
    put_steps(&mut record, &versions);
    drop(record);
    println!("with the steps: a file of {} bytes", size(&file));

    let record = SqliteRecord::open(&file).unwrap();
    every_version_is_read_back(&repo, &record, &versions);
    it_is_written_out_and_read_in(&record, &dir.path().join("read-in.db"));
}

fn size(file: &Path) -> u64 {
    std::fs::metadata(file).unwrap().len()
}

/// Every file version of the history, in the order of its commits: of any language or none.
fn versions(repo: &Repo) -> Vec<Version> {
    let head = repo.resolve("HEAD").unwrap();
    let mut seen = BTreeSet::new();
    let mut versions = Vec::new();
    for (commit, info) in repo.walk(&[head]).unwrap().iter().enumerate() {
        for change in repo.changed_paths(info.parents.first(), &info.id).unwrap() {
            let Some(blob) = change.new else { continue };
            if !seen.insert((change.path.clone(), blob.clone())) {
                continue;
            }
            let bytes = repo.read_blob(&blob).unwrap();
            let (parts, names) = cut(&change.path, &bytes);
            versions.push(Version {
                path: change.path,
                blob,
                parts,
                names,
                commit,
            });
        }
    }
    versions
}

fn cut(path: &str, bytes: &[u8]) -> (FileParts, Vec<(String, String)>) {
    let Some(lang) = for_path(path) else {
        return (one_part(bytes), vec![(String::new(), String::new())]);
    };
    let defs = analyze(testing::grammars().ready(lang).unwrap(), bytes);
    let cut = parts(&defs, bytes).unwrap();
    let names = defs.defs.into_iter().map(|d| (d.name, d.kind)).collect();
    (cut, names)
}

fn put_texts(record: &mut SqliteRecord, versions: &[Version]) {
    let started = Instant::now();
    let mut distinct = BTreeMap::new();
    for version in versions {
        let held = HeldText::of_file(&version.parts);
        record.put_texts(&held).unwrap();
        for part in &version.parts.parts {
            let own = part.pieces.iter().map(Vec::len).sum::<usize>();
            distinct.entry(part.text).or_insert(own);
        }
    }
    let each = started.elapsed() / versions.len() as u32;
    println!(
        "{} file versions put in {:?}, {each:?} each: {} distinct texts, {} bytes of their own",
        versions.len(),
        started.elapsed(),
        distinct.len(),
        distinct.values().sum::<usize>()
    );
}

fn every_version_is_read_back(repo: &Repo, record: &SqliteRecord, versions: &[Version]) {
    let started = Instant::now();
    let mut bytes = 0;
    for version in versions {
        let expected = repo.read_blob(&version.blob).unwrap();
        let read = record.text(&TextId::of(&expected)).unwrap();
        assert!(read == Stored::Bytes(expected), "{}", version.path);
        bytes += size_of(&read);
    }
    let took = started.elapsed();
    println!(
        "{} files, {bytes} bytes, read back equal in {took:?}",
        versions.len()
    );
}

fn size_of(read: &Stored) -> usize {
    match read {
        Stored::Bytes(bytes) => bytes.len(),
        _ => 0,
    }
}

/// A step for each part whose text is new at its place, going on from the last one there:
/// not the matching to come, but as many steps of the same size.
fn put_steps(record: &mut SqliteRecord, versions: &[Version]) {
    record.put_authors(&[person("Ann")]).unwrap();
    let mut heads: BTreeMap<(&str, &str), (StepId, TextId)> = BTreeMap::new();
    let mut count = 0;
    let started = Instant::now();
    for version in versions {
        let mut steps = Vec::new();
        for (part, (name, kind)) in version.parts.parts.iter().zip(&version.names) {
            let head = heads.get(&(version.path.as_str(), name.as_str()));
            if head.is_some_and(|(_, text)| *text == part.text) {
                continue;
            }
            let step = Step {
                text: Some(part.text),
                parents: head.map_or(Parents::none(), |(step, _)| Parents::after(*step)),
                place: place(&version.path, name),
            };
            let note = Note {
                cut: Cut {
                    language: "a language".to_string(),
                    kind: kind.clone(),
                    rules: [7; 32],
                },
                ..note(version.commit as i64)
            };
            heads.insert((&version.path, name), (step.id(), part.text));
            steps.push(NotedStep { step, note });
        }
        count += steps.len();
        record.put_steps(&steps).unwrap();
    }
    let each = started.elapsed() / versions.len() as u32;
    println!(
        "{count} steps put in {:?}, {each:?} a file version",
        started.elapsed()
    );
}

fn it_is_written_out_and_read_in(record: &SqliteRecord, file: &Path) {
    let started = Instant::now();
    let mut written = Vec::new();
    assert!(export(record, &mut written).unwrap().is_whole());
    let wrote = started.elapsed();
    let started = Instant::now();
    let mut read = SqliteRecord::open(file).unwrap();
    import(&mut read, &written[..]).unwrap();
    let took = started.elapsed();
    let mut again = Vec::new();
    assert!(export(&read, &mut again).unwrap().is_whole());
    assert!(again == written);
    println!(
        "{} bytes written out in {wrote:?}, read in in {took:?}",
        written.len()
    );
}
