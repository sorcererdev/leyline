//! What the dependency file holds for a key (indexer-failures design, 6.2 and 6.6): the
//! entry of a run that gave an index, and the failure of one that did not.
//!
//! Both are versioned by their first byte. A number is a LEB128 varint; a string is its
//! length in bytes as a number, then its UTF-8 bytes.
//!
//! An entry: the byte 2; the number of files not covered; for each, its path and its why,
//! two strings, in the order recorded; then the bytes of [`Positions::encode`], to the
//! end. The byte was 1 before the positions held definitions and implementations.
//!
//! A failure: the byte 1; the byte of its kind (1 the indexer failed, 2 it took longer
//! than its budget, 3 it named a sixth file, 4 it named what is not a file of the
//! export); the budget of the call in milliseconds, a number; its reason as
//! [`Unavailable::reason`] gives it, a string; the number of files it names, then each,
//! a string. Nothing after.

use std::time::Duration;

use super::positions::Positions;
use super::tree::NotCovered;
use super::unavailable::Unavailable;

/// The first byte of an entry.
const ENTRY: u8 = 2;
/// The first byte of a failure.
const FAILURE: u8 = 1;

/// What is stored for a tree whose run gave an index: the files not covered, then what
/// the index says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) not_covered: Vec<NotCovered>,
    pub(crate) positions: Positions,
}

impl Entry {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = vec![ENTRY];
        put(&mut out, self.not_covered.len() as u64);
        for file in &self.not_covered {
            put_str(&mut out, &file.path);
            put_str(&mut out, &file.why);
        }
        out.extend_from_slice(&self.positions.encode());
        out
    }

    /// Reads what [`Entry::encode`] wrote; the error says what is wrong, and where.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Entry, String> {
        let mut r = Reader { bytes, at: 0 };
        let version = r.byte()?;
        if version != ENTRY {
            return Err(format!("an entry of encoding {version}, not {ENTRY}"));
        }
        let mut not_covered = Vec::new();
        for _ in 0..r.count()? {
            not_covered.push(NotCovered {
                path: r.string()?,
                why: r.string()?,
            });
        }
        let positions = Positions::decode(&bytes[r.at..]).map_err(|e| e.to_string())?;
        Ok(Entry {
            not_covered,
            positions,
        })
    }
}

/// Which failure is remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Failed = 1,
    OverBudget = 2,
    MoreThanFive = 3,
    Outside = 4,
}

/// A failed run, as remembered for its key: its kind, its reason, the budget of the call
/// and the files it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Remembered {
    kind: Kind,
    reason: String,
    budget: Duration,
    files: Vec<String>,
}

impl Remembered {
    /// What is remembered of a run that failed with `why` under `budget`; none for what
    /// is not remembered (the engine's own failures and the store's).
    pub(crate) fn of(why: &Unavailable, budget: Duration) -> Option<Remembered> {
        let (kind, files) = match why {
            Unavailable::Failed { .. } => (Kind::Failed, Vec::new()),
            Unavailable::OverBudget { .. } => (Kind::OverBudget, Vec::new()),
            Unavailable::CannotAnalyse { files, outside, .. } => {
                let kind = if *outside {
                    Kind::Outside
                } else {
                    Kind::MoreThanFive
                };
                (kind, files.clone())
            }
            _ => return None,
        };
        Some(Remembered {
            kind,
            reason: why.reason(),
            budget,
            files,
        })
    }

    /// Whether it stands for a call under `budget`: always, but for a run over its
    /// budget when `budget` is larger.
    pub(crate) fn applies(&self, budget: Duration) -> bool {
        self.kind != Kind::OverBudget || budget <= self.budget
    }

    /// The half unavailable for it, for the indexer named `indexer`.
    pub(crate) fn unavailable(&self, indexer: &str) -> Unavailable {
        let reason = self.reason.as_str();
        let detail = reason
            .strip_prefix(&format!("{indexer} failed: "))
            .or_else(|| reason.strip_prefix(&format!("{indexer} ")))
            .unwrap_or(reason);
        let detail = if detail.starts_with("could not analyse") {
            format!("it {detail}")
        } else {
            detail.to_string()
        };
        Unavailable::Remembered {
            indexer: indexer.to_string(),
            detail,
            over_budget: (self.kind == Kind::OverBudget).then_some(self.budget.as_secs()),
            files: self.files.clone(),
        }
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = vec![FAILURE, self.kind as u8];
        put(
            &mut out,
            u64::try_from(self.budget.as_millis()).unwrap_or(u64::MAX),
        );
        put_str(&mut out, &self.reason);
        put(&mut out, self.files.len() as u64);
        for file in &self.files {
            put_str(&mut out, file);
        }
        out
    }

    /// Reads what [`Remembered::encode`] wrote; the error says what is wrong, and where.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Remembered, String> {
        let mut r = Reader { bytes, at: 0 };
        let version = r.byte()?;
        if version != FAILURE {
            return Err(format!("a failure of encoding {version}, not {FAILURE}"));
        }
        let kind = match r.byte()? {
            1 => Kind::Failed,
            2 => Kind::OverBudget,
            3 => Kind::MoreThanFive,
            4 => Kind::Outside,
            other => return Err(r.error(&format!("no kind of failure {other}"))),
        };
        let budget = Duration::from_millis(r.varint()?);
        let reason = r.string()?;
        let mut files = Vec::new();
        for _ in 0..r.count()? {
            files.push(r.string()?);
        }
        if r.at != bytes.len() {
            return Err(r.error("bytes after the end"));
        }
        Ok(Remembered {
            kind,
            reason,
            budget,
            files,
        })
    }
}

