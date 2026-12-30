//! `SqliteRecord`, the record over SQLite: opening its file, laying out a new one and
//! carrying an older one over. The file is never deleted, and what is not a record of a
//! format known here is never written to.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};
use sorcerer_leyline_platform::files::{
    create_new_private, create_private_directory, sync_directory,
};
use sorcerer_leyline_store::StoreState;
use sorcerer_leyline_store::adapters::sqlite::{BUSY_TIMEOUT, enable_wal, probe};

use crate::domain::format::{CURRENT, Formats};
use crate::error::RecordError;

/// Stamped into every record (`PRAGMA application_id`, "LEYR").
const APPLICATION_ID: u32 = 0x4C45_5952;

pub struct SqliteRecord {
    pub(super) conn: Connection,
    path: PathBuf,
    formats: Formats,
}

/// What is at a path, looked at without changing it.
enum Found {
    /// Nothing, or a file that nothing was ever laid out in.
    Blank,
    Format(u32),
}

impl From<rusqlite::Error> for RecordError {
    fn from(e: rusqlite::Error) -> RecordError {
        match e {
            rusqlite::Error::InvalidColumnType(..)
            | rusqlite::Error::FromSqlConversionFailure(..)
            | rusqlite::Error::Utf8Error(..)
            | rusqlite::Error::IntegralValueOutOfRange(..) => RecordError::Damaged(e.to_string()),
            rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::DatabaseCorrupt => {
                RecordError::Damaged(e.to_string())
            }
            rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::DatabaseBusy => {
                RecordError::InUse
            }
            _ => RecordError::Sqlite(e.to_string()),
        }
    }
}

impl SqliteRecord {
    /// Opens the record at `path`, or lays out a new one there, with its directory. What it
    /// makes is for the user alone, as a record holds private code.
    ///
    /// A record of an older format is first copied beside itself, as
    /// `record.format-1.db` for one of format 1, and then carried over in one transaction.
    /// One of a newer format, and a file that is no record, are refused and not touched.
    pub fn open(path: &Path) -> Result<SqliteRecord, RecordError> {
        SqliteRecord::open_with(path, CURRENT)
    }

