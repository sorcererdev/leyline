//! Who is said to have written what. Nothing in the record can be taken back, so it never
//! says more than is known: each test hands in changes that a caller sees in part, late or
//! twice, and asks for the authors.

mod common;

use common::{Folder, VIEW, new_id, open, person};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_record::{
    Author, Before, Cause, Certainty, Change, HandedIn, KeptStep, Link, Listing, Person, Record,
    RecordError, Recorded, StepId, ViewId,
};
use sorcerer_leyline_store::Oid;

const V0: &str = "def f(a):\n    return a + 1\n\n\ndef g(b):\n    return b * 9\n";

fn folder() -> (tempfile::TempDir, Folder) {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::open(dir.path());
    (dir, folder)
}

fn agent() -> Author {
    Author::Agent {
        name: "helper".to_string(),
        session: "s-1".to_string(),
        worked_for: Person {
            name: "Ann".to_string(),
            email: "Ann@example.com".to_string(),
        },
    }
}

fn v(n: usize) -> String {
    V0.replace("a + 1", &format!("a + {}", n + 1))
}

fn held(text: &str) -> Before {
    Before::Held(text.into())
}

/// Who came to each step of a definition, the oldest first.
fn all_who(folder: &Folder, path: &str, name: &str) -> Vec<(String, Cause)> {
    let definition = folder.at(path, name).definition;
    let steps = folder.record.history(&definition, usize::MAX).unwrap();
    steps
        .iter()
        .rev()
        .flat_map(|step| folder.who(step))
        .collect()
}

fn who(folder: &Folder, path: &str, name: &str) -> (String, Cause) {
    all_who(folder, path, name).pop().unwrap()
}

fn by(name: &str) -> (String, Cause) {
    let cause = match name {
        "nobody" => Cause::WhileUncut,
        "helper" => Cause::ByAnAgent,
        _ => Cause::Saved,
    };
    (name.to_string(), cause)
}

fn found() -> (String, Cause) {
    ("nobody".to_string(), Cause::FromTheDisk)
}

// ---- After a text that did not parse ----

const BROKEN: &str = "def f(a):\n    return a * 1000\n\n\ndef added(x):\n    return x - 7\n\n\n\
                      def last(:\n    pass\n";

fn mended() -> String {
    BROKEN.replace("(:", "():")
}

#[test]
fn who_mends_the_text_of_another_wrote_no_definition_in_it() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", V0);
    let g = folder.at("a.py", "g");
    folder.change(&[("a.py", Some(BROKEN))], &agent(), Cause::ByAnAgent);
    folder.save("a.py", &mended());
    for name in ["f", "added", "last"] {
        assert_eq!(who(&folder, "a.py", name), by("nobody"), "{name}");
    }
    // Who deleted `g` is not known either. The file's own steps say who saved what.
    let steps = folder.record.history(&g.definition, 1).unwrap();
    assert_eq!(steps[0].step.text, None);
    assert_eq!(folder.who(&steps[0]), [by("nobody")]);
    let file = all_who(&folder, "a.py", "");
    assert_eq!(file, [by("Ann"), by("helper"), by("Ann")]);
    // From here on all is as before.
    folder.save("a.py", &mended().replace("x - 7", "x - 8"));
    assert_eq!(who(&folder, "a.py", "added"), by("Ann"));
    assert_eq!(who(&folder, "a.py", "f"), by("nobody"));
}

#[test]
fn an_agent_that_mends_its_own_text_wrote_what_is_new() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", V0);
    for path in ["a.py", "new.py"] {
        for text in [BROKEN, &format!("{BROKEN}# more\n"), &mended()] {
            folder.change(&[(path, Some(text))], &agent(), Cause::ByAnAgent);
        }
        for name in ["f", "added", "last"] {
            assert_eq!(who(&folder, path, name), by("helper"), "{path} {name}");
        }
    }
    assert_eq!(all_who(&folder, "a.py", "f"), [by("Ann"), by("helper")]);
}

/// A merge left its marks on the disk. Who takes them out did not write what it brought.
#[test]
fn who_takes_out_the_marks_of_a_merge_did_not_write_it() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", V0);
    let marks = format!("<<<<<<< HEAD\n=======\n>>>>>>> theirs\n{V0}\n\ndef bobs(x): 7\n");
    folder.there_is("a.py", &marks);
    folder.save("a.py", &format!("{V0}\n\ndef bobs(x): 7\n"));
    assert_eq!(who(&folder, "a.py", "bobs"), by("nobody"));
    assert_eq!(all_who(&folder, "a.py", "f"), [by("Ann")]);
}

