//! One record written by two processes at once, and one whose writer is killed.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use common::{VIEW, held, new_id, open, person};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_record::{
    Cause, Change, HandedIn, Listing, LocalRecord, Record, StepId, Stored, export,
};

/// What tells this test program that it is the other process: the record's directory, the
/// writer's name and how many changes it makes.
const OTHER: &str = "LEYLINE_TEST_OTHER_PROCESS";

fn text(writer: &str, n: usize) -> String {
    format!("def of_{writer}(): return {n}\n\n\ndef shared(): return '{writer} {n}'\n")
}

/// Changes one file `count` times, each time from its own last text to the next. Where the
/// other process changed it in between, what this one makes is noted as nobody's.
fn write(dir: &Path, writer: &str, count: usize, mut told: impl FnMut(&[StepId])) {
    let mut record = LocalRecord::open(&dir.join("record.db"), VIEW).unwrap();
    for n in 0..count {
        let change = Change {
            id: new_id(),
            files: vec![HandedIn {
                path: "a.py".to_string(),
                before: held(n.checked_sub(1).map(|n| text(writer, n).into())),
                after: Some(text(writer, n).into()),
            }],
            author: person(writer),
            at_unix_ms: n as i64,
            cause: Cause::Saved,
        };
        let made = record.record_change(testing::grammars(), &change).unwrap();
        told(&[made.steps, made.nobodys].concat());
    }
}

/// Not a test of its own: the body of the other process, which the tests below start.
#[test]
fn the_other_process() {
    let Ok(what) = std::env::var(OTHER) else {
        return;
    };
    let [writer, count, dir] = what.splitn(3, ' ').collect::<Vec<_>>()[..] else {
        panic!("{what}");
    };
    write(Path::new(dir), writer, count.parse().unwrap(), |steps| {
        for step in steps {
            println!("\nstep {}", step.to_hex());
        }
    });
}

fn start(dir: &Path, writer: &str, count: usize) -> (Child, BufReader<ChildStdout>) {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_other_process", "--nocapture"])
        .env(OTHER, format!("{writer} {count} {}", dir.display()))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let says = BufReader::new(child.stdout.take().unwrap());
    (child, says)
}

fn steps_said(says: BufReader<ChildStdout>) -> impl Iterator<Item = StepId> {
    says.lines()
        .map_while(Result::ok)
        .filter_map(|line| StepId::from_hex(line.strip_prefix("step ")?))
}

/// Every step is whole, and the file is at a text that one of them wrote.
fn is_sound(dir: &Path) -> impl Listing {
    let record = open(dir);
    assert!(export(&record, &mut std::io::sink()).unwrap().is_whole());
    record
}

#[test]
fn two_processes_writing_at_once_lose_no_step() {
    const COUNT: usize = 60;
    let dir = tempfile::tempdir().unwrap();
    let (mut other, says) = start(dir.path(), "Bob", COUNT);
    let mut made = Vec::new();
    write(dir.path(), "Ann", COUNT, |steps| {
        made.extend_from_slice(steps)
    });
    made.extend(steps_said(says));
    assert!(other.wait().unwrap().success());

    let record = is_sound(dir.path());
    assert!(made.len() >= 2 * COUNT, "{} steps", made.len());
    for step in made {
        assert!(record.step(&step).unwrap().is_some());
    }
    for writer in ["Ann", "Bob"] {
        for n in 0..COUNT {
            let id = sorcerer_leyline_lang::TextId::of(text(writer, n).as_bytes());
            assert!(matches!(record.text(&id).unwrap(), Stored::Bytes(_)));
        }
    }
    let heads = record.heads(&VIEW, "a.py").unwrap().unwrap();
    let last = record.step(&heads.file).unwrap().unwrap().step.text;
    let lasts = ["Ann", "Bob"].map(|writer| {
        let text = text(writer, COUNT - 1);
        Some(sorcerer_leyline_lang::TextId::of(text.as_bytes()))
    });
    assert!(lasts.contains(&last));
}

/// While another process writes, who reads sees each change whole: the file's text has the
/// texts of its definitions in it.
#[test]
fn a_reader_sees_whole_changes_only() {
    let dir = tempfile::tempdir().unwrap();
    let reader = LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap();
    let look = open(dir.path());
    let (mut other, says) = start(dir.path(), "Bob", 60);
    let mut seen = std::collections::BTreeSet::new();
    while other.try_wait().unwrap().is_none() {
        let Some(heads) = look.heads(&VIEW, "a.py").unwrap() else {
            continue;
        };
        let bytes = |step: &StepId| {
            let kept = look.step(step).unwrap().expect("a head is there");
            match look.text(&kept.step.text.unwrap()).unwrap() {
                Stored::Bytes(bytes) => String::from_utf8(bytes).unwrap(),
                other => panic!("{other:?}"),
            }
        };
        let file = bytes(&heads.file);
        assert!(heads.steps.iter().all(|step| file.contains(&bytes(step))));
        assert!(reader.definition_at("a.py", "shared").unwrap().is_some());
        seen.insert(file);
    }
    drop(says);
    println!("{} of 60 texts were seen", seen.len());
}

#[test]
fn a_process_killed_in_a_write_leaves_a_record_that_opens() {
    for kill_after in [1, 4, 9, 16] {
        let dir = tempfile::tempdir().unwrap();
        let (mut other, says) = start(dir.path(), "Bob", 100_000);
        let mut said = steps_said(says);
        let made: Vec<StepId> = said.by_ref().take(kill_after).collect();
        other.kill().unwrap();
        other.wait().unwrap();
        // What it said before it was killed, though it was read after.
        let made: Vec<StepId> = made.into_iter().chain(said).collect();
        let record = is_sound(dir.path());
        for step in &made {
            assert!(record.step(step).unwrap().is_some());
        }
        write(dir.path(), "Ann", 2, |steps| assert!(!steps.is_empty()));
    }
}
