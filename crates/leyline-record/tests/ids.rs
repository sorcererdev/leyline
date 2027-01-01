//! What each id is made of, case by case (`docs/design/2026-12-30-the-record-of-versions.md`,
//! "Tried on paper"). The ids are kept for good: the pinned ones must never change.

mod common;

use common::{note, open, parents, person, place, put, put_noted, step};
use sorcerer_leyline_record::{
    Author, Cause, Certainty, DefinitionId, Link, Note, NotedStep, Parent, Parents, Person, Record,
    RecordError, Score, Step, StepId, ViewId,
};
use sorcerer_leyline_store::Oid;

fn went(step: StepId) -> Parent {
    Parent {
        step,
        link: Link::Went,
        certainty: Certainty::Sure,
    }
}

/// A step with every field that is in the id, and each kind of parent.
fn full_step() -> Step {
    let parents = parents(&[
        went(StepId([1; 32])),
        Parent {
            step: StepId([2; 32]),
            link: Link::CameFrom,
            certainty: Certainty::Guessed,
        },
    ]);
    step("def ring(): pass", parents)
}

#[test]
fn a_step_id_is_pinned() {
    assert_eq!(
        full_step().id().to_hex(),
        "066691ef1f6aab68d3cb738b501854b3a0328cce8f15f174e533cc9e988f9dc4"
    );
    let gone = Step {
        text: None,
        parents: Parents::after(StepId([1; 32])),
        ..full_step()
    };
    assert_eq!(
        gone.id().to_hex(),
        "5e0be96382be4e74b9f561915f636b3b8afbc4f998ad46981338c03be8897ae7"
    );
}

#[test]
fn an_author_id_is_pinned() {
    assert_eq!(
        person("Ann").id().to_hex(),
        "4c4ae94798db367093634fd85c65d6e28836b8677c31732144e2066ac6fe3f07"
    );
    assert_eq!(
        agent("s-1").id().to_hex(),
        "bb490cbc9bf47cfd0afca4663c7beaef20e7b643b81ca5b5c1064726f0d1b583"
    );
    assert_eq!(
        Author::Unknown.id().to_hex(),
        "acd87f584c71b3c87fa8754beaefb07966b17b82101632c494b48883b2ad79ff"
    );
}

fn agent(session: &str) -> Author {
    Author::Agent {
        name: "helper".to_string(),
        session: session.to_string(),
        worked_for: Person {
            name: "Ann".to_string(),
            email: "Ann@example.com".to_string(),
        },
    }
}

#[test]
fn an_authors_id_tells_apart_all_it_is_made_of() {
    let named = |name: &str, email: &str| {
        Author::Person(Person {
            name: name.to_string(),
            email: email.to_string(),
        })
    };
    let ids = [
        named("Ann", "x@example.com").id(),
        named("Bob", "x@example.com").id(),
        named("Ann", "y@example.com").id(),
        // The same letters, divided in another place.
        named("Annx", "@example.com").id(),
        named("", "").id(),
        agent("s-1").id(),
        agent("s-2").id(),
        Author::Unknown.id(),
    ];
    let distinct: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(distinct.len(), ids.len());
}

#[test]
fn a_step_id_moves_with_each_thing_it_covers() {
    let base = full_step();
    let one_parent = |link, certainty| Step {
        parents: parents(&[Parent {
            step: StepId([1; 32]),
            link,
            certainty,
        }]),
        ..base.clone()
    };
    let steps = [
        base.clone(),
        step("def ring(): 1", base.parents.clone()),
        Step {
            text: None,
            ..base.clone()
        },
        Step {
            place: place("till.py", "ring"),
            ..base.clone()
        },
        Step {
            place: place("shop.py", "ring#2"),
            ..base.clone()
        },
        // The same letters, divided in another place.
        Step {
            place: place("shop.pyr", "ing"),
            ..base.clone()
        },
        Step {
            parents: Parents::none(),
            ..base.clone()
        },
        one_parent(Link::Went, Certainty::Sure),
        one_parent(Link::CameFrom, Certainty::Sure),
        // A guess cannot lose its mark.
        one_parent(Link::Went, Certainty::Guessed),
    ];
    let distinct: std::collections::BTreeSet<_> = steps.iter().map(Step::id).collect();
    assert_eq!(distinct.len(), steps.len());
}

