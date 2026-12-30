//! Small files that are there whole or not at all, and the lock on the folder of records.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use sorcerer_leyline_platform::files::{create_new_private, sync_directory};
use sorcerer_leyline_store::adapters::sqlite::BUSY_TIMEOUT;

use crate::adapters::sqlite::be_there;
use crate::domain::ids::RecordId;
use crate::error::RecordError;

/// 16 bytes that nobody drew before.
pub(super) fn drawn() -> Result<[u8; 16], RecordError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(bytes)
}

/// `None` for a file that is not there, or that the user may not read, as another's may be in
/// a repository of several users.
pub(super) fn read_if_there(file: &Path) -> Result<Option<Vec<u8>>, RecordError> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) => match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::PermissionDenied => {
                Ok(None)
            }
            _ => Err(e.into()),
        },
    }
}

/// Puts `bytes` in `file`, in place of what it held, for the user alone and on the disk when
/// this returns. Who reads meanwhile, and who comes after a crash, finds the old bytes or the
/// new.
pub(super) fn replace(file: &Path, bytes: &[u8]) -> Result<(), RecordError> {
    let dir = directory_of(file)?;
    let unfinished = dir.join(format!("unfinished.{}", RecordId(drawn()?).to_hex()));
    let put = create_new_private(&unfinished).and_then(|mut new| {
        new.write_all(bytes)?;
        new.sync_all()?;
        drop(new);
        std::fs::rename(&unfinished, file)
    });
    if let Err(e) = put {
        let _ = std::fs::remove_file(&unfinished);
        return Err(e.into());
    }
    Ok(sync_directory(dir)?)
}

/// Puts a line after those that `file` holds, on the disk when this returns. Two programs can
/// do so at once.
pub(super) fn append_line(file: &Path, line: &str) -> std::io::Result<()> {
    let dir = directory_of(file)?;
    let mut open = OpenOptions::new().append(true).create(true).open(file)?;
    // A line that a crash cut off is ended first.
    let is_cut_off = std::fs::read(file)?.last().is_some_and(|&b| b != b'\n');
    let before = if is_cut_off { "\n" } else { "" };
    open.write_all(format!("{before}{line}\n").as_bytes())?;
    open.sync_all()?;
    sync_directory(dir)
}

/// The directory a file goes in, made if it is not there.
fn directory_of(file: &Path) -> std::io::Result<&Path> {
    let dir = file.parent().expect("a file is in a directory");
    std::fs::create_dir_all(dir)?;
    Ok(dir)
}

/// Held by the one program that says which project has which record. It is let go when it is
/// dropped, and by the system when the program dies.
pub(super) struct Lock {
    _file: File,
}

impl Lock {
    pub fn of(folder: &Path) -> Result<Lock, RecordError> {
        let path = folder.join("lock");
        be_there(create_new_private(&path).map(drop))?;
        let file = OpenOptions::new().write(true).open(&path)?;
        let deadline = Instant::now() + BUSY_TIMEOUT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Lock { _file: file }),
                Err(TryLockError::Error(e)) => return Err(e.into()),
                Err(TryLockError::WouldBlock) if Instant::now() > deadline => {
                    return Err(RecordError::InUse);
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }
}
