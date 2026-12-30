//! A file as parts that give back its exact bytes: each definition's own bytes, with a
//! gap where each definition directly inside it goes.

use crate::domain::extract::{Definition, FileDefs};
use crate::domain::hash::Hash;

/// The id of a text: BLAKE3 of its exact bytes, and of nothing else. So a text has one id
/// on every machine, in every language and however its file was cut.
///
/// It is written into records that are kept for good: what it is made of never changes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TextId(pub [u8; 32]);

impl TextId {
    pub fn of(bytes: &[u8]) -> TextId {
        TextId(*blake3::hash(bytes).as_bytes())
    }

    /// 64 lowercase hex characters.
    pub fn to_hex(&self) -> String {
        Hash(self.0).to_hex()
    }

    /// `None` unless `s` is exactly 64 hex characters.
    pub fn from_hex(s: &str) -> Option<TextId> {
        Hash::from_hex(s).map(|h| TextId(h.0))
    }
}

/// One definition of a file as it is stored: its own bytes in pieces, with one member
/// between each two. `class A { f g }` with the members `f` and `g` has the pieces
/// `class A { `, one space and ` }`. A part with no members has one piece.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// Of the part's whole bytes, members put in.
    pub text: TextId,
    /// One more than `members`.
    pub pieces: Vec<Vec<u8>>,
    /// The definitions directly inside, as indices into [`FileParts::parts`], in source
    /// order.
    pub members: Vec<u32>,
}

/// The parts of a file, index for index with [`FileDefs::defs`]: `parts[0]` is the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileParts {
    pub parts: Vec<Part>,
}

/// The ranges of a file's definitions do not nest, so they cannot cut it. `index` is the
/// first definition found at fault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotNested {
    pub index: usize,
}

/// `source` cut at its definitions. `defs` is what `analyze` gave for these very bytes.
///
/// Refused when a definition is not inside its container, or not after the one before it
/// there, or when the first is not the whole file. Extraction gives no such ranges; the
/// check is what makes the bytes that come back exact whatever it gives.
pub fn parts(defs: &FileDefs, source: &[u8]) -> Result<FileParts, NotNested> {
    let members = members(&defs.defs, source.len())?;
    let parts = defs
        .defs
        .iter()
        .zip(members)
        .map(|(def, members)| part(&defs.defs, source, def, members))
        .collect();
    Ok(FileParts { parts })
}

/// A file kept uncut, as one part of one piece: one of no language, or one whose
/// definitions are not to be told apart.
pub fn one_part(source: &[u8]) -> FileParts {
    FileParts {
        parts: vec![Part {
            text: TextId::of(source),
            pieces: vec![source.to_vec()],
            members: Vec::new(),
        }],
    }
}

/// The whole bytes of part `index`, put together again.
///
/// Panics when `index`, or a member's index, is of no part.
pub fn whole(parts: &FileParts, index: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    // The parts begun and not ended, each with the number of its next piece.
    let mut open = vec![(index, 0)];
    while let Some((at, piece)) = open.pop() {
        let part = &parts.parts[at];
        bytes.extend_from_slice(&part.pieces[piece]);
        if let Some(&member) = part.members.get(piece) {
            open.push((at, piece + 1));
            open.push((member as usize, 0));
        }
    }
    bytes
}

/// The definitions directly inside each, checked to nest.
fn members(defs: &[Definition], length: usize) -> Result<Vec<Vec<u32>>, NotNested> {
    let whole_file = |d: &Definition| {
        d.parent.is_none() && d.start_byte == 0 && usize::try_from(d.end_byte) == Ok(length)
    };
    if !defs.first().is_some_and(whole_file) {
        return Err(NotNested { index: 0 });
    }
    let mut members: Vec<Vec<u32>> = vec![Vec::new(); defs.len()];
    // Where the next definition directly inside each may start.
    let mut free_from: Vec<u32> = defs.iter().map(|d| d.start_byte).collect();
    for (index, d) in defs.iter().enumerate().skip(1) {
        let refused = NotNested { index };
        let container = d.parent.ok_or(refused)? as usize;
        let nests = container < index
            && free_from[container] <= d.start_byte
            && d.start_byte <= d.end_byte
            && d.end_byte <= defs[container].end_byte;
        if !nests {
            return Err(refused);
        }
        free_from[container] = d.end_byte;
        members[container].push(u32::try_from(index).map_err(|_| refused)?);
    }
    Ok(members)
}

/// One definition's part. The ranges were checked to nest.
fn part(defs: &[Definition], source: &[u8], def: &Definition, members: Vec<u32>) -> Part {
    let bytes = |from: u32, to: u32| &source[from as usize..to as usize];
    let mut from = def.start_byte;
    let mut pieces = Vec::with_capacity(members.len() + 1);
    for &member in &members {
        let member = &defs[member as usize];
        pieces.push(bytes(from, member.start_byte).to_vec());
        from = member.end_byte;
    }
    pieces.push(bytes(from, def.end_byte).to_vec());
    Part {
        text: TextId::of(bytes(def.start_byte, def.end_byte)),
        pieces,
        members,
    }
}
