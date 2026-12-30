//! The formats of the record's file: how a new one is laid out, and how each older one is
//! carried over to the next.

/// The format this Leyline writes, from 1.
pub const FORMAT: u32 = CURRENT.number();

/// A layout, and the way to it from every one before.
#[derive(Clone, Copy)]
pub(crate) struct Formats {
    /// The statements that lay out a new file.
    pub(crate) schema: &'static str,
    /// The statements that carry a file of format 1 to 2, of 2 to 3, and so on. One is
    /// only ever added at the end: a file of any format must open for ever. The first that
    /// needs code makes this a list of functions; no file can tell the difference.
    pub(crate) migrations: &'static [&'static str],
}

impl Formats {
    pub(crate) const fn number(&self) -> u32 {
        self.migrations.len() as u32 + 1
    }
}

pub(crate) const CURRENT: Formats = Formats {
    schema: SCHEMA,
    migrations: &[TO_2],
};

/// Format 2 has the changes, and what the last one made of each file; it finds the steps at
/// a place, and the files that had a text. It has three causes more (`first seen`, `cut
/// anew` and `while uncut`), which a program that knows format 1 could not read.
pub(crate) const TO_2: &str = "
CREATE INDEX steps_by_place ON steps (path, name);
CREATE INDEX files_by_text ON steps (text) WHERE name = '';
CREATE TABLE changes (
    id BLOB NOT NULL PRIMARY KEY,
    said BLOB NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TRIGGER changes_are_put_once BEFORE INSERT ON changes
WHEN EXISTS (SELECT 1 FROM changes WHERE id = NEW.id)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER changes_are_kept BEFORE DELETE ON changes
BEGIN SELECT RAISE(ABORT, 'a change is kept for good'); END;
CREATE TRIGGER changes_do_not_change BEFORE UPDATE ON changes
BEGIN SELECT RAISE(ABORT, 'a change does not change'); END;
CREATE TABLE heads_of_1 AS SELECT * FROM heads;
DROP TABLE heads;
CREATE TABLE heads (
    view BLOB NOT NULL,
    path TEXT NOT NULL,
    file BLOB NOT NULL,
    steps BLOB NOT NULL,
    parsed INTEGER NOT NULL,
    rules BLOB NOT NULL,
    before BLOB,
    made BLOB NOT NULL,
    PRIMARY KEY (view, path)
) STRICT, WITHOUT ROWID;
INSERT INTO heads SELECT view, path, file, steps, parsed, rules, NULL, x'' FROM heads_of_1;
DROP TABLE heads_of_1;
";

/// - `texts`: `own` is a text's pieces one after another; `members` has, for each member,
///   where in `own` it goes (four bytes, the smallest first) and its id. Both are NULL once
///   the text is erased, and only then.
/// - `steps`: `text` is NULL when the definition is gone. `ord` grows, so a step is always
///   after its parents.
/// - `notes`: a row is its own key, so the same note is there once. `named` is what the
///   cause names, a commit or a step, or empty; `scores` is the bits of each score (eight
///   bytes, the smallest first).
/// - `changes`: `said` is BLAKE3 of all that was handed in with the id.
/// - `heads`: `steps` and `made` are ids one after another.
///
/// The triggers keep a slip of any program from deleting what is for good, or changing what
/// an id covers. An erase takes a text's bytes and leaves its row. `INSERT OR REPLACE` takes
/// the row that is there out without a trigger of its deletion: so an insert of an id that
/// is there does nothing (`…_put_once`), and one that names the number of a row that is
/// there is refused (`…_keep_their_number`). A program that drops a table is not stopped.
const SCHEMA: &str = "
CREATE TABLE texts (
    id BLOB NOT NULL PRIMARY KEY,
    own BLOB,
    members BLOB,
    erased_by BLOB,
    erased_at INTEGER,
    CHECK ((own IS NULL) = (erased_by IS NOT NULL)),
    CHECK ((own IS NULL) = (members IS NULL)),
    CHECK ((erased_by IS NULL) = (erased_at IS NULL))
) STRICT;
CREATE TABLE authors (
    id BLOB NOT NULL PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    email TEXT NOT NULL,
    agent TEXT NOT NULL,
    session TEXT NOT NULL
) STRICT;
CREATE TABLE steps (
    ord INTEGER PRIMARY KEY,
    id BLOB NOT NULL UNIQUE,
    definition BLOB NOT NULL,
    text BLOB,
    path TEXT NOT NULL,
    name TEXT NOT NULL
) STRICT;
CREATE INDEX steps_by_definition ON steps (definition, ord);
CREATE INDEX steps_by_place ON steps (path, name);
CREATE INDEX files_by_text ON steps (text) WHERE name = '';
CREATE TABLE step_parents (
    step BLOB NOT NULL,
    parent BLOB NOT NULL,
    link INTEGER NOT NULL,
    guessed INTEGER NOT NULL,
    PRIMARY KEY (step, parent)
) STRICT, WITHOUT ROWID;
CREATE TABLE notes (
    step BLOB NOT NULL,
    at_unix_ms INTEGER NOT NULL,
    author BLOB NOT NULL,
    cause TEXT NOT NULL,
    named BLOB NOT NULL,
    language TEXT NOT NULL,
    kind TEXT NOT NULL,
    rules BLOB NOT NULL,
    scores BLOB NOT NULL,
    PRIMARY KEY (step, at_unix_ms, author, cause, named, language, kind, rules, scores)
) STRICT, WITHOUT ROWID;
CREATE TABLE heads (
    view BLOB NOT NULL,
    path TEXT NOT NULL,
    file BLOB NOT NULL,
    steps BLOB NOT NULL,
    parsed INTEGER NOT NULL,
    rules BLOB NOT NULL,
    before BLOB,
    made BLOB NOT NULL,
    PRIMARY KEY (view, path)
) STRICT, WITHOUT ROWID;
CREATE TABLE changes (
    id BLOB NOT NULL PRIMARY KEY,
    said BLOB NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TRIGGER texts_are_put_once BEFORE INSERT ON texts
WHEN EXISTS (SELECT 1 FROM texts WHERE id = NEW.id)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER texts_keep_their_number BEFORE INSERT ON texts
WHEN EXISTS (SELECT 1 FROM texts WHERE rowid = NEW.rowid AND id IS NOT NEW.id)
BEGIN SELECT RAISE(ABORT, 'a text is kept for good'); END;
CREATE TRIGGER texts_are_kept BEFORE DELETE ON texts
BEGIN SELECT RAISE(ABORT, 'a text is kept for good'); END;
CREATE TRIGGER texts_are_only_erased BEFORE UPDATE ON texts
WHEN NEW.id IS NOT OLD.id OR NEW.rowid IS NOT OLD.rowid OR NEW.own IS NOT NULL
BEGIN SELECT RAISE(ABORT, 'a text does not change'); END;
CREATE TRIGGER authors_are_put_once BEFORE INSERT ON authors
WHEN EXISTS (SELECT 1 FROM authors WHERE id = NEW.id)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER authors_keep_their_number BEFORE INSERT ON authors
WHEN EXISTS (SELECT 1 FROM authors WHERE rowid = NEW.rowid AND id IS NOT NEW.id)
BEGIN SELECT RAISE(ABORT, 'an author is kept for good'); END;
CREATE TRIGGER authors_are_kept BEFORE DELETE ON authors
BEGIN SELECT RAISE(ABORT, 'an author is kept for good'); END;
CREATE TRIGGER authors_do_not_change BEFORE UPDATE ON authors
BEGIN SELECT RAISE(ABORT, 'an author does not change'); END;
CREATE TRIGGER steps_are_put_once BEFORE INSERT ON steps
WHEN EXISTS (SELECT 1 FROM steps WHERE id = NEW.id)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER steps_keep_their_number BEFORE INSERT ON steps
WHEN EXISTS (SELECT 1 FROM steps WHERE ord = NEW.ord AND id IS NOT NEW.id)
BEGIN SELECT RAISE(ABORT, 'a step is kept for good'); END;
CREATE TRIGGER steps_are_kept BEFORE DELETE ON steps
BEGIN SELECT RAISE(ABORT, 'a step is kept for good'); END;
CREATE TRIGGER steps_do_not_change BEFORE UPDATE ON steps
BEGIN SELECT RAISE(ABORT, 'a step does not change'); END;
CREATE TRIGGER parents_are_put_once BEFORE INSERT ON step_parents
WHEN EXISTS (SELECT 1 FROM step_parents WHERE step = NEW.step AND parent = NEW.parent)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER parents_are_kept BEFORE DELETE ON step_parents
BEGIN SELECT RAISE(ABORT, 'a step is kept for good'); END;
CREATE TRIGGER parents_do_not_change BEFORE UPDATE ON step_parents
BEGIN SELECT RAISE(ABORT, 'a step does not change'); END;
CREATE TRIGGER notes_are_kept BEFORE DELETE ON notes
BEGIN SELECT RAISE(ABORT, 'a note is kept for good'); END;
CREATE TRIGGER notes_do_not_change BEFORE UPDATE ON notes
BEGIN SELECT RAISE(ABORT, 'a note does not change'); END;
CREATE TRIGGER changes_are_put_once BEFORE INSERT ON changes
WHEN EXISTS (SELECT 1 FROM changes WHERE id = NEW.id)
BEGIN SELECT RAISE(IGNORE); END;
CREATE TRIGGER changes_are_kept BEFORE DELETE ON changes
BEGIN SELECT RAISE(ABORT, 'a change is kept for good'); END;
CREATE TRIGGER changes_do_not_change BEFORE UPDATE ON changes
BEGIN SELECT RAISE(ABORT, 'a change does not change'); END;
";