    fn open_with(path: &Path, formats: Formats) -> Result<SqliteRecord, RecordError> {
        make_directory(directory_of(path))?;
        let found = look(path)?;
        if let Found::Format(format) = found {
            refuse_newer(path, format, formats)?;
        } else {
            // SQLite would make it for all to read. What it puts beside a database gets the
            // rights of that.
            be_there(create_new_private(path).map(drop))?;
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        enable_wal(&conn)?;
        keep_every_write(&conn)?;
        // Immediate: of two processes that open at once, the second waits here and then
        // finds the work done.
        let tx = Transaction::new(&mut conn, TransactionBehavior::Immediate)?;
        if tables(&tx)? == 0 {
            tx.execute_batch(formats.schema)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", formats.number())?;
        } else {
            carry_over(&tx, path, formats)?;
        }
        tx.commit()?;
        if let Found::Blank = found {
            put_the_layout_in_the_file(&conn)?;
            sync_directory(directory_of(path))?;
        }
        Ok(SqliteRecord {
            conn,
            path: path.to_path_buf(),
            formats,
        })
    }

    /// Does `work` in a transaction that no other writer can get between: when this returns,
    /// all of it is on the disk or none of it is done. A newer Leyline may have carried the
    /// record to its format while this one had it open: then nothing is written any more.
    pub(super) fn write<T>(
        &mut self,
        work: impl FnOnce(&Transaction) -> Result<T, RecordError>,
    ) -> Result<T, RecordError> {
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        refuse_newer(&self.path, format_of(&tx)?, self.formats)?;
        let done = work(&tx)?;
        tx.commit()?;
        carry_the_log_over(&self.conn);
        Ok(done)
    }
}

/// Copies what the log holds into the file, so that after a write the file alone is whole:
/// one that lost its log, or a copy taken without it, lacks nothing. The write is safe in
/// the log already, so that this fails (another process reads, the disk is full) is no
/// failure of the write: the next one carries both over.
fn carry_the_log_over(conn: &Connection) {
    let _ = conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
}

/// Has the layout of a new record in the file itself before anything is put in it. So a
/// blank file never is a record that lost its log, and may be laid out.
///
/// SQLite says at once that it is busy when another connection does the same, so retry.
fn put_the_layout_in_the_file(conn: &Connection) -> Result<(), RecordError> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    while conn.query_row("PRAGMA wal_checkpoint(FULL)", [], |r| r.get(0))? {
        if Instant::now() > deadline {
            return Err(RecordError::InUse);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// The directory a file is in: the current one for a bare name.
fn directory_of(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Makes `dir` and those above it that are not there, for the user alone, each with its name
/// on the disk.
pub(in crate::adapters) fn make_directory(dir: &Path) -> Result<(), RecordError> {
    if dir.is_dir() {
        return Ok(());
    }
    make_directory(directory_of(dir))?;
    be_there(create_private_directory(dir))?;
    Ok(sync_directory(directory_of(dir))?)
}

/// That another program made it first is as good.
pub(in crate::adapters) fn be_there(made: std::io::Result<()>) -> std::io::Result<()> {
    match made {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

/// A write is on the disk when its transaction ends, also when the power fails then. The
/// two `fullfsync` settings do on macOS what the first does elsewhere.
fn keep_every_write(conn: &Connection) -> Result<(), RecordError> {
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "fullfsync", true)?;
    conn.pragma_update(None, "checkpoint_fullfsync", true)?;
    Ok(())
}

fn look(path: &Path) -> Result<Found, RecordError> {
    match probe(path, APPLICATION_ID) {
        StoreState::Absent | StoreState::Schema(0) => refuse_a_lost_file(path),
        StoreState::Schema(format) => Ok(Found::Format(format)),
        // A process that ended before it laid the file out leaves one with no table.
        StoreState::Foreign if is_blank(path) => Ok(Found::Blank),
        // Another process may have laid it out between the two looks: a third says so.
        StoreState::Foreign => match probe(path, APPLICATION_ID) {
            StoreState::Schema(format) if format > 0 => Ok(Found::Format(format)),
            _ => Err(RecordError::NotARecord(path.display().to_string())),
        },
    }
}

/// A log without its file holds writes that SQLite would throw away with a new file.
fn refuse_a_lost_file(path: &Path) -> Result<Found, RecordError> {
    let log = beside(path, "-wal");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 0) {
        return Err(RecordError::Damaged(format!(
            "{} is there and the file it belongs to is not",
            log.display()
        )));
    }
    Ok(Found::Blank)
}

/// Whether the file is a database in which nothing was ever made, by any program. It is
/// opened only when its log holds something: to open it can leave files beside it.
fn is_blank(path: &Path) -> bool {
    let logged = std::fs::metadata(beside(path, "-wal")).is_ok_and(|m| m.len() > 0);
    has_a_blank_header(path).unwrap_or(false) && (!logged || holds_nothing(path).unwrap_or(false))
}

/// Whether SQLite's header says that no table was ever made in the file (the number that
/// grows with each change of the tables is 0), and that no program has marked it.
fn has_a_blank_header(path: &Path) -> std::io::Result<bool> {
    const CHANGES_OF_TABLES: usize = 40;
    const USER_VERSION: usize = 60;
    const APPLICATION: usize = 68;
    let mut header = [0u8; 100];
    std::fs::File::open(path)?.read_exact(&mut header)?;
    let is_zero = |at: usize| header[at..at + 4] == [0; 4];
    Ok(&header[..16] == b"SQLite format 3\0"
        && is_zero(CHANGES_OF_TABLES)
        && is_zero(USER_VERSION)
        && is_zero(APPLICATION))
}

/// As [`has_a_blank_header`], read through the log.
fn holds_nothing(path: &Path) -> rusqlite::Result<bool> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let id: u32 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    Ok(tables(&conn)? == 0 && id == 0 && format_of(&conn)? == 0)
}

fn format_of(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

fn refuse_newer(path: &Path, format: u32, formats: Formats) -> Result<(), RecordError> {
    if format <= formats.number() {
        return Ok(());
    }
    Err(RecordError::Newer {
        file: path.display().to_string(),
        format,
        known: formats.number(),
    })
}

/// Carries the record from the format it has now to the newest, its file copied first.
fn carry_over(tx: &Transaction, path: &Path, formats: Formats) -> Result<(), RecordError> {
    let format = format_of(tx)?;
    refuse_newer(path, format, formats)?;
    if format == formats.number() {
        return Ok(());
    }
    let Some(steps) = (format as usize)
        .checked_sub(1)
        .and_then(|done| formats.migrations.get(done..))
    else {
        return Err(RecordError::Damaged("its format is 0".to_string()));
    };
    copy_beside(path, format)?;
    for step in steps {
        tx.execute_batch(step)?;
    }
    tx.pragma_update(None, "user_version", formats.number())?;
    Ok(())
}

/// Copies the record as it was last committed to a file beside it that is not there yet.
/// The caller holds the write lock, so nothing is written meanwhile. The copy gets its
/// name when it is whole and on the disk.
fn copy_beside(path: &Path, format: u32) -> Result<(), RecordError> {
    let copy = (1..)
        .map(|n| match n {
            1 => path.with_extension(format!("format-{format}.db")),
            n => path.with_extension(format!("format-{format}-{n}.db")),
        })
        .find(|copy| !copy.exists())
        .expect("a name that is free");
    let unfinished = beside(&copy, ".unfinished");
    match std::fs::remove_file(&unfinished) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    // SQLite fills an empty file that is there, and leaves it the user's alone.
    create_new_private(&unfinished)?;
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let name = unfinished
        .to_str()
        .ok_or_else(|| std::io::Error::other(format!("{} is not UTF-8", unfinished.display())))?;
    conn.execute("VACUUM INTO ?1", [name])?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&unfinished)?
        .sync_all()?;
    std::fs::rename(&unfinished, &copy)?;
    // Before the caller changes the record: no power cut may leave it changed and the copy
    // without its name.
    Ok(sync_directory(directory_of(&copy))?)
}

fn tables(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
}

/// `path` with `suffix` after its whole name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::author::Author;
    use crate::domain::format::TO_2;
    use crate::domain::text::HeldText;
    use crate::ports::listing::Listing;
    use crate::ports::record::Record;
    use sorcerer_leyline_lang::domain::parts::one_part;

    /// The format after this one, which never was: every author gets a column more.
    const NEXT: Formats = Formats {
        schema: CURRENT.schema,
        migrations: &[
            TO_2,
            "ALTER TABLE authors ADD COLUMN note TEXT NOT NULL DEFAULT 'carried';",
        ],
    };
    const BROKEN: Formats = Formats {
        schema: CURRENT.schema,
        migrations: &[
            TO_2,
            "ALTER TABLE authors ADD COLUMN note TEXT; SELECT no_such_thing;",
        ],
    };

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn a_record(path: &Path) {
        let mut record = SqliteRecord::open(path).unwrap();
        record.put_authors(&[Author::Unknown]).unwrap();
    }

    fn holds_the_author(path: &Path, formats: Formats) -> bool {
        let record = SqliteRecord::open_with(path, formats).unwrap();
        record.author(&Author::Unknown.id()).unwrap() == Some(Author::Unknown)
    }

    #[test]
    fn a_migration_leaves_the_old_file_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.db");
        a_record(&path);
        let carried = SqliteRecord::open_with(&path, NEXT).unwrap();
        let note: String = carried
            .conn
            .query_row("SELECT note FROM authors", [], |r| r.get(0))
            .unwrap();
        assert_eq!(note, "carried");
        drop(carried);
        assert_eq!(names(dir.path()), ["record.db", "record.format-2.db"]);
        assert!(holds_the_author(&path, NEXT));
        // The copy is a whole record of the old format.
        assert!(holds_the_author(
            &dir.path().join("record.format-2.db"),
            CURRENT
        ));
        // The older program refuses what was carried over.
        assert!(matches!(
            SqliteRecord::open(&path),
            Err(RecordError::Newer {
                format: 3,
                known: 2,
                ..
            })
        ));
    }

    #[test]
    fn a_program_left_open_writes_no_more_once_the_format_is_another() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.db");
        a_record(&path);
        let mut left_open = SqliteRecord::open(&path).unwrap();
        drop(SqliteRecord::open_with(&path, NEXT).unwrap());
        let written = left_open.put_texts(&HeldText::of_file(&one_part(b"late")));
        assert!(matches!(
            written,
            Err(RecordError::Newer {
                format: 3,
                known: 2,
                ..
            })
        ));
        assert_eq!(left_open.text_ids().unwrap(), []);
    }