/// Appends `n` as a LEB128 varint.
fn put(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

struct Reader<'b> {
    bytes: &'b [u8],
    at: usize,
}

impl Reader<'_> {
    fn error(&self, what: &str) -> String {
        format!("at byte {}: {what}", self.at)
    }

    fn byte(&mut self) -> Result<u8, String> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| self.error("cut short"))?;
        self.at += 1;
        Ok(b)
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(self.error("a number too long"))
    }

    /// A count of items each at least one byte long, so no more than the bytes left.
    fn count(&mut self) -> Result<usize, String> {
        let n = self.varint()?;
        match usize::try_from(n) {
            Ok(n) if n <= self.bytes.len() - self.at => Ok(n),
            _ => Err(self.error("a count past the end")),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        let n = self.count()?;
        let bytes = &self.bytes[self.at..self.at + n];
        self.at += n;
        String::from_utf8(bytes.to_vec()).map_err(|_| self.error("a string not UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Entry {
        Entry {
            not_covered: vec![NotCovered {
                path: "a.py".to_string(),
                why: "no".to_string(),
            }],
            positions: Positions {
                files: Vec::new(),
                off_leaf: 300,
                definitions: Vec::new(),
                implements: Vec::new(),
            },
        }
    }

    fn remembered() -> Remembered {
        Remembered {
            kind: Kind::MoreThanFive,
            reason: "it could not".to_string(),
            budget: Duration::from_secs(600),
            files: vec!["a.py".to_string(), "b.py".to_string()],
        }
    }

    #[test]
    fn both_read_what_they_wrote() {
        assert_eq!(Entry::decode(&entry().encode()), Ok(entry()));
        assert_eq!(Remembered::decode(&remembered().encode()), Ok(remembered()));
    }

    /// An entry with definitions and implementations reads back as it was written.
    #[test]
    fn an_entry_reads_what_it_wrote() {
        use crate::{FilePositions, Implements, NameAt, Place, What};
        let place = |path: &str, range| Place {
            path: path.to_string(),
            range,
        };
        let mut full = entry();
        full.positions.definitions = vec![FilePositions {
            path: "a.py".to_string(),
            names: vec![
                NameAt {
                    range: 4..9,
                    what: What::Defined(vec![place("a.py", 4..9)]),
                },
                NameAt {
                    range: 12..13,
                    what: What::Local(2),
                },
            ],
        }];
        full.positions.implements = vec![
            Implements {
                from: vec![place("a.py", 4..9), place("b.py", 0..5)],
                to: What::Defined(vec![place("a.py", 30..33)]),
            },
            Implements {
                from: vec![place("b.py", 7..9)],
                to: What::Outside("builtins BaseException#with_traceback().".to_string()),
            },
        ];
        let bytes = full.encode();
        assert_eq!(Entry::decode(&bytes), Ok(full));
        for end in 0..bytes.len() {
            assert!(Entry::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
        // An entry of the encoding before this one is not read.
        assert!(Entry::decode(&[1, 0, 2, 0, 0, 0]).is_err());
    }

    /// What the store holds for a key is an entry; the positions in it are read with
    /// `stored_positions`, and the bare positions are not an entry.
    #[test]
    fn stored_positions_reads_an_entry() {
        use crate::testing::stored_positions;
        use crate::{FilePositions, NameAt, What};
        let positions = Positions {
            files: vec![FilePositions {
                path: "a.py".to_string(),
                names: vec![NameAt {
                    range: 4..9,
                    what: What::Defined(vec![]),
                }],
            }],
            off_leaf: 3,
            definitions: Vec::new(),
            implements: Vec::new(),
        };
        let entry = Entry {
            not_covered: vec![
                NotCovered {
                    path: "b.py".to_string(),
                    why: "no".to_string(),
                },
                NotCovered {
                    path: "c.py".to_string(),
                    why: "none".to_string(),
                },
            ],
            positions: positions.clone(),
        };
        assert_eq!(stored_positions(&entry.encode()), Ok(positions.clone()));
        assert!(stored_positions(&positions.encode()).is_err());
    }

    /// Cut anywhere short, neither reads anything nor panics.
    #[test]
    fn input_cut_short_is_an_error() {
        let bytes = entry().encode();
        for end in 0..bytes.len() {
            assert!(Entry::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
        let bytes = remembered().encode();
        for end in 0..bytes.len() {
            assert!(Remembered::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
    }

    /// A count or a length far past the end is an error, not an allocation or a panic.
    #[test]
    fn a_huge_count_is_an_error() {
        let mut huge = Vec::new();
        put(&mut huge, u64::MAX);
        let mut entry = vec![ENTRY];
        entry.extend_from_slice(&huge);
        assert!(Entry::decode(&entry).is_err());
        let mut path = vec![ENTRY, 1];
        path.extend_from_slice(&huge);
        assert!(Entry::decode(&path).is_err());
        let mut reason = vec![FAILURE, Kind::Failed as u8, 0];
        reason.extend_from_slice(&huge);
        assert!(Remembered::decode(&reason).is_err());
        let mut files = vec![FAILURE, Kind::Failed as u8, 0, 0];
        files.extend_from_slice(&huge);
        assert!(Remembered::decode(&files).is_err());
        // A number longer than any u64.
        assert!(
            Remembered::decode(&[
                FAILURE, 1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff
            ])
            .is_err()
        );
    }
}
