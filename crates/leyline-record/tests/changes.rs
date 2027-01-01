//! Recording changes: each test hands in the texts of some files, one save after another,
//! and asks what became of the definitions in them.

mod common;

use std::collections::BTreeSet;

use common::{Folder, VIEW, new_id, open, person};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_record::{
    Author, Before, Cause, Certainty, Change, DefinitionId, FileHeads, HandedIn, KeptStep, Link,
    LocalRecord, Moved, Parent, Parents, Person, Record, RecordError, StepId, ViewId,
    definitions_in,
};

const SHOP: &str = "class Shop:\n    def ring(self):\n        return self.bell + 1\n\n    \
                    def shut(self):\n        return self.door * 2\n\n\ndef top(a, b):\n    \
                    return a - b\n";
const NAMES: [(&str, &str); 5] = [
    ("shop.py", ""),
    ("shop.py", "Shop"),
    ("shop.py", "Shop.ring"),
    ("shop.py", "Shop.shut"),
    ("shop.py", "top"),
];
const TOTAL: &str = "def total(items):\n    amount = 0\n    for item in items:\n        \
                     amount += item.price\n    return amount\n";
const OTHER: &str = "def other(text):\n    return text.strip()\n";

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

fn went(from: &KeptStep) -> Parents {
    Parents::after(from.id)
}

fn is_a_first_step(kept: &KeptStep) -> bool {
    kept.step.parents == Parents::none() && kept.definition.0 == kept.id.0
}

// ---- What a save makes ----

#[test]
fn a_new_file_makes_a_step_for_each_part() {
    let (_dir, mut folder) = folder();
    let made = folder.save("shop.py", SHOP);
    assert_eq!(made.steps.len(), 5);
    assert_eq!(made.nobodys, []);
    assert_eq!(folder.places(&made.steps, &NAMES).len(), 5);
    for (path, name) in NAMES {
        let kept = folder.at(path, name);
        assert!(is_a_first_step(&kept), "{name}");
        assert_eq!(folder.who(&kept), [("Ann".to_string(), Cause::Saved)]);
    }
    assert_eq!(folder.text(&folder.at("shop.py", "").step), SHOP);
    let kinds = ["module", "class", "function"];
    let kind = |name| folder.at("shop.py", name).notes[0].cut.kind.clone();
    assert_eq!([kind(""), kind("Shop"), kind("top")], kinds);
}

#[test]
fn the_same_text_again_makes_no_step() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let before = folder.at("shop.py", "");
    assert_eq!(folder.save("shop.py", SHOP), Default::default());
    assert_eq!(folder.at("shop.py", ""), before);
}

#[test]
fn a_changed_body_is_one_step_for_it_and_one_for_each_container() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let ring = folder.at("shop.py", "Shop.ring");
    let made = folder.save("shop.py", &SHOP.replace("bell + 1", "bell + 2"));
    assert_eq!(made.steps.len(), 3);
    assert_eq!(
        folder.places(&made.steps, &NAMES),
        ["shop.py:", "shop.py:Shop", "shop.py:Shop.ring"]
    );
    let now = folder.at("shop.py", "Shop.ring");
    assert_eq!(now.step.parents, went(&ring));
    assert_eq!(now.definition, ring.definition);
}

#[test]
fn a_history_has_the_newest_first() {
    let (_dir, mut folder) = folder();
    for body in ["1", "2", "1"] {
        folder.save("a.py", &format!("def f(): {body}\n"));
    }
    let texts = ["def f(): 1", "def f(): 2", "def f(): 1"];
    assert_eq!(folder.told("a.py", "f"), texts);
}

#[test]
fn a_comment_beside_a_definition_moves_the_file_alone() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let made = folder.save("shop.py", &format!("{SHOP}\n\n# the end\n"));
    assert_eq!(folder.places(&made.steps, &NAMES), ["shop.py:"]);
    assert_eq!(made.steps.len(), 1);
}

// ---- What the matcher says ----

#[test]
fn a_rename_with_the_same_body_went_on() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", TOTAL);
    let was = folder.at("a.py", "total");
    folder.save("a.py", &TOTAL.replace("total", "add_up"));
    let now = folder.at("a.py", "add_up");
    assert_eq!(now.step.parents, went(&was));
    assert!(!folder.has("a.py", "total"));
    assert_eq!(folder.told("a.py", "add_up").len(), 2);
}