    /// A new file and one carried over from format 1 have the same tables, so that no
    /// migration lacks what the layout has.
    #[test]
    fn a_record_carried_over_is_laid_out_as_a_new_one() {
        let laid_out = |path: &Path| -> Vec<String> {
            let record = SqliteRecord::open(path).unwrap();
            let sql = "SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name";
            let mut query = record.conn.prepare(sql).unwrap();
            let rows = query.query_map([], |r| r.get(0)).unwrap();
            rows.collect::<Result<_, _>>().unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.db");
        let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/formats/record.format-1.db");
        std::fs::copy(kept, &old).unwrap();
        assert_eq!(laid_out(&old), laid_out(&dir.path().join("new.db")));
    }

    #[test]
    fn an_earlier_copy_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.db");
        a_record(&path);
        std::fs::write(dir.path().join("record.format-2.db"), "an earlier copy").unwrap();
        SqliteRecord::open_with(&path, NEXT).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("record.format-2.db")).unwrap(),
            b"an earlier copy"
        );
        assert!(holds_the_author(
            &dir.path().join("record.format-2-2.db"),
            CURRENT
        ));
    }

    #[test]
    fn a_migration_that_fails_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.db");
        a_record(&path);
        assert!(SqliteRecord::open_with(&path, BROKEN).is_err());
        assert!(holds_the_author(&path, CURRENT));
        assert!(holds_the_author(&path, NEXT));
    }

    /// SQLite's own limit of pages stands for a disk that is full at each point of a write
    /// in turn. The write is refused whole, and is done once there is room.
    #[test]
    fn a_full_disk_takes_a_write_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.db");
        a_record(&path);
        let mut record = SqliteRecord::open(&path).unwrap();
        let pragma = |record: &SqliteRecord, sql: &str| -> i64 {
            record.conn.query_row(sql, [], |r| r.get(0)).unwrap()
        };
        let pages = pragma(&record, "PRAGMA page_count");
        let texts: Vec<HeldText> = (0..10u8)
            .flat_map(|n| HeldText::of_file(&one_part(&[n; 9_000])))
            .collect();
        let mut refused = 0;
        for limit in pages.. {
            let set = pragma(&record, &format!("PRAGMA max_page_count = {limit}"));
            assert_eq!(set, limit);
            match record.put_texts(&texts) {
                Ok(()) => break,
                Err(e) => assert!(e.to_string().contains("full"), "{e}"),
            }
            refused += 1;
            assert_eq!(record.text_ids().unwrap(), []);
            assert!(record.author(&Author::Unknown.id()).unwrap().is_some());
        }
        assert!(refused > 10, "refused {refused} times");
        drop(record);
        let record = SqliteRecord::open(&path).unwrap();
        assert_eq!(record.text_ids().unwrap().len(), 10);
    }
}