#[test]
fn the_order_the_parents_are_given_in_does_not_matter() {
    let mut backwards = full_step().parents.as_slice().to_vec();
    backwards.reverse();
    let again = step("def ring(): pass", Parents::of(backwards).unwrap());
    assert_eq!(again.id(), full_step().id());
    let twice = [went(StepId([1; 32])), went(StepId([1; 32]))];
    assert_eq!(Parents::of(twice.to_vec()), None);
}

/// One machine noted its save, the other read the commit: one step, with a note of each.
#[test]
fn a_save_and_its_commit_are_one_step_on_two_records() {
    let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut here, mut there) = (open(here.path()), open(there.path()));
    let ring = step("def ring(): 1", Parents::none());
    let read = in_a_commit(person("Ann"));
    let first = put(&mut here, "def ring(): 1", &ring);
    let other = put_noted(&mut there, "def ring(): 1", &ring, read.clone());
    assert_eq!((first.id, first.definition), (other.id, other.definition));
    let both = put_noted(&mut here, "def ring(): 1", &ring, read.clone());
    assert_eq!(both.notes, [note(1_000), read]);
}

fn in_a_commit(by: Author) -> Note {
    Note {
        author: by.id(),
        cause: Cause::InACommit(Oid(vec![4; 20])),
        ..note(99_000)
    }
}

/// An agent wrote it, its person committed it, and the host squashed it under an address of
/// its own: one step, which says all three.
#[test]
fn an_agents_change_and_its_commits_are_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let host = Author::Person(Person {
        name: "Ann".to_string(),
        email: "1+ann@noreply.example.com".to_string(),
    });
    record.put_authors(&[agent("s-1"), host.clone()]).unwrap();
    let ring = step("1", Parents::none());
    let by_the_agent = Note {
        author: agent("s-1").id(),
        cause: Cause::ByAnAgent,
        ..note(5)
    };
    let mut kept = put_noted(&mut record, "1", &ring, by_the_agent);
    for by in [person("Ann"), host] {
        kept = put_noted(&mut record, "1", &ring, in_a_commit(by));
    }
    assert_eq!(kept.notes.len(), 3);
    assert_eq!(kept.notes[0].author, agent("s-1").id());
    assert_eq!(record.steps_of(&kept.definition).unwrap(), [kept]);
}

#[test]
fn a_definitions_id_is_its_first_steps() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = put(&mut record, "1", &step("1", Parents::none()));
    assert_eq!(first.definition, DefinitionId(first.id.0));
    let second = put(&mut record, "2", &step("2", Parents::after(first.id)));
    assert_eq!(second.definition, first.definition);
}

#[test]
fn two_first_steps_of_one_text_at_two_places_are_two_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let one = step("def new(): pass", Parents::none());
    let mut two = one.clone();
    two.place = place("till.py", "new");
    let one = put(&mut record, "def new(): pass", &one);
    let two = put(&mut record, "def new(): pass", &two);
    assert_ne!(one.definition, two.definition);
}

/// A file that is one definition and nothing else: one text, and still two definitions.
#[test]
fn a_member_and_a_container_of_one_text_are_two_definitions() {
    let member = step("def ring(): 1", Parents::none());
    let file = Step {
        place: place("shop.py", ""),
        ..member.clone()
    };
    assert_eq!(member.text, file.text);
    assert_ne!(member.id(), file.id());
}

#[test]
fn an_edit_undone_and_done_again_is_a_new_step_each_time() {
    let first = step("1", Parents::none());
    let done = step("2", Parents::after(first.id()));
    let undone = step("1", Parents::after(done.id()));
    let again = step("2", Parents::after(undone.id()));
    let steps = [&first, &done, &undone, &again];
    let distinct: std::collections::BTreeSet<_> = steps.iter().map(|s| s.id()).collect();
    assert_eq!(distinct.len(), 4);
}

#[test]
fn a_definition_that_is_gone_and_comes_back_is_the_same_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = put(&mut record, "1", &step("1", Parents::none()));
    let gone = Step {
        text: None,
        ..step("", Parents::after(first.id))
    };
    let gone = put(&mut record, "1", &gone);
    let back = put_noted(
        &mut record,
        "1",
        &step("1", Parents::after(gone.id)),
        Note {
            cause: Cause::BroughtBack(first.id),
            ..note(3_000)
        },
    );
    assert_eq!(back.definition, first.definition);
    let kept: Vec<StepId> = record
        .steps_of(&first.definition)
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(kept, [first.id, gone.id, back.id]);
    // An old step that is not there cannot be named.
    let unknown = NotedStep {
        step: back.step,
        note: Note {
            cause: Cause::BroughtBack(StepId([9; 32])),
            ..note(4_000)
        },
    };
    assert!(matches!(
        record.put_steps(&[unknown]),
        Err(RecordError::NoStep(_))
    ));
}

