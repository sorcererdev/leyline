//! The record over its file: what is put is read back, and nothing takes it out.

mod common;

use std::path::Path;

use common::{cut, note, open, parents, person, place, put, put_noted, step};
use sorcerer_leyline_lang::{FileParts, Part, TextId, one_part};
use sorcerer_leyline_record::{
    Author, AuthorId, Body, Cause, Certainty, ChangeId, FORMAT, FileHeads, HeadsMove, HeldText,
    KeptChange, Link, Listing, Made, Moved, Note, NotedStep, Parent, Parents, Put, Record,
    RecordError, Score, SqliteRecord, Step, StepId, Stored, ViewId, export, import,
};

const SHOP: &[u8] =
    b"class Shop:\n    def ring(self): 1\n\n    def shut(self): 2  # late\n\ndef top(): pass\n";

fn bytes(record: &SqliteRecord, text: &TextId) -> Vec<u8> {
    match record.text(text).unwrap() {
        Stored::Bytes(bytes) => bytes,
        other => panic!("{other:?}"),
    }
}

fn saved(step: Step) -> NotedStep {
    NotedStep {
        step,
        note: note(1_000),
    }
}

/// Another program's look at the file.
fn raw(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("record.db")).unwrap()
}

#[test]
fn a_text_is_read_back_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    for source in [&b"anything \x00\xff at all"[..], b""] {
        let file = one_part(source);
        record.put_texts(&HeldText::of_file(&file)).unwrap();
        assert_eq!(bytes(&record, &file.parts[0].text), source);
    }
    let missing = TextId::of(b"never put");
    assert_eq!(record.text(&missing).unwrap(), Stored::Missing(missing));
}

#[test]
fn a_container_is_put_together_from_its_members() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let file = cut(SHOP);
    assert!(file.parts.len() > 3);
    record.put_texts(&HeldText::of_file(&file)).unwrap();
    for part in 0..file.parts.len() {
        assert_eq!(
            bytes(&record, &file.parts[part].text),
            sorcerer_leyline_lang::whole(&file, part)
        );
    }
    // The file holds its own bytes only.
    let held = record.held_text(&file.parts[0].text).unwrap().unwrap();
    let Body::Pieces { pieces, members } = held.body() else {
        panic!("{held:?}");
    };
    assert_eq!(members.len(), 2);
    assert_eq!(pieces.concat(), b"\n\n\n".to_vec());
}

/// The file has the id of the one definition in it, and must not hold itself.
#[test]
fn a_file_that_is_one_definition_is_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let source = b"class Shop:\n    def ring(self): 1";
    let file = cut(source);
    assert_eq!(file.parts[0].text, file.parts[1].text);
    let held = HeldText::of_file(&file);
    assert_eq!(held.len(), file.parts.len() - 1);
    record.put_texts(&held).unwrap();
    assert_eq!(bytes(&record, &file.parts[0].text), source);
}

/// A file kept whole while it did not parse, and later cut, is one text.
#[test]
fn a_text_put_in_two_cuts_is_one_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    record
        .put_texts(&HeldText::of_file(&one_part(SHOP)))
        .unwrap();
    record.put_texts(&HeldText::of_file(&cut(SHOP))).unwrap();
    for part in &cut(SHOP).parts {
        assert_eq!(TextId::of(&bytes(&record, &part.text)), part.text);
    }
}

#[test]
fn putting_twice_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = step("1", Parents::none());
    put(&mut record, "1", &first);
    let before = exported(&record);
    put(&mut record, "1", &first);
    assert_eq!(exported(&record), before);
}

#[test]
fn a_step_put_again_keeps_both_notes_the_earliest_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = step("1", Parents::none());
    put_noted(&mut record, "1", &first, note(9_000));
    let kept = put_noted(&mut record, "1", &first, note(5));
    assert_eq!(kept.notes, [note(5), note(9_000)]);
}