#[test]
fn a_file_first_seen_broken_was_not_written_by_who_mends_it() {
    let (_dir, mut folder) = folder();
    folder.there_is("a.py", BROKEN);
    folder.save("a.py", &format!("{BROKEN}# what\n"));
    assert!(!folder.has("a.py", "f"));
    folder.save("a.py", &mended());
    assert_eq!(who(&folder, "a.py", "f"), by("nobody"));
}

/// A definition that goes from a broken file to a whole one changed in the first.
#[test]
fn what_leaves_a_broken_file_of_another_is_nobodys() {
    let (_dir, mut folder) = folder();
    let long = "def moved(a, b):\n    total = a + b\n    return total * 2\n";
    folder.save_all(&[
        ("a.py", Some(&format!("{V0}\n\n{long}"))),
        ("b.py", Some("x = 1\n")),
    ]);
    let was = folder.at("a.py", "moved");
    let changed = long.replace("* 2", "* 3");
    let broken = format!("{V0}\n\n{changed}\n\ndef (\n");
    folder.change(&[("a.py", Some(&broken))], &agent(), Cause::ByAnAgent);
    let with_it = format!("x = 1\n\n\n{changed}");
    folder.save_all(&[("a.py", Some(V0)), ("b.py", Some(&with_it))]);
    let now = folder.at("b.py", "moved");
    assert_eq!(now.definition, was.definition);
    assert_eq!(folder.who(&now), [by("nobody")]);
}

// ---- A change that the record has already ----

/// All that the record holds, but not when it was written.
fn steps(
    dir: &tempfile::TempDir,
) -> (Vec<StepId>, Vec<Option<sorcerer_leyline_record::FileHeads>>) {
    let record = open(dir.path());
    let paths = record.paths_with_heads().unwrap();
    let heads = |(view, path): (ViewId, String)| record.heads(&view, &path).unwrap();
    (
        record.step_ids().unwrap(),
        paths.into_iter().map(heads).collect(),
    )
}

/// Each change of a day, handed in again at the end, from any of them on: as one does that
/// was ended after the write and before it noted that. A clock that stands still, or runs
/// backwards, is no matter.
#[test]
fn changes_handed_in_again_write_nothing() {
    let (dir, mut folder) = folder();
    let mut day = Vec::new();
    let mut hand_in = |files: &[(&str, Option<&str>)], by: &Author, cause: Cause| {
        folder.at_unix_ms = [5_000, 5_000, 4_000][day.len() % 3];
        folder.change(files, by, cause);
        day.push(folder.last.clone().unwrap());
    };
    let ann = person("Ann");
    hand_in(&[("a.py", Some(&v(0)))], &ann, Cause::Saved);
    // Done, undone and done again.
    for n in [1, 0, 1, 2] {
        hand_in(&[("a.py", Some(&v(n)))], &agent(), Cause::ByAnAgent);
    }
    hand_in(
        &[("a.py", Some(BROKEN)), ("n.txt", Some("1"))],
        &ann,
        Cause::Saved,
    );
    hand_in(
        &[("a.py", None), ("b.py", Some(BROKEN))],
        &ann,
        Cause::Saved,
    );
    hand_in(&[("b.py", Some(&mended()))], &agent(), Cause::ByAnAgent);
    hand_in(
        &[("b.py", None), ("c.py", Some(&mended()))],
        &ann,
        Cause::Saved,
    );
    // Another file takes the place of the one that went elsewhere.
    hand_in(&[("a.py", Some(&v(3)))], &ann, Cause::Saved);
    hand_in(&[("n.txt", None), ("n.md", Some("1"))], &ann, Cause::Saved);
    hand_in(&[("n.md", None)], &ann, Cause::Saved);
    let was = steps(&dir);
    for from in (0..day.len()).rev() {
        for change in &day[from..] {
            let made = folder
                .record
                .record_change(testing::grammars(), change)
                .unwrap();
            assert_eq!(made, Recorded::default(), "from {from}");
        }
    }
    assert_eq!(steps(&dir), was);
}