#[test]
fn a_rename_with_a_rewrite_is_a_guess_with_its_score() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", &format!("{TOTAL}\n\n{OTHER}"));
    let was = folder.at("a.py", "total");
    let rewritten = TOTAL
        .replace("total", "add_up")
        .replace("item.price", "item.price * item.count");
    folder.save("a.py", &format!("{rewritten}\n\n{OTHER}"));
    let now = folder.at("a.py", "add_up");
    let guessed = Parent {
        step: was.id,
        link: Link::Went,
        certainty: Certainty::Guessed,
    };
    assert_eq!(now.step.parents.as_slice(), [guessed]);
    let score = now.notes[0].scores[0].value();
    assert!(score > 0.5 && score < 1.0, "{score}");
    assert_eq!(now.definition, was.definition);
}

#[test]
fn a_function_moved_between_two_files_of_one_change_went_on() {
    let (_dir, mut folder) = folder();
    let both = format!("{OTHER}\n\n{TOTAL}");
    folder.save_all(&[("a.py", Some(&both)), ("b.py", Some("import os\n"))]);
    let was = folder.at("a.py", "total");
    let with_it = format!("import os\n\n\n{TOTAL}");
    // The files are given in either order.
    folder.save_all(&[("b.py", Some(&with_it)), ("a.py", Some(OTHER))]);
    let now = folder.at("b.py", "total");
    assert_eq!(now.step.parents, went(&was));
    assert_eq!(now.step.text, was.step.text);
    assert!(!folder.has("a.py", "total"));
}

#[test]
fn a_file_moved_takes_its_definitions_with_it() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let was = NAMES.map(|(path, name)| folder.at(path, name));
    let made = folder.save_all(&[("shop.py", None), ("old/shop.py", Some(SHOP))]);
    assert_eq!(made.steps.len(), 5);
    for ((_, name), was) in NAMES.iter().zip(was) {
        let now = folder.at("old/shop.py", name);
        assert_eq!(now.step.parents, went(&was), "{name}");
        assert!(!folder.has("shop.py", name));
    }
}

#[test]
fn a_copy_names_what_it_came_from() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", TOTAL);
    let source = folder.at("a.py", "total");
    let copy = TOTAL.replace("total", "total_again");
    folder.save("a.py", &format!("{TOTAL}\n\n{copy}"));
    let copied = folder.at("a.py", "total_again");
    let from = Parent {
        step: source.id,
        link: Link::CameFrom,
        certainty: Certainty::Sure,
    };
    assert_eq!(copied.step.parents.as_slice(), [from]);
    assert_eq!(copied.definition.0, copied.id.0);
    assert_eq!(folder.at("a.py", "total").id, source.id);
}

// ---- Texts that do not parse, and files of no language ----

const BROKEN: &str = "class Shop:\n    def ring(self:\n        return (self.bell + 1\n";

#[test]
fn a_broken_text_is_one_step_and_moves_no_definition() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let was = NAMES.map(|(path, name)| folder.at(path, name));
    let made = folder.save("shop.py", BROKEN);
    assert_eq!(made.steps, [folder.at("shop.py", "").id]);
    assert_eq!(folder.at("shop.py", "").step.parents, went(&was[0]));
    assert_eq!(folder.text(&folder.at("shop.py", "").step), BROKEN);
    for ((path, name), was) in NAMES.iter().zip(&was).skip(1) {
        assert_eq!(folder.at(path, name).id, was.id, "{name}");
    }
}

#[test]
fn the_text_after_a_broken_one_goes_on_from_the_last_that_parsed() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let was = NAMES.map(|(path, name)| folder.at(path, name));
    folder.save("shop.py", BROKEN);
    folder.save("shop.py", &format!("{BROKEN}\n"));
    let broken = folder.at("shop.py", "");
    let made = folder.save("shop.py", &SHOP.replace("a - b", "b - a"));
    assert_eq!(
        folder.places(&made.steps, &NAMES),
        ["shop.py:", "shop.py:top"]
    );
    assert_eq!(folder.at("shop.py", "").step.parents, went(&broken));
    assert_eq!(folder.at("shop.py", "top").step.parents, went(&was[4]));
    assert_eq!(folder.at("shop.py", "Shop").id, was[1].id);
    assert_eq!(folder.told("shop.py", "").len(), 4);
}