/// Bytes under an id that is not theirs would spoil the id for good.
#[test]
fn a_text_whose_bytes_do_not_give_its_id_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let id = TextId::of(b"right");
    let good = HeldText::of_file(&one_part(b"good"));
    let wrong = HeldText::of_file(&FileParts {
        parts: vec![Part {
            text: id,
            pieces: vec![b"wrong".to_vec()],
            members: Vec::new(),
        }],
    });
    assert!(matches!(
        record.put_texts(&[good, wrong].concat()),
        Err(RecordError::OtherBytes(refused)) if refused == id
    ));
    // Nothing of the write is there, and the right bytes still find the id free.
    assert_eq!(record.text_ids().unwrap(), []);
    record
        .put_texts(&HeldText::of_file(&one_part(b"right")))
        .unwrap();
    assert_eq!(bytes(&record, &id), b"right");
}

#[test]
fn a_text_without_its_members_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let held = HeldText::of_file(&cut(SHOP));
    let file = held.last().unwrap().clone();
    assert!(matches!(
        record.put_texts(std::slice::from_ref(&file)),
        Err(RecordError::NoText(_))
    ));
    assert_eq!(record.text(&file.id()).unwrap(), Stored::Missing(file.id()));
}

#[test]
fn a_step_without_its_text_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    record.put_authors(&[person("Ann")]).unwrap();
    let step = step("never put", Parents::none());
    assert!(matches!(
        record.put_steps(&[saved(step.clone())]),
        Err(RecordError::NoText(text)) if Some(text) == step.text
    ));
    assert_eq!(record.step(&step.id()).unwrap(), None);
}

#[test]
fn a_step_without_its_author_or_a_parent_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    put(&mut record, "1", &step("1", Parents::none()));
    let stranger = NotedStep {
        step: step("1", Parents::none()),
        note: Note {
            author: AuthorId([9; 32]),
            ..note(1_000)
        },
    };
    assert!(matches!(
        record.put_steps(&[stranger]),
        Err(RecordError::NoAuthor(_))
    ));
    let orphan = step("1", Parents::after(StepId([9; 32])));
    assert!(matches!(
        record.put_steps(&[saved(orphan)]),
        Err(RecordError::NoStep(StepId(id))) if id == [9; 32]
    ));
}

/// A write that is refused half way leaves nothing of itself.
#[test]
fn a_write_is_whole_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let first = put(&mut record, "1", &step("1", Parents::none()));
    let good = step("1", Parents::after(first.id));
    let bad = step("never put", Parents::after(good.id()));
    assert!(
        record
            .put_steps(&[saved(good.clone()), saved(bad)])
            .is_err()
    );
    assert_eq!(record.step(&good.id()).unwrap(), None);
}

#[test]
fn every_field_of_a_step_is_read_back() {
    use sorcerer_leyline_record::Person;
    use sorcerer_leyline_store::Oid;
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let agent = Author::Agent {
        name: "helper".to_string(),
        session: "s-1".to_string(),
        worked_for: Person {
            name: "Ann".to_string(),
            email: String::new(),
        },
    };
    record
        .put_authors(&[agent.clone(), Author::Unknown])
        .unwrap();
    assert_eq!(record.author(&agent.id()).unwrap(), Some(agent.clone()));
    assert_eq!(record.author(&AuthorId([9; 32])).unwrap(), None);
    let mut last = put(&mut record, "1", &step("1", Parents::none())).id;
    let causes = [
        Cause::Saved,
        Cause::ByAnAgent,
        Cause::FromTheDisk,
        Cause::InACommit(Oid(vec![4; 20])),
        Cause::PointedAt,
        Cause::BroughtBack(last),
    ];
    for (n, cause) in causes.into_iter().enumerate() {
        let guess = Parent {
            step: last,
            link: Link::Went,
            certainty: Certainty::Guessed,
        };
        let step = Step {
            place: place("a/ü b.py", ".:"),
            ..step("1", parents(&[guess]))
        };
        let note = Note {
            author: agent.id(),
            cause,
            scores: vec![Score::of(0.1 + n as f64 / 7.0).unwrap()],
            ..note(-(n as i64))
        };
        let kept = put_noted(&mut record, "1", &step, note.clone());
        assert_eq!((kept.step, kept.notes), (step, vec![note]));
        last = kept.id;
    }
}