/// A text brought back is the step it would be if it were typed again.
#[test]
fn brought_back_is_told_and_is_not_in_the_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = put(&mut record, "1", &step("1", Parents::none()));
    let second = put(&mut record, "2", &step("2", Parents::after(first.id)));
    let again = step("1", Parents::after(second.id));
    let back = Note {
        cause: Cause::BroughtBack(first.id),
        ..note(3_000)
    };
    put_noted(&mut record, "1", &again, back.clone());
    let kept = put_noted(&mut record, "1", &again, note(4_000));
    assert_eq!(kept.notes, [back, note(4_000)]);
    assert_eq!(kept.definition, first.definition);
}

/// Two machines, no network, from one step: another text is another step.
#[test]
fn two_texts_from_one_step_are_two_steps() {
    let from = Parents::after(step("1", Parents::none()).id());
    assert_ne!(step("3", from.clone()).id(), step("2", from).id());
}

#[test]
fn two_people_who_write_the_same_made_one_step_with_two_notes() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let ring = step("1", Parents::none());
    let bobs = Note {
        author: person("Bob").id(),
        ..note(2_000)
    };
    put(&mut record, "1", &ring);
    let kept = put_noted(&mut record, "1", &ring, bobs.clone());
    assert_eq!(kept.notes, [note(1_000), bobs]);
}

/// The score is noted: two versions of the matcher may give two, and both are kept.
#[test]
fn a_guess_has_its_mark_in_the_id_and_its_score_in_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = put(&mut record, "1", &step("1", Parents::none()));
    let guess = Parent {
        certainty: Certainty::Guessed,
        ..went(first.id)
    };
    let guessed = step("2", parents(&[guess]));
    let scored = |score| Note {
        scores: vec![Score::of(score).unwrap()],
        ..note(1_000)
    };
    put_noted(&mut record, "2", &guessed, scored(0.5));
    let kept = put_noted(&mut record, "2", &guessed, scored(0.75));
    assert_eq!(kept.notes.len(), 2);
    for note in [note(1_000), scored(0.5)] {
        let sure = step("2", Parents::after(first.id));
        let step = if note.scores.is_empty() {
            &guessed
        } else {
            &sure
        };
        let noted = NotedStep {
            step: step.clone(),
            note,
        };
        assert!(matches!(
            record.put_steps(&[noted]),
            Err(RecordError::Scores(_))
        ));
    }
}

#[test]
fn a_step_that_joins_two_definitions_belongs_to_the_smaller() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let ann = put(&mut record, "1", &step("1", Parents::none()));
    let bob = put(&mut record, "2", &step("2", Parents::none()));
    let joined = step("3", parents(&[went(ann.id), went(bob.id)]));
    let joined = put(&mut record, "3", &joined);
    assert_eq!(joined.definition, ann.definition.min(bob.definition));
}

/// A copy names its source and is a definition of its own.
#[test]
fn a_copy_is_a_new_definition() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let source = put(&mut record, "1", &step("1", Parents::none()));
    let came_from = parents(&[Parent {
        step: source.id,
        link: Link::CameFrom,
        certainty: Certainty::Sure,
    }]);
    let copy = Step {
        place: place("till.py", "ring"),
        ..step("1", came_from)
    };
    let copy = put(&mut record, "1", &copy);
    assert_eq!(copy.definition, DefinitionId(copy.id.0));
}

#[test]
fn a_first_step_that_says_gone_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    record.put_authors(&[person("Ann")]).unwrap();
    let gone = Step {
        text: None,
        ..step("", Parents::none())
    };
    assert!(matches!(
        record.put_steps(&[NotedStep {
            step: gone,
            note: note(1)
        }]),
        Err(RecordError::GoneFromNothing)
    ));
}

#[test]
fn ids_are_read_back_from_hex() {
    let id = full_step().id();
    assert_eq!(StepId::from_hex(&id.to_hex()), Some(id));
    assert_eq!(StepId::from_hex("12"), None);
    let view = ViewId([0xab; 16]);
    assert_eq!(ViewId::from_hex(&view.to_hex()), Some(view));
    assert_eq!(ViewId::from_hex(&id.to_hex()), None);
}