/// One id is one change. A second one under it is not dropped without a word.
#[test]
fn an_id_given_to_two_changes_is_refused() {
    let (dir, mut folder) = folder();
    folder.save("a.py", V0);
    let kept = folder.last.clone().unwrap();
    let mut other_text = kept.clone();
    other_text.files[0].after = Some(v(1).into());
    let other_cause = Change {
        cause: Cause::PointedAt,
        ..kept
    };
    let was = steps(&dir);
    for other in [other_text, other_cause] {
        let refused = folder.record.record_change(testing::grammars(), &other);
        assert!(matches!(refused, Err(RecordError::OtherChange(id)) if id == other.id));
        assert_eq!(steps(&dir), was);
    }
}

/// What watches the disk was first, and the agent that wrote the file tells of it second.
#[test]
fn a_change_that_the_disk_told_of_first_gets_the_name_of_its_author() {
    let (dir, mut folder) = folder();
    folder.save_all(&[("a.py", Some(V0)), ("n.txt", Some("1"))]);
    let mut told = |files: &[(&str, Option<&str>)], first: Option<Before>| {
        folder.change(files, &Author::Unknown, Cause::FromTheDisk);
        let mut same = folder.last.clone().unwrap();
        same.id = new_id();
        (same.author, same.cause) = (agent(), Cause::ByAnAgent);
        if let Some(before) = first {
            same.files[0].before = before;
        }
        let was = open(dir.path()).step_ids().unwrap();
        let made = folder
            .record
            .record_change(testing::grammars(), &same)
            .unwrap();
        assert_eq!(made.nobodys, []);
        assert_eq!(open(dir.path()).step_ids().unwrap(), was);
        made.steps
    };
    assert_eq!(told(&[("a.py", Some(&v(1)))], None).len(), 2);
    assert_eq!(told(&[("new.py", Some("x = 1\n"))], None).len(), 2);
    // Both files' definitions, and the one that is gone.
    let only_g = &V0[V0.find("def g").unwrap()..];
    assert_eq!(told(&[("a.py", Some(only_g))], None).len(), 2);
    assert_eq!(
        told(&[("a.py", None), ("b.py", Some(only_g))], None).len(),
        2
    );
    // One file takes the place of another, and what was there is no step before it.
    let moved = [("new.py", None), ("b.py", Some("x = 1\n"))];
    assert!(!told(&moved, None).is_empty());
    told(&[("new.py", Some("x = 1\n")), ("b.py", Some(only_g))], None);
    assert_eq!(told(&[("n.txt", None)], None).len(), 1);
    // Who says nothing of what was there claims nothing.
    let edited = only_g.replace("9", "8");
    let not_known = Some(Before::NotKnown);
    assert_eq!(told(&[("b.py", Some(&edited))], not_known).len(), 0);
    let both = [found(), by("helper")];
    assert_eq!(all_who(&folder, "new.py", "")[..2], both);
    assert_eq!(all_who(&folder, "b.py", "g")[1..3], both);
    let gone = folder.record.deleted_at("a.py").unwrap();
    assert_eq!(gone[0].step.place.name, "f");
    assert_eq!(folder.who(&gone[0]), both);
}

/// What the mender of a broken text may not have written is not theirs by being told twice.
#[test]
fn a_second_teller_does_not_claim_what_was_nobodys_for_a_reason() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", BROKEN);
    folder.change(&[("a.py", Some(&mended()))], &agent(), Cause::ByAnAgent);
    let mut same = folder.last.clone().unwrap();
    (same.id, same.author, same.cause) = (new_id(), person("Bob"), Cause::Saved);
    same.at_unix_ms += 1;
    folder
        .record
        .record_change(testing::grammars(), &same)
        .unwrap();
    assert_eq!(all_who(&folder, "a.py", "f"), [by("nobody")]);
    let last = all_who(&folder, "a.py", "").split_off(1);
    assert_eq!(last, [by("helper"), by("Bob")]);
}