#[test]
fn heads_move_only_from_where_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let (view, other) = (ViewId([1; 16]), ViewId([2; 16]));
    let first = put(&mut record, "1", &step("1", Parents::none())).id;
    let second = put(&mut record, "2", &step("2", Parents::after(first))).id;
    let at = |step| FileHeads {
        file: step,
        steps: vec![step, first],
        parsed: false,
        rules: [7; 32],
        before: None,
        made: Vec::new(),
    };
    assert_eq!(record.heads(&view, "shop.py").unwrap(), None);
    let mut move_it = |from: Option<&FileHeads>, to: Option<&FileHeads>| {
        record.move_heads(&view, "shop.py", from, to).unwrap()
    };
    assert_eq!(move_it(None, Some(&at(first))), Moved::Yes);
    // Someone who has not seen that move is told of it, and changes nothing.
    assert_eq!(move_it(None, Some(&at(second))), Moved::No(Some(at(first))));
    assert_eq!(move_it(Some(&at(first)), Some(&at(second))), Moved::Yes);
    assert_eq!(record.heads(&view, "shop.py").unwrap(), Some(at(second)));
    assert_eq!(record.heads(&other, "shop.py").unwrap(), None);
    assert!(matches!(
        record.move_heads(
            &view,
            "shop.py",
            Some(&at(second)),
            Some(&at(StepId([9; 32])))
        ),
        Err(RecordError::NoStep(_))
    ));
    assert_eq!(
        record
            .move_heads(&view, "shop.py", Some(&at(second)), None)
            .unwrap(),
        Moved::Yes
    );
    assert_eq!(record.heads(&view, "shop.py").unwrap(), None);
}

/// What is worked out from heads that moved meanwhile is not put, nor any part of it.
#[test]
fn a_change_from_other_heads_puts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let view = ViewId([1; 16]);
    let of = |id: u8, text: &str, from: Option<FileHeads>| {
        let step = step(text, Parents::none());
        let heads = FileHeads {
            file: step.id(),
            steps: vec![step.id()],
            parsed: true,
            rules: [0; 32],
            before: None,
            made: vec![step.id()],
        };
        let made = Made {
            change: kept_change(id, id),
            texts: HeldText::of_file(&one_part(text.as_bytes())),
            authors: vec![person("Ann")],
            steps: vec![saved(step)],
            heads: vec![HeadsMove {
                path: "shop.py".to_string(),
                from,
                to: Some(heads.clone()),
            }],
        };
        (made, heads)
    };
    let (first, heads) = of(1, "1", None);
    assert_eq!(record.put_change(&view, &first).unwrap(), Put::All);
    let before = exported(&record);
    let (late, _) = of(2, "2", None);
    assert_eq!(record.put_change(&view, &late).unwrap(), Put::HeadsHadMoved);
    assert_eq!(exported(&record), before);
    let (next, last) = of(2, "2", Some(heads));
    assert_eq!(record.put_change(&view, &next).unwrap(), Put::All);
    assert_eq!(record.heads(&view, "shop.py").unwrap(), Some(last));
    // Nor is one that is there already, and one that takes its id is refused.
    let before = exported(&record);
    let (known, _) = of(1, "3", None);
    assert_eq!(record.put_change(&view, &known).unwrap(), Put::Known);
    let other = Made {
        change: kept_change(1, 9),
        ..known
    };
    let refused = record.put_change(&view, &other);
    assert!(matches!(refused, Err(RecordError::OtherChange(id)) if id == ChangeId([1; 16])));
    assert_eq!(exported(&record), before);
    let place = place("shop.py", "ring");
    let newest = record.newest_at(&place, None).unwrap().unwrap();
    assert_eq!(newest.text, Some(TextId::of(b"2")));
    let of_1 = record.newest_at(&place, Some(&TextId::of(b"1"))).unwrap();
    assert_eq!(of_1.unwrap().step, step("1", Parents::none()).id());
}