#[test]
fn a_broken_file_that_moves_takes_its_definitions_with_it() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    folder.save("shop.py", BROKEN);
    let (file, ring) = (folder.at("shop.py", ""), folder.at("shop.py", "Shop.ring"));
    folder.save_all(&[("shop.py", None), ("b.py", Some(BROKEN))]);
    assert_eq!(folder.at("b.py", "").step.parents, went(&file));
    assert_eq!(folder.at("b.py", "Shop.ring").step.parents, went(&ring));
    assert!(!folder.has("shop.py", "Shop.ring"));
    let moved = folder.at("b.py", "Shop.ring");
    folder.save("b.py", &SHOP.replace("bell + 1", "bell + 2"));
    let mended = folder.at("b.py", "Shop.ring");
    assert_eq!(mended.step.parents, went(&moved));
}

/// What a language is told by is the path, so a move may take it away, or give one.
#[test]
fn a_broken_file_that_moves_to_a_path_of_no_language_is_one_definition() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    folder.save("shop.py", BROKEN);
    let (file, ring) = (folder.at("shop.py", ""), folder.at("shop.py", "Shop.ring"));
    folder.save_all(&[("shop.py", None), ("shop.txt", Some(BROKEN))]);
    assert_eq!(folder.at("shop.txt", "").step.parents, went(&file));
    assert!(!folder.has("shop.txt", "Shop.ring") && !folder.has("shop.py", "Shop.ring"));
    let steps = folder.record.history(&ring.definition, usize::MAX).unwrap();
    assert_eq!(steps[0].step.text, None);
    folder.save_all(&[("shop.txt", None), ("shop.py", Some(BROKEN))]);
    assert_eq!(folder.at("shop.py", "").definition, file.definition);
    folder.save("shop.py", SHOP);
    assert_eq!(
        folder.at("shop.py", "Shop.ring").definition,
        ring.definition
    );
    assert_eq!(folder.at("shop.py", "").definition, file.definition);
}

/// The matcher does not follow a file from one language, or none, to another.
#[test]
fn a_file_renamed_to_another_language_goes_on() {
    let (_dir, mut folder) = folder();
    let bob = person("Bob");
    let text = "# One\n\nWords.\n";
    for (from, to) in [("n.txt", "n.md"), ("n.toml", "m.md"), ("old.md", "n.py")] {
        folder.change(&[(from, Some(text))], &bob, Cause::Saved);
        let was = folder.at(from, "");
        folder.save_all(&[(to, Some(text)), (from, None)]);
        let now = folder.at(to, "");
        assert_eq!(now.step.parents, went(&was), "{from} to {to}");
        assert_eq!(folder.who(&now)[0].0, "Ann");
        assert!(!folder.has(from, ""));
        if to.ends_with(".md") {
            let nobody = ("nobody".to_string(), Cause::WhileUncut);
            assert_eq!(folder.who(&folder.at(to, "One")), [nobody], "{from}");
        }
    }
    folder.change(&[("mine.txt", Some(text))], &bob, Cause::Saved);
    let renamed = [("mine.txt", None), ("mine.md", Some(text))];
    folder.change(&renamed, &bob, Cause::Saved);
    assert_eq!(folder.who(&folder.at("mine.md", "One"))[0].0, "Bob");
}

/// Of a path that a file left, nothing goes on: a new file there is another one.
#[test]
fn a_new_file_where_one_was_renamed_is_another() {
    let (dir, mut folder) = folder();
    folder.save("a.py", TOTAL);
    let was = folder.at("a.py", "total");
    folder.save_all(&[("a.py", None), ("b.py", Some(TOTAL))]);
    assert!(!folder.has("a.py", "") && !folder.has("a.py", "total"));
    let heads = open(dir.path()).heads(&VIEW, "a.py").unwrap().unwrap();
    assert!(heads.has_no_file());
    folder.save("a.py", OTHER);
    assert!(is_a_first_step(&folder.at("a.py", "other")));
    let file = |path| folder.at(path, "").definition;
    assert_ne!(file("a.py"), file("b.py"));
    assert_eq!(folder.at("b.py", "total").definition, was.definition);
}

