//! A text as the record holds it: its own bytes in pieces, and the ids of the texts that
//! go between them.

use sorcerer_leyline_lang::domain::parts::{FileParts, Part, TextId};

use crate::domain::ids::AuthorId;

/// Who erased a text, and when.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Erasure {
    pub by: AuthorId,
    pub at_unix_ms: i64,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Body {
    /// One more piece than members: a member goes between each two.
    Pieces {
        pieces: Vec<Vec<u8>>,
        members: Vec<TextId>,
    },
    Erased(Erasure),
}

/// One text as it is held. No text holds itself: a member is always shorter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HeldText {
    id: TextId,
    body: Body,
}

/// What the record has of a text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stored {
    Bytes(Vec<u8>),
    /// The text cannot be told, since `text`, itself or one inside it, was erased.
    Erased {
        text: TextId,
        erasure: Erasure,
    },
    /// The record has not `text`, itself or one inside it.
    Missing(TextId),
}

impl HeldText {
    /// A file's parts as texts, each after its members.
    ///
    /// A part with the very bytes of one of its members is left out: a file that is one
    /// definition and nothing else has that definition's id, and would hold itself.
    pub fn of_file(file: &FileParts) -> Vec<HeldText> {
        let members = |part: &Part| -> Vec<TextId> {
            let text_of = |&member: &u32| file.parts[member as usize].text;
            part.members.iter().map(text_of).collect()
        };
        file.parts
            .iter()
            .rev()
            .map(|part| (part, members(part)))
            .filter(|(part, members)| !members.contains(&part.text))
            .map(|(part, members)| HeldText {
                id: part.text,
                body: Body::Pieces {
                    pieces: part.pieces.clone(),
                    members,
                },
            })
            .collect()
    }

    /// A text as some file says it is; whether its bytes give its id is for the caller to
    /// find out, with [`assemble`].
    pub(crate) fn as_said(id: TextId, body: Body) -> HeldText {
        HeldText { id, body }
    }

    pub fn id(&self) -> TextId {
        self.id
    }

    pub fn body(&self) -> &Body {
        &self.body
    }
}

/// The whole bytes of `id`, each text read with `read`. The texts must not hold themselves.
pub(crate) fn assemble<E>(
    id: &TextId,
    mut read: impl FnMut(&TextId) -> Result<Option<Body>, E>,
) -> Result<Stored, E> {
    let mut bytes = Vec::new();
    // The texts begun and not ended: the pieces and the members still to come of each.
    let mut open = Vec::new();
    let mut next = Some(*id);
    loop {
        if let Some(text) = next.take() {
            match read(&text)? {
                None => return Ok(Stored::Missing(text)),
                Some(Body::Erased(erasure)) => return Ok(Stored::Erased { text, erasure }),
                Some(Body::Pieces { pieces, members }) => {
                    open.push((pieces.into_iter(), members.into_iter()));
                }
            }
        }
        let Some((pieces, members)) = open.last_mut() else {
            return Ok(Stored::Bytes(bytes));
        };
        bytes.extend(pieces.next().unwrap_or_default());
        next = members.next();
        if next.is_none() {
            open.pop();
        }
    }
}