/// A writer that waited in vain says that the record is in use, and has put nothing.
#[test]
fn a_record_that_stays_in_use_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let other = raw(dir.path());
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let refused = record.put_authors(&[person("Ann")]);
    assert!(matches!(refused, Err(RecordError::InUse)), "{refused:?}");
    other.execute_batch("COMMIT").unwrap();
    record.put_authors(&[person("Ann")]).unwrap();
}

#[test]
fn data_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let before = filled(&mut open(dir.path()));
    assert_eq!(exported(&open(dir.path())), before);
}

#[test]
fn no_program_can_take_a_text_or_a_step_out() {
    let dir = tempfile::tempdir().unwrap();
    let before = filled(&mut open(dir.path()));
    let raw = raw(dir.path());
    for statement in [
        "DELETE FROM texts",
        "UPDATE texts SET own = x'00'",
        "UPDATE texts SET id = x'00'",
        "DELETE FROM authors",
        "DELETE FROM steps",
        "UPDATE steps SET text = NULL",
        "UPDATE steps SET path = 'elsewhere.py'",
        "DELETE FROM step_parents",
        "UPDATE step_parents SET guessed = 1",
        "UPDATE authors SET name = 'Eve'",
        "DELETE FROM notes",
        "UPDATE notes SET at_unix_ms = 0",
    ] {
        let refused = raw.execute(statement, []).unwrap_err().to_string();
        assert!(
            refused.contains("kept for good") || refused.contains("does not change"),
            "{statement}: {refused}"
        );
    }
    drop(raw);
    assert_eq!(exported(&open(dir.path())), before);
}

/// `INSERT OR REPLACE` takes a row out without a trigger of its deletion, and so may an
/// insert that names the hidden number of a row.
#[test]
fn no_insert_can_take_the_place_of_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let before = filled(&mut open(dir.path()));
    let raw = raw(dir.path());
    let insert = |table: &str, columns: &str, values: &str| {
        for or in ["OR REPLACE ", "OR IGNORE ", ""] {
            let sql = format!("INSERT {or}INTO {table} ({columns}) SELECT {values} FROM {table}");
            // Refused, or done without an effect: what the record holds says which it may be.
            let _ = raw.execute(&sql, []);
            assert_eq!(exported(&open(dir.path())), before, "{sql}");
        }
    };
    let other = "randomblob(32)";
    insert("texts", "id, own, members", "id, x'32', x''");
    insert(
        "texts",
        "rowid, id, own, members",
        &format!("rowid, {other}, x'32', x''"),
    );
    let author = "kind, name, email, agent, session";
    insert(
        "authors",
        &format!("id, {author}"),
        "id, kind, 'Eve', '', '', ''",
    );
    insert(
        "authors",
        &format!("rowid, id, {author}"),
        &format!("rowid, {other}, kind, 'Eve', '', '', ''"),
    );
    let step = "id, definition, text, path, name";
    insert("steps", step, "id, definition, NULL, 'elsewhere', name");
    insert(
        "steps",
        &format!("ord, {step}"),
        &format!("ord, {other}, definition, NULL, 'elsewhere', name"),
    );
    insert(
        "step_parents",
        "step, parent, link, guessed",
        "step, parent, 2, 1",
    );
    let note = "step, at_unix_ms, author, cause, named, language, kind, rules, scores";
    insert("notes", note, note);
    insert("changes", "id, said", &format!("id, {other}"));
    for table in ["texts", "authors", "steps"] {
        let sql = format!("UPDATE OR REPLACE {table} SET rowid = 1");
        assert!(raw.execute(&sql, []).is_err(), "{sql}");
    }
    let upsert = "INSERT INTO steps (id, definition, path, name)
         SELECT id, definition, path, name FROM steps WHERE true
         ON CONFLICT (id) DO UPDATE SET name = 'other'";
    let _ = raw.execute(upsert, []);
    assert_eq!(exported(&open(dir.path())), before);
}