/// A key can be empty, as the file's own name is, and can be written as the rules number
/// one that is there twice.
#[test]
fn no_two_definitions_of_a_file_are_at_one_place() {
    for (path, text) in [
        ("a.toml", "\"\" = 1\n[a]\nb = 1\n"),
        (
            "a.json",
            "{\"a\": 1, \"a\": 2, \"a#2\": 3, \"\": {\"\": 4}}",
        ),
    ] {
        let (dir, mut folder) = folder();
        folder.save(path, text);
        let record = open(dir.path());
        let heads = record.heads(&VIEW, path).unwrap().unwrap();
        let said = record.said(&heads.steps).unwrap();
        let names: BTreeSet<&str> = said.iter().map(|said| said.place.name.as_str()).collect();
        assert_eq!(names.len(), said.len(), "{said:?}");
        assert!(said.len() > 2, "{said:?}");
        let definitions = |folder: &Folder| -> Vec<DefinitionId> {
            let of = |name: &&str| folder.at(path, name).definition;
            names.iter().map(of).collect()
        };
        let was = definitions(&folder);
        folder.save_all(&[(path, None)]);
        folder.save(path, text);
        assert_eq!(definitions(&folder), was);
    }
}

#[test]
fn a_file_of_no_language_is_one_definition() {
    let (_dir, mut folder) = folder();
    folder.save("notes.txt", "one\n");
    folder.save("notes.txt", "two\n");
    let was = folder.at("notes.txt", "");
    assert_eq!(folder.told("notes.txt", ""), ["two\n", "one\n"]);
    folder.save_all(&[("notes.txt", None), ("more.txt", Some("two\n"))]);
    assert_eq!(folder.at("more.txt", "").step.parents, went(&was));
    assert_eq!(was.notes[0].cut.language, "");
}

// ---- What is gone, and comes back ----

#[test]
fn a_file_that_is_gone_keeps_its_steps_and_says_who_deleted_it() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let was = NAMES.map(|(path, name)| folder.at(path, name));
    let made = folder.change(&[("shop.py", None)], &person("Bob"), Cause::Saved);
    assert_eq!(made.steps.len(), 5);
    let record = open(dir.path());
    for ((path, name), was) in NAMES.iter().zip(was) {
        assert!(!folder.has(path, name));
        let steps = folder.record.history(&was.definition, usize::MAX).unwrap();
        assert_eq!(steps.len(), 2, "{name}");
        assert_eq!(steps[0].step.text, None);
        assert_eq!(steps[0].notes[0].author, person("Bob").id());
        assert_eq!(steps[0].notes[0].cut, was.notes[0].cut);
        assert_eq!(steps[1], was);
    }
    let heads = record.heads(&VIEW, "shop.py").unwrap().unwrap();
    assert_eq!(heads.steps, []);
}

#[test]
fn what_comes_back_goes_on_from_where_it_was_deleted() {
    let (_dir, mut folder) = folder();
    let both = format!("{OTHER}\n\n{TOTAL}");
    folder.save("a.py", &both);
    let was = folder.at("a.py", "total");
    // Out of its file and back, then with its file and back.
    folder.save("a.py", OTHER);
    assert!(!folder.has("a.py", "total"));
    folder.save("a.py", &both);
    assert_eq!(folder.at("a.py", "total").definition, was.definition);
    folder.save_all(&[("a.py", None)]);
    folder.save("a.py", &both);
    assert_eq!(folder.at("a.py", "total").definition, was.definition);
    let text = TOTAL.trim_end();
    let told = [text, "gone", text, "gone", text];
    assert_eq!(folder.told("a.py", "total"), told);
    assert_eq!(folder.told("a.py", "").len(), 5);
}

/// The first `total` lives on as `add_up`. A new one with the very text that it began with
/// is another definition: its first step would have the same id.
#[test]
fn a_new_definition_never_takes_the_id_of_one_that_has_left_its_place() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", &format!("{OTHER}\n\n{TOTAL}"));
    let first = folder.at("a.py", "total");
    let mut ids = vec![first.definition];
    let away = format!("{OTHER}\n\n{}", TOTAL.replace("total", "add_up"));
    let changed = away.replace("amount += item.price", "amount -= item.price + 1");
    for round in 0..2 {
        folder.save("a.py", &away);
        folder.save("a.py", &changed);
        // So that the matcher does not take the new one for a copy.
        let longer = changed.replace("return amount", "log(amount)\n    return amount, items");
        folder.save("a.py", &longer);
        folder.save("a.py", &format!("{longer}\n\n{TOTAL}"));
        let new = folder.at("a.py", "total");
        assert!(!ids.contains(&new.definition), "round {round}");
        assert_eq!(new.step.text, first.step.text);
        ids.push(new.definition);
        folder.save("a.py", &format!("{OTHER}\n\n{TOTAL}"));
    }
}

