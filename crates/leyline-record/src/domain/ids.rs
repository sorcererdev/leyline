//! The ids of the record, and the one way each is worked out from content.
//!
//! They are written into records that are kept for good: what an id is made of never
//! changes. A later encoding is a new version beside this one.

use sorcerer_leyline_lang::domain::hash::Hash;
use sorcerer_leyline_store::domain::oid::Oid;

/// An id's 64 lowercase hex characters, and back.
macro_rules! hex_forms {
    ($id:ident) => {
        impl $id {
            /// 64 lowercase hex characters.
            pub fn to_hex(&self) -> String {
                Hash(self.0).to_hex()
            }

            /// `None` unless `s` is exactly 64 hex characters.
            pub fn from_hex(s: &str) -> Option<$id> {
                Hash::from_hex(s).map(|h| $id(h.0))
            }
        }
    };
}

/// A step's id: of what it says, not of when or how it was noted (`Step::id`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StepId(pub [u8; 32]);
hex_forms!(StepId);

/// A definition is the chain of its steps. Its id is its first step's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DefinitionId(pub [u8; 32]);
hex_forms!(DefinitionId);

/// An author's id (`Author::id`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AuthorId(pub [u8; 32]);
hex_forms!(AuthorId);

/// An id that a caller gives: its 32 lowercase hex characters, and back.
macro_rules! given_id {
    ($id:ident) => {
        impl $id {
            /// 32 lowercase hex characters.
            pub fn to_hex(&self) -> String {
                Oid(self.0.to_vec()).to_hex()
            }

            /// `None` unless `s` is exactly 32 hex characters.
            pub fn from_hex(s: &str) -> Option<$id> {
                Oid::from_hex(s)?.0.try_into().ok().map($id)
            }
        }
    };
}

/// One working folder's present state, named by whoever has the folder. It is in no
/// other id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ViewId(pub [u8; 16]);
given_id!(ViewId);

/// One change, named by whoever made it: 16 random bytes, drawn once when the change is
/// made and before it is first handed in. Handed in again after an error or a crash, it has
/// the same id, and so is known. It is in no other id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct ChangeId(pub [u8; 16]);
given_id!(ChangeId);

/// One project's record among all of a user's: 16 random bytes, drawn when it is begun. It
/// is in no other id.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RecordId(pub [u8; 16]);
given_id!(RecordId);

/// The version of the encodings below, mixed into every id made of fields.
const ENCODING: u8 = 1;

/// The bytes an id is the BLAKE3 of: `leyline `, what the id is of, a zero byte, the
/// encoding's version, then the fields in a fixed order. A string goes in after its length
/// (eight bytes, the smallest first), so two different lists of fields never give the same
/// bytes.
pub(crate) struct Fields(blake3::Hasher);

impl Fields {
    pub(crate) fn of(what: &str) -> Fields {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"leyline ");
        hasher.update(what.as_bytes());
        hasher.update(&[0, ENCODING]);
        Fields(hasher)
    }

    /// Bytes whose number is the same in every id of the kind, or is said by what went
    /// before.
    pub(crate) fn fixed(mut self, bytes: &[u8]) -> Fields {
        self.0.update(bytes);
        self
    }

    pub(crate) fn number(self, n: usize) -> Fields {
        self.fixed(&(n as u64).to_le_bytes())
    }

    pub(crate) fn string(self, s: &str) -> Fields {
        self.number(s.len()).fixed(s.as_bytes())
    }

    pub(crate) fn id(self) -> [u8; 32] {
        *self.0.finalize().as_bytes()
    }
}