/// The erase is to come; the file has its columns, and reading knows them.
#[test]
fn an_erased_text_says_so_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let file = cut(SHOP);
    record.put_texts(&HeldText::of_file(&file)).unwrap();
    let method = file.parts[2].text;
    raw(dir.path())
        .execute(
            "UPDATE texts SET own = NULL, members = NULL, erased_by = ?1, erased_at = 5
             WHERE id = ?2",
            rusqlite::params![person("Ann").id().0, method.0],
        )
        .unwrap();
    for text in [method, file.parts[0].text] {
        let stored = record.text(&text).unwrap();
        assert!(
            matches!(&stored, Stored::Erased { text, erasure }
                if *text == method && erasure.at_unix_ms == 5),
            "{stored:?}"
        );
    }
    // Putting it again does not bring it back.
    record.put_texts(&HeldText::of_file(&file)).unwrap();
    assert!(matches!(record.text(&method), Ok(Stored::Erased { .. })));
    let written = exported(&record);
    let other = tempfile::tempdir().unwrap();
    let mut read = open(other.path());
    import(&mut read, &written[..]).unwrap();
    assert_eq!(exported(&read), written);
}

/// A byte that rots on the disk is an error, never an answer.
#[test]
fn a_text_or_a_step_that_lost_its_bytes_is_not_given() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let kept = put(&mut record, "1", &step("1", Parents::none()));
    raw(dir.path())
        .execute_batch(
            "DROP TRIGGER texts_are_only_erased; DROP TRIGGER steps_do_not_change;
             UPDATE texts SET own = x'32'; UPDATE steps SET name = 'other';",
        )
        .unwrap();
    assert!(matches!(
        record.text(&kept.step.text.unwrap()),
        Err(RecordError::Damaged(_))
    ));
    assert!(matches!(
        record.step(&kept.id),
        Err(RecordError::Damaged(_))
    ));
}

/// A small record with every kind of thing in it, and what it writes out.
fn filled(record: &mut SqliteRecord) -> Vec<u8> {
    record
        .put_authors(&[person("Ann"), person("Bob"), Author::Unknown])
        .unwrap();
    for file in [cut(SHOP), one_part(b"\xff\x00 not text")] {
        record.put_texts(&HeldText::of_file(&file)).unwrap();
    }
    let mut last = put(record, "0", &step("0", Parents::none())).id;
    for n in 1..20 {
        let text = format!("{n}");
        last = put(record, &text, &step(&text, Parents::after(last))).id;
    }
    let guess = Parent {
        step: last,
        link: Link::CameFrom,
        certainty: Certainty::Guessed,
    };
    let copy = Step {
        place: place("till.py", "ring"),
        ..step("1", parents(&[guess]))
    };
    let by_bob = Note {
        author: person("Bob").id(),
        cause: Cause::BroughtBack(step("0", Parents::none()).id()),
        scores: vec![Score::of(1.0 / 3.0).unwrap()],
        ..note(2_000)
    };
    put_noted(record, "1", &copy, by_bob.clone());
    put_noted(
        record,
        "1",
        &copy,
        Note {
            at_unix_ms: -1,
            ..by_bob.clone()
        },
    );
    for cause in [Cause::FirstSeen, Cause::CutAnew, Cause::WhileUncut] {
        let nobodys = Note {
            author: Author::Unknown.id(),
            cause,
            ..by_bob.clone()
        };
        put_noted(record, "1", &copy, nobodys);
    }
    let heads = FileHeads {
        file: last,
        steps: vec![last, copy.id()],
        parsed: true,
        rules: [7; 32],
        before: Some(TextId::of(b"1")),
        made: vec![copy.id()],
    };
    record.put_changes(&[kept_change(1, 1)]).unwrap();
    record
        .move_heads(&ViewId([1; 16]), "shop.py", None, Some(&heads))
        .unwrap();
    exported(record)
}

fn kept_change(id: u8, said: u8) -> KeptChange {
    KeptChange {
        id: ChangeId([id; 16]),
        said: [said; 32],
    }
}