#[test]
fn a_text_brought_back_names_both() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", TOTAL);
    let old = folder.at("a.py", "total");
    folder.save("a.py", &TOTAL.replace("price", "cost"));
    let last = folder.at("a.py", "total");
    let why = Cause::BroughtBack(old.id);
    folder.change(&[("a.py", Some(TOTAL))], &person("Ann"), why.clone());
    let now = folder.at("a.py", "total");
    assert_eq!(now.step.text, old.step.text);
    assert_eq!(now.step.parents, went(&last));
    assert_eq!(folder.who(&now), [("Ann".to_string(), why)]);
}

// ---- What was there before ----

#[test]
fn a_first_save_claims_only_what_it_changed() {
    let (_dir, mut folder) = folder();
    folder.there_is("shop.py", SHOP);
    let made = folder.save("shop.py", &SHOP.replace("bell + 1", "bell + 2"));
    assert_eq!((made.nobodys.len(), made.steps.len()), (5, 3));
    for name in ["Shop.shut", "top"] {
        let kept = folder.at("shop.py", name);
        let nobody = ("nobody".to_string(), Cause::FirstSeen);
        assert_eq!(folder.who(&kept), [nobody], "{name}");
    }
    let ring = folder.at("shop.py", "Shop.ring");
    assert_eq!(folder.who(&ring), [("Ann".to_string(), Cause::Saved)]);
    let steps = folder.record.history(&ring.definition, usize::MAX).unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(folder.who(&steps[1])[0].1, Cause::FirstSeen);
}

/// The record was not told of a change: the next one that is handed in says so.
#[test]
fn what_changed_unseen_is_nobodys() {
    let (_dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let unseen = SHOP.replace("a - b", "b - a");
    folder.there_is("shop.py", &unseen);
    let helper = agent();
    let after = unseen.replace("bell + 1", "bell + 2");
    folder.change(&[("shop.py", Some(&after))], &helper, Cause::ByAnAgent);
    let who = |name| folder.who(&folder.at("shop.py", name))[0].clone();
    assert_eq!(who("top"), ("nobody".to_string(), Cause::FromTheDisk));
    let by_helper = ("helper".to_string(), Cause::ByAnAgent);
    assert_eq!(who("Shop.ring"), by_helper);
    assert_eq!(who("Shop.shut"), ("Ann".to_string(), Cause::Saved));
}

/// A second folder of one project, such as a new clone, has the definitions that the
/// record knows.
#[test]
fn a_second_folder_is_at_the_steps_that_are_there() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    folder.save("shop.py", &SHOP.replace("a - b", "a + b"));
    let mut second = Folder::of_view(dir.path(), ViewId([2; 16]));
    second.there_is("shop.py", SHOP);
    let made = second.save("shop.py", &SHOP.replace("a - b", "a * b"));
    assert_eq!(made.nobodys, []);
    let (here, there) = (second.at("shop.py", "top"), folder.at("shop.py", "top"));
    assert_eq!(here.definition, there.definition);
    assert_eq!(here.step.parents, there.step.parents);
    assert_eq!(
        second.at("shop.py", "Shop").id,
        folder.at("shop.py", "Shop").id
    );
    // Neither moved the other.
    let text = |of: &Folder| of.text(&of.at("shop.py", "top").step);
    assert!(text(&folder).contains("a + b") && text(&second).contains("a * b"));
}

#[test]
fn two_people_who_save_the_same_from_one_step_made_one_step() {
    let (dir, mut folder) = folder();
    folder.save("a.py", "def f(): 1\n");
    let mut second = Folder::of_view(dir.path(), ViewId([2; 16]));
    second.there_is("a.py", "def f(): 1\n");
    folder.save("a.py", "def f(): 2\n");
    second.at_unix_ms = 9_000;
    let bob = person("Bob");
    second.change(&[("a.py", Some("def f(): 2\n"))], &bob, Cause::Saved);
    assert_eq!(folder.at("a.py", "f"), second.at("a.py", "f"));
    let names = folder.who(&folder.at("a.py", "f"));
    let names: Vec<&str> = names.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Ann", "Bob"]);
}