/// `g` stood in a merge's marks, or in a file of no language, and nobody knows who wrote it.
/// Many nobodies are not one author: who takes the marks out or renames the file did not
/// write it, also when the disk told of that first, and knew what was there or did not.
#[test]
fn who_tells_of_it_after_the_disk_did_not_write_what_was_there() {
    let marks = format!("<<<<<<< HEAD\n{V0}=======\n>>>>>>> theirs\n");
    let rename = [("n.txt", None), ("n.py", Some(V0))];
    let cases = [
        ("a.py", marks.as_str(), vec![("a.py", Some(V0))]),
        ("n.txt", V0, rename.to_vec()),
    ];
    for (path, was, change) in &cases {
        for knew in [None, Some(false), Some(true)] {
            let (_dir, mut folder) = folder();
            folder.save(path, "x = 1\n");
            folder.change(&[(path, Some(was))], &Author::Unknown, Cause::FromTheDisk);
            let files = change.iter().map(|(path, after)| HandedIn {
                path: path.to_string(),
                before: match folder.files.get(*path) {
                    Some(bytes) => Before::Held(bytes.clone()),
                    None => Before::NoFile,
                },
                after: after.map(Into::into),
            });
            let by_agent = Change {
                id: new_id(),
                files: files.collect(),
                author: agent(),
                at_unix_ms: 9_000,
                cause: Cause::ByAnAgent,
            };
            if let Some(knew) = knew {
                let mut by_disk = by_agent.clone();
                by_disk.id = new_id();
                (by_disk.author, by_disk.cause) = (Author::Unknown, Cause::FromTheDisk);
                let file = by_disk.files.last_mut().unwrap();
                if !knew {
                    file.before = Before::NotKnown;
                }
                folder
                    .record
                    .record_change(testing::grammars(), &by_disk)
                    .unwrap();
            }
            folder
                .record
                .record_change(testing::grammars(), &by_agent)
                .unwrap();
            let (path, _) = *change.last().unwrap();
            let who = all_who(&folder, path, "g");
            assert_eq!(who, [by("nobody")], "{path} {knew:?}");
            assert!(all_who(&folder, path, "").contains(&by("helper")));
        }
    }
}

// ---- A true change is never dropped ----

/// The file was put back by a switch of branch, and the record was not told.
#[test]
fn an_edit_from_an_earlier_text_is_its_authors() {
    for after in [1, 7] {
        let (_dir, mut folder) = folder();
        for n in [0, 1, 2] {
            folder.save("a.py", &v(n));
        }
        folder.there_is("a.py", &v(0));
        // The same edit as once before, or another.
        folder.change(&[("a.py", Some(&v(after)))], &agent(), Cause::ByAnAgent);
        folder.save("a.py", &v(8));
        let who = all_who(&folder, "a.py", "f").split_off(3);
        assert_eq!(who, [found(), by("helper"), by("Ann")], "to {after}");
        assert_eq!(folder.text(&folder.at("a.py", "").step), v(8));
    }
}

/// The caller may also tell what it found when it opened the file.
#[test]
fn what_was_found_on_the_disk_is_told_first() {
    let (_dir, mut folder) = folder();
    for n in [0, 1] {
        folder.save("a.py", &v(n));
    }
    let (first, disk) = (v(0), Author::Unknown);
    let found_it = ("a.py", Before::NotKnown, Some(first.as_str()));
    folder.hand_in(found_it, &disk, Cause::FromTheDisk).unwrap();
    folder.there_is("a.py", &v(0));
    folder.save("a.py", &v(1));
    let who = all_who(&folder, "a.py", "f");
    assert_eq!(who, [by("Ann"), by("Ann"), found(), by("Ann")]);
}

/// Times are for people. Two changes of one time are two, also when the texts are the same.
#[test]
fn changes_of_one_time_are_each_recorded() {
    let (_dir, mut folder) = folder();
    let mut save = |files: &[(&str, Option<&str>)]| {
        folder.at_unix_ms = 20;
        folder.save_all(files)
    };
    save(&[("a.py", Some(&v(0)))]);
    for n in [1, 0, 1] {
        assert_eq!(save(&[("a.py", Some(&v(n)))]).steps.len(), 2);
    }
    let made = save(&[("a.py", Some(&v(1))), ("b.py", Some("x = 1\n"))]);
    assert_eq!(made.steps.len(), 2);
    assert_eq!(all_who(&folder, "a.py", "f"), vec![by("Ann"); 4]);
    assert!(folder.has("b.py", ""));
}