fn exported(record: &SqliteRecord) -> Vec<u8> {
    let mut out = Vec::new();
    assert!(export(record, &mut out).unwrap().is_whole());
    out
}

#[test]
fn export_then_import_then_export_is_the_same_bytes() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let written = filled(&mut open(one.path()));
    let mut record = open(two.path());
    import(&mut record, &written[..]).unwrap();
    assert_eq!(exported(&record), written);
    // Again, into what is there already.
    import(&mut record, &written[..]).unwrap();
    assert_eq!(exported(&record), written);
    let kept = record.step(&step("0", Parents::none()).id()).unwrap();
    let steps = record.steps_of(&kept.unwrap().definition).unwrap();
    assert_eq!(steps.len(), 20);
    for (n, kept) in steps.iter().enumerate() {
        assert_eq!(kept.step.text, Some(TextId::of(n.to_string().as_bytes())));
    }
}

/// Two records of one step, noted apart: read into each other, both have both notes.
#[test]
fn import_adds_the_notes_that_are_not_there() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut first, mut second) = (open(one.path()), open(two.path()));
    let ring = step("1", Parents::none());
    put_noted(&mut first, "1", &ring, note(9_000));
    put_noted(&mut second, "1", &ring, note(5));
    let (of_first, of_second) = (exported(&first), exported(&second));
    import(&mut first, &of_second[..]).unwrap();
    import(&mut second, &of_first[..]).unwrap();
    let kept = first.step(&ring.id()).unwrap().unwrap();
    assert_eq!(kept.notes, [note(5), note(9_000)]);
    assert_eq!(exported(&first), exported(&second));
}

#[test]
fn import_beside_other_heads_puts_nothing() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let written = filled(&mut open(one.path()));
    let mut record = open(two.path());
    let other = put(&mut record, "other", &step("other", Parents::none())).id;
    let heads = FileHeads {
        file: other,
        steps: vec![other],
        parsed: true,
        rules: [7; 32],
        before: None,
        made: Vec::new(),
    };
    record
        .move_heads(&ViewId([1; 16]), "shop.py", None, Some(&heads))
        .unwrap();
    let before = exported(&record);
    assert!(matches!(
        import(&mut record, &written[..]),
        Err(RecordError::Lines(_))
    ));
    assert_eq!(exported(&record), before);
}

/// What is damaged is named, all else is written, and the lines say they are not the whole.
#[test]
fn a_damaged_record_is_written_out_but_for_what_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let whole = filled(&mut record);
    let kept = record.step_ids().unwrap()[3];
    let text = TextId::of(b"7");
    let raw = raw(dir.path());
    raw.execute_batch("DROP TRIGGER steps_do_not_change; DROP TRIGGER texts_are_only_erased")
        .unwrap();
    raw.execute("UPDATE steps SET name = 'other' WHERE id = ?1", [kept.0])
        .unwrap();
    raw.execute("UPDATE texts SET own = x'32' WHERE id = ?1", [text.0])
        .unwrap();
    let mut out = Vec::new();
    let done = export(&record, &mut out).unwrap();
    let named: Vec<&str> = done.damaged.iter().map(|d| d.what.as_str()).collect();
    let (text, step) = (text.to_hex(), kept.to_hex());
    assert_eq!(named, [format!("text {text}"), format!("step {step}")]);
    let lines = |out: &[u8]| String::from_utf8(out.to_vec()).unwrap();
    let (whole, out) = (lines(&whole), lines(&out));
    let lost = whole.lines().filter(|l| !out.lines().any(|o| o == *l));
    let lost: Vec<&str> = lost.collect();
    assert_eq!(lost.len(), 3, "{lost:?}");
    assert!(lost[0].contains(&format!("\"id\":\"{text}")));
    assert!(lost[1].contains(&format!("\"id\":\"{step}")));
    assert!(out.ends_with("{\"line\":\"end\",\"whole\":false}\n"));
    let other = tempfile::tempdir().unwrap();
    let refused = import(&mut open(other.path()), out.as_bytes()).unwrap_err();
    assert!(refused.to_string().contains(&text), "{refused}");
}