// ---- Rules that changed, and texts that were erased ----

/// The heads of a file as other rules would have left them.
fn cut_by_other_rules(dir: &std::path::Path, change: impl Fn(&mut Vec<StepId>)) {
    let mut record = open(dir);
    let heads = record.heads(&VIEW, "shop.py").unwrap().unwrap();
    let mut other = FileHeads {
        rules: [9; 32],
        ..heads.clone()
    };
    change(&mut other.steps);
    let moved = record.move_heads(&VIEW, "shop.py", Some(&heads), Some(&other));
    assert_eq!(moved.unwrap(), Moved::Yes);
}

#[test]
fn what_other_rules_make_of_a_file_is_nobodys() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let ring = folder.at("shop.py", "Shop.ring");
    let shut = folder.at("shop.py", "Shop.shut");
    // The rules of then knew no methods but `ring`, and had one definition more.
    cut_by_other_rules(dir.path(), |steps| {
        steps.remove(3);
    });
    let made = folder.save("shop.py", &SHOP.replace("a - b", "b - a"));
    assert_eq!((made.nobodys.len(), made.steps.len()), (1, 2));
    assert_eq!(folder.at("shop.py", "Shop.ring").id, ring.id);
    let new = folder.at("shop.py", "Shop.shut");
    assert_ne!(new.id, shut.id);
    assert_eq!(folder.who(&new)[0].1, Cause::CutAnew);
    assert_eq!(folder.who(&folder.at("shop.py", "top"))[0].0, "Ann");
}

#[test]
fn a_definition_that_the_rules_do_not_know_any_more_is_gone() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    folder.save("b.py", TOTAL);
    let extra = folder.at("b.py", "total");
    cut_by_other_rules(dir.path(), |steps| steps.push(extra.id));
    let made = folder.save("shop.py", &SHOP.replace("a - b", "b - a"));
    assert_eq!((made.nobodys.len(), made.steps.len()), (1, 2));
    let steps = folder
        .record
        .history(&extra.definition, usize::MAX)
        .unwrap();
    assert_eq!(steps[0].step.text, None);
    assert_eq!(folder.who(&steps[0])[0].1, Cause::CutAnew);
}

#[test]
fn a_file_whose_last_text_was_erased_goes_on_by_the_names_in_it() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let was = NAMES.map(|(path, name)| folder.at(path, name));
    let by = person("Ann").id().0;
    let raw = rusqlite::Connection::open(dir.path().join("record.db")).unwrap();
    raw.execute(
        "UPDATE texts SET own = NULL, members = NULL, erased_by = ?1, erased_at = 1 WHERE id = ?2",
        rusqlite::params![by, was[2].step.text.unwrap().0],
    )
    .unwrap();
    folder.files.clear();
    let renamed = SHOP.replace("bell + 1", "bell").replace("top", "low");
    let change = Change {
        id: new_id(),
        files: vec![HandedIn {
            path: "shop.py".to_string(),
            before: Before::Held(SHOP.replace("bell + 1", "bell").into()),
            after: Some(renamed.into()),
        }],
        author: person("Ann"),
        at_unix_ms: 5_000,
        cause: Cause::Saved,
    };
    folder
        .record
        .record_change(testing::grammars(), &change)
        .unwrap();
    let ring = folder.at("shop.py", "Shop.ring");
    assert_eq!(ring.step.parents, went(&was[2]));
    assert_eq!(folder.at("shop.py", "low").step.parents, went(&was[4]));
}

// ---- What is refused, and asked ----

#[test]
fn a_change_that_is_refused_puts_nothing() {
    let (_dir, mut folder) = folder();
    folder.save("a.py", TOTAL);
    let was = folder.at("a.py", "total");
    let change = Change {
        id: new_id(),
        files: vec![HandedIn {
            path: "a.py".to_string(),
            before: Before::Held(TOTAL.into()),
            after: Some(TOTAL.replace("price", "cost").into()),
        }],
        author: person("Ann"),
        at_unix_ms: 1,
        cause: Cause::BroughtBack(StepId([3; 32])),
    };
    let refused = folder.record.record_change(testing::grammars(), &change);
    assert!(matches!(refused, Err(RecordError::NoStep(_))));
    assert_eq!(folder.at("a.py", "total"), was);
}