/// The second of two changes was first. The late one is taken as it says: that the file held
/// what it begins from, after all that the record has.
#[test]
fn a_change_that_comes_late_is_taken_as_said() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", &v(0));
    let (first, second) = (v(1), v(2));
    let second = ("a.py", held(&first), Some(second.as_str()));
    folder.hand_in(second, &agent(), Cause::ByAnAgent).unwrap();
    let first = ("a.py", held(V0), Some(first.as_str()));
    folder.hand_in(first, &person("Ann"), Cause::Saved).unwrap();
    let who = all_who(&folder, "a.py", "f");
    let expected = [by("Ann"), found(), by("helper"), found(), by("Ann")];
    assert_eq!(who, expected);
}

/// Two files that are equal were there all along. Which was opened first says nothing.
#[test]
fn files_first_seen_are_not_linked_to_their_equals() {
    let first_steps = |order: [&str; 2]| {
        let (_dir, mut folder) = folder();
        for path in order {
            folder.there_is(path, V0);
            folder.save(path, &v(1));
        }
        ["one/mod.py", "two/mod.py"].map(|path| {
            ["", "f", "g"].map(|name| {
                let now = folder.at(path, name);
                let first = folder.record.history(&now.definition, 9).unwrap().pop();
                let first = first.unwrap();
                assert_eq!(first.step.parents.as_slice(), [], "{path} {name}");
                first.id
            })
        })
    };
    let there = first_steps(["one/mod.py", "two/mod.py"]);
    assert_eq!(there, first_steps(["two/mod.py", "one/mod.py"]));
}

/// Two empty files have nothing to do with each other.
#[test]
fn an_empty_file_came_from_nowhere() {
    let (_dir, mut folder) = folder();
    folder.save("a/__init__.py", "");
    folder.save("b/__init__.py", "");
    let new = folder.at("b/__init__.py", "").step;
    assert_eq!(new.parents.as_slice(), []);
}

/// The disk told of one half of a rename, and then Ann of the whole.
#[test]
fn half_a_rename_told_first_leaves_the_link_to_who_wrote_it() {
    let bob = person("Bob");
    for (path, to) in [("a.py", "b.py"), ("a.txt", "b.txt")] {
        for half in [[(path, None)], [(to, Some(V0))]] {
            let (_dir, mut folder) = folder();
            folder.change(&[(path, Some(V0))], &bob, Cause::Saved);
            let names = ["", "f"].into_iter().filter(|name| folder.has(path, name));
            let bobs: Vec<_> = names.map(|name| (name, folder.at(path, name))).collect();
            folder.change(&half, &Author::Unknown, Cause::FromTheDisk);
            folder.there_is(path, V0);
            folder.files.remove(to);
            folder.save_all(&[(path, None), (to, Some(V0))]);
            for (name, was) in bobs {
                let now = folder.at(to, name);
                let from = now.step.parents.as_slice();
                assert_eq!((from.len(), from[0].step), (1, was.id), "{to} {name}");
                assert_eq!(from[0].link, Link::CameFrom);
                assert_eq!(from[0].certainty, Certainty::Guessed);
                assert_eq!(now.notes[0].scores[0].value(), 1.0);
                assert!(!folder.has(path, name));
            }
        }
    }
}

// ---- What was there before ----

#[test]
fn who_does_not_know_what_was_there_claims_and_deletes_nothing() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", V0);
    let ann = person("Ann");
    let edited = V0.replace("b * 9", "b * 8");
    let handed = ("a.py", Before::NotKnown, Some(edited.as_str()));
    let made = folder.hand_in(handed.clone(), &ann, Cause::Saved).unwrap();
    assert_eq!((made.steps.len(), made.nobodys.len()), (0, 2));
    assert_eq!(all_who(&folder, "a.py", "f"), [by("Ann")]);
    assert_eq!(all_who(&folder, "a.py", "g"), [by("Ann"), found()]);
    let made = folder.hand_in(handed, &ann, Cause::Saved).unwrap();
    assert_eq!(made, Recorded::default());
    // A file that the record never saw.
    let handed = ("b.py", Before::NotKnown, Some(V0));
    folder.hand_in(handed, &ann, Cause::Saved).unwrap();
    let seen = ("nobody".to_string(), Cause::FirstSeen);
    assert_eq!(all_who(&folder, "b.py", "f"), [seen]);
    // A read that failed twice looks like this.
    let handed = ("a.py", Before::NotKnown, None);
    let refused = folder.hand_in(handed, &ann, Cause::Saved);
    assert!(matches!(refused, Err(RecordError::GoneFromNotKnown(_))));
    assert!(folder.has("a.py", "f"));
}