#[test]
fn a_written_record_that_was_changed_puts_nothing() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let written = String::from_utf8(filled(&mut open(one.path()))).unwrap();
    let mut record = open(two.path());
    let empty = exported(&record);
    let without = |what: &str| -> String {
        let at = written.lines().position(|l| l.contains(what)).unwrap();
        let kept = written.lines().enumerate().filter(|(n, _)| *n != at);
        kept.map(|(_, line)| format!("{line}\n")).collect()
    };
    let changed = [
        written.replace("# late", "# soon"),
        written.replace("Ann@example.com", "Eve@example.com"),
        written.replace("\"ring\"", "\"rung\""),
        written.replacen("leyline_record", "other_record", 1),
        written.replacen("\"lines\":1", "\"lines\":2", 1),
        // A member and a parent that are not there, and a line cut short.
        without("def top(): pass"),
        without("\"line\":\"step\""),
        written[..written.len() - 9].to_string(),
        String::new(),
        // The last line lost, which nothing else would tell.
        without("\"line\":\"end\""),
        without("\"line\":\"unknown_author\"") + "{\"line\":\"unknown_author\"}",
        without("Bob@example.com"),
    ];
    for (n, lines) in changed.iter().enumerate() {
        assert_ne!(*lines, written, "{n}");
        assert!(import(&mut record, lines.as_bytes()).is_err(), "{n}");
        assert_eq!(exported(&record), empty, "{n}");
    }
}

/// Every file of `dir`, by name, with its bytes.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| {
            let name = e.file_name().into_string().unwrap();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect();
    files.sort();
    files
}

#[test]
fn a_newer_format_is_refused_and_untouched() {
    let dir = tempfile::tempdir().unwrap();
    filled(&mut open(dir.path()));
    raw(dir.path())
        .pragma_update(None, "user_version", FORMAT + 1)
        .unwrap();
    let before = files(dir.path());
    assert_eq!(before.len(), 1);
    let refused = SqliteRecord::open(&dir.path().join("record.db"));
    assert!(matches!(
        refused,
        Err(RecordError::Newer { format, known: FORMAT, .. }) if format == FORMAT + 1
    ));
    assert!(files(dir.path()) == before);
}

#[test]
fn an_unknown_file_is_never_touched() {
    let another_program = |path: &Path| {
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch("CREATE TABLE theirs (a); INSERT INTO theirs VALUES (1);")
            .unwrap();
    };
    let words = |path: &Path| std::fs::write(path, "these are only words").unwrap();
    let the_store = |path: &Path| {
        sorcerer_leyline_store::SqliteStore::open(path, &[]).unwrap();
    };
    let makers: [&dyn Fn(&Path); 3] = [&another_program, &words, &the_store];
    for make in makers {
        let dir = tempfile::tempdir().unwrap();
        make(&dir.path().join("record.db"));
        let before = files(dir.path());
        assert!(matches!(
            SqliteRecord::open(&dir.path().join("record.db")),
            Err(RecordError::NotARecord(_))
        ));
        assert!(files(dir.path()) == before);
    }
}

/// What a process leaves that ended before it laid the file out is laid out by the next.
#[test]
fn an_empty_file_becomes_a_record() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("record.db"), "").unwrap();
    filled(&mut open(dir.path()));
    let dir = tempfile::tempdir().unwrap();
    raw(dir.path())
        .pragma_update(None, "journal_mode", "WAL")
        .unwrap();
    assert!(!files(dir.path())[0].1.is_empty());
    filled(&mut open(dir.path()));
}

/// Whoever copies the file of an open record without its log has all of it, and never an
/// empty record.
#[test]
fn a_copy_without_its_log_is_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let copied = |name: &str| {
        let copy = dir.path().join(name);
        std::fs::copy(dir.path().join("record.db"), &copy).unwrap();
        copy
    };
    // A new record says it is one before anything is put in it.
    let new = rusqlite::Connection::open(copied("new.db")).unwrap();
    let format: u32 = new
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(format, FORMAT);
    let before = filled(&mut record);
    let copy = SqliteRecord::open(&copied("copy.db")).unwrap();
    assert_eq!(exported(&copy), before);
}