#[test]
fn a_record_is_seen_by_who_opens_it_later() {
    let (dir, mut folder) = folder();
    folder.save("shop.py", SHOP);
    let record = LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap();
    for (path, name) in NAMES {
        let there = record.definition_at(path, name).unwrap();
        assert_eq!(there, Some(folder.at(path, name)));
    }
    assert_eq!(record.definition_at("shop.py", "none").unwrap(), None);
    assert_eq!(record.definition_at("none.py", "").unwrap(), None);
}

#[test]
fn a_history_has_as_many_steps_as_are_asked_for() {
    let (_dir, mut folder) = folder();
    for n in 0..5 {
        folder.save("a.py", &format!("def f(): {n}\n"));
    }
    let last = folder.at("a.py", "f");
    let newest = folder.record.history(&last.definition, 2).unwrap();
    assert_eq!(newest[0], last);
    assert_eq!(newest[0].step.parents, went(&newest[1]));
    assert_eq!(newest.len(), 2);
    let step = folder.record.step(&newest[1].id).unwrap();
    assert_eq!(step.as_ref(), Some(&newest[1]));
}

#[test]
fn what_was_deleted_can_be_asked_for() {
    let (dir, mut folder) = folder();
    let both = format!("{OTHER}\n\n{TOTAL}");
    let gone = |folder: &Folder| -> Vec<(String, DefinitionId)> {
        let gone = folder.record.deleted_at("a.py").unwrap();
        assert!(gone.iter().all(|kept| kept.step.text.is_none()));
        let said = |kept: KeptStep| (kept.step.place.name, kept.definition);
        gone.into_iter().map(said).collect()
    };
    folder.save("a.py", &both);
    let [file, other, total] = ["", "other", "total"].map(|name| {
        let definition = folder.at("a.py", name).definition;
        (name.to_string(), definition)
    });
    assert_eq!(gone(&folder), []);
    folder.save("a.py", OTHER);
    assert_eq!(gone(&folder), std::slice::from_ref(&total));
    folder.save("a.py", &both);
    assert_eq!(gone(&folder), []);
    // What has another name now is not deleted, though it was once.
    folder.save("a.py", &both.replace("total", "add_up"));
    assert_eq!(gone(&folder), []);
    folder.save("a.py", &both);
    // Another folder still has it.
    let mut second = Folder::of_view(dir.path(), ViewId([2; 16]));
    second.there_is("a.py", &both);
    second.save("a.py", &both);
    folder.save_all(&[("a.py", None)]);
    assert_eq!(gone(&second), []);
    let mut all = gone(&folder);
    all.sort();
    assert_eq!(all, [file, other, total]);
}

/// Each part that `definitions_in` names is there under that name, with that text, and
/// nothing else is.
#[test]
fn definitions_in_a_text_are_those_that_recording_it_makes() {
    let (_dir, mut folder) = folder();
    for (path, text) in [
        (
            "a.py",
            "class A:\n    def f(self): pass\n    def g(self): pass\n\ndef f(): pass\n",
        ),
        ("twice.py", "def f(): return 1\ndef f(): return 2\n"),
        ("empty.py", ""),
        ("broken.py", "def f(:\n"),
        ("note.txt", "def f(): pass\n"),
        (
            "odd.json",
            "{\"a\": 1, \"a\": 2, \"a#2\": 3, \"\": {\"\": 4}}",
        ),
    ] {
        let made = folder.save(path, text);
        let parts = definitions_in(testing::grammars(), path, text.as_bytes()).unwrap();
        assert_eq!(made.steps.len(), parts.len(), "{path}");
        assert_eq!(
            (parts[0].name.as_str(), parts[0].bytes.clone()),
            ("", 0..text.len())
        );
        for part in parts {
            let kept = folder.at(path, &part.name);
            assert!(made.steps.contains(&kept.id));
            assert_eq!(kept.notes[0].cut.kind, part.kind, "{path}:{}", part.name);
            assert_eq!(folder.text(&kept.step), text[part.bytes]);
        }
    }
}