/// There was no file, says the caller, and the record has one: it was deleted unseen.
#[test]
fn a_deletion_unseen_is_nobodys_and_a_new_file_goes_on_from_it() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", V0);
    folder.files.clear();
    folder.change(&[("a.py", Some(&v(1)))], &agent(), Cause::ByAnAgent);
    for name in ["", "f", "g"] {
        let who = all_who(&folder, "a.py", name);
        assert_eq!(who, [by("Ann"), found(), by("helper")]);
    }
}

/// It is nowhere else any more.
#[test]
fn a_file_first_seen_as_it_is_deleted_is_kept() {
    let (_dir, mut folder) = folder();
    folder.there_is("a.py", V0);
    folder.change(&[("a.py", None)], &agent(), Cause::ByAnAgent);
    let gone: Vec<KeptStep> = folder.record.deleted_at("a.py").unwrap();
    assert_eq!(gone.len(), 3);
    for kept in gone {
        assert_eq!(folder.who(&kept), [by("helper")]);
        let steps = folder.record.history(&kept.definition, 9).unwrap();
        assert_eq!(folder.who(&steps[1])[0].1, Cause::FirstSeen);
    }
}

// ---- What is refused ----

#[test]
fn a_path_that_is_not_one_from_the_root_is_refused() {
    let (dir, mut folder) = folder();
    let ann = person("Ann");
    for path in [
        "",
        "/a.py",
        "a//b.py",
        "./a.py",
        "a/../b.py",
        "a/",
        "a\\b.py",
        "C:/a.py",
        "a\0.py",
    ] {
        let handed = (path, Before::NoFile, Some(V0));
        let refused = folder.hand_in(handed, &ann, Cause::Saved);
        assert!(matches!(refused, Err(RecordError::BadPath(_))), "{path:?}");
    }
    folder.save("good.py", V0);
    let mut twice = folder.last.clone().unwrap();
    twice.files[0].path = "a.py".to_string();
    twice.files.push(twice.files[0].clone());
    let refused = folder.record.record_change(testing::grammars(), &twice);
    assert!(matches!(refused, Err(RecordError::BadPath(_))));
    let record = open(dir.path());
    assert_eq!(record.heads(&VIEW, "a.py").unwrap(), None);
    assert_eq!(record.paths_with_heads().unwrap().len(), 1);
}

#[test]
fn an_author_with_no_name_and_a_cause_of_another_are_refused() {
    let (dir, mut folder) = folder();
    let nameless = person(" ");
    let of_nobody = |name: &str| Author::Agent {
        name: name.to_string(),
        session: String::new(),
        worked_for: Person {
            name: "Ann".to_string(),
            email: String::new(),
        },
    };
    let mut hand_in =
        |by: &Author, cause: Cause| folder.hand_in(("a.py", Before::NoFile, Some(V0)), by, cause);
    for by in [&nameless, &of_nobody("")] {
        let refused = hand_in(by, Cause::PointedAt);
        assert!(matches!(refused, Err(RecordError::NoName)), "{by:?}");
    }
    let (ann, nobody) = (person("Ann"), Author::Unknown);
    for (by, cause) in [
        (&nobody, Cause::Saved),
        (&agent(), Cause::Saved),
        (&ann, Cause::ByAnAgent),
        (&ann, Cause::FromTheDisk),
        (&nobody, Cause::BroughtBack(StepId([1; 32]))),
        (&nobody, Cause::FirstSeen),
        (&nobody, Cause::CutAnew),
        (&nobody, Cause::WhileUncut),
    ] {
        let refused = hand_in(by, cause.clone());
        assert!(
            matches!(refused, Err(RecordError::BadCause(_))),
            "{cause:?}"
        );
    }
    assert_eq!(open(dir.path()).step_ids().unwrap(), []);
    // The session of an agent, and who wrote a commit, are not always known.
    hand_in(&of_nobody("helper"), Cause::ByAnAgent).unwrap();
    let commit = Cause::InACommit(Oid(vec![1; 20]));
    folder
        .hand_in(("b.py", Before::NoFile, Some(V0)), &nobody, commit)
        .unwrap();
}