/// A new file beside the log of a lost one would throw the log away.
#[test]
fn a_log_without_its_file_is_not_thrown_away() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("record.db-wal"), "writes").unwrap();
    let before = files(dir.path());
    assert!(matches!(
        SqliteRecord::open(&dir.path().join("record.db")),
        Err(RecordError::Damaged(_))
    ));
    assert!(files(dir.path()) == before);
}

/// A write goes to the log beside the file. The log is cut off at each point of a write:
/// each time the record opens, and holds all from before, and of the write all or nothing.
#[test]
fn a_write_cut_off_at_any_point_loses_nothing_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(dir.path());
    let before = filled(&mut record);
    let log = dir.path().join("record.db-wal");
    // Another reads all the while, so the write stays in the log; which is empty before.
    let reader = raw(dir.path());
    reader
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM steps;")
        .unwrap();
    let mut last = step("0", Parents::none()).id();
    let steps: Vec<NotedStep> = (0..40)
        .map(|n| {
            let next = Step {
                place: place(&format!("{n}.py"), "ring"),
                ..step("1", Parents::after(last))
            };
            last = next.id();
            saved(next)
        })
        .collect();
    record.put_steps(&steps).unwrap();
    let after = exported(&record);
    let main = std::fs::read(dir.path().join("record.db")).unwrap();
    let log = std::fs::read(&log).unwrap();
    assert!(log.len() > 4 * 4096, "{}", log.len());
    let cut = tempfile::tempdir().unwrap();
    let mut whole = 0;
    let points = (0..log.len())
        .step_by(509)
        .chain([log.len() - 1, log.len()]);
    for point in points {
        let dir = cut.path().join(point.to_string());
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("record.db"), &main).unwrap();
        std::fs::write(dir.join("record.db-wal"), &log[..point]).unwrap();
        let held = exported(&open(&dir));
        assert!(held == before || held == after, "cut at {point}");
        whole += usize::from(held == after);
    }
    assert_eq!(whole, 1, "only the uncut log holds the write");
}

/// The file of each format, kept as it was written then, opens for ever and gives what
/// was put in it. A new format adds a file here; none is ever made again or removed.
#[test]
fn every_old_format_still_opens() {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/formats");
    for format in 1..=FORMAT {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            kept.join(format!("record.format-{format}.db")),
            dir.path().join("record.db"),
        )
        .unwrap();
        let expected = std::fs::read(kept.join(format!("record.format-{format}.jsonl"))).unwrap();
        assert!(exported(&open(dir.path())) == expected, "format {format}");
    }
}

/// Writes the two files of the present format, once, when the format is new.
///
/// Run: `cargo test -p sorcerer-leyline-record --test record -- --ignored write_the_file_of_a_new_format`
#[test]
#[ignore = "writes under tests/formats, once for each format"]
fn write_the_file_of_a_new_format() {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/formats");
    let file = kept.join(format!("record.format-{FORMAT}.db"));
    assert!(!file.exists(), "a format's file is never made again");
    let dir = tempfile::tempdir().unwrap();
    let lines = filled(&mut open(dir.path()));
    std::fs::copy(dir.path().join("record.db"), file).unwrap();
    std::fs::write(kept.join(format!("record.format-{FORMAT}.jsonl")), lines).unwrap();
}

/// Whoever comes first lays the file out; nobody is told it is no record meanwhile.
#[test]
fn many_open_a_new_record_at_once() {
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|threads| {
            for n in 0..8 {
                let (dir, start) = (dir.path(), &start);
                threads.spawn(move || {
                    start.wait();
                    open(dir).put_authors(&[person(&n.to_string())]).unwrap();
                });
            }
        });
        assert_eq!(open(dir.path()).author_ids().unwrap().len(), 8);
    }
}
