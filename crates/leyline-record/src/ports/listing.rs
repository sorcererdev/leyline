//! All that a record holds, for writing it out.

use sorcerer_leyline_lang::domain::parts::TextId;

use crate::domain::change::KeptChange;
use crate::domain::ids::{AuthorId, StepId, ViewId};
use crate::domain::text::HeldText;
use crate::error::RecordError;
use crate::ports::record::Record;

/// The ids are sorted.
pub trait Listing: Record {
    fn text_ids(&self) -> Result<Vec<TextId>, RecordError>;

    /// A text as it is held, its members by id.
    fn held_text(&self, id: &TextId) -> Result<Option<HeldText>, RecordError>;

    fn author_ids(&self) -> Result<Vec<AuthorId>, RecordError>;

    fn step_ids(&self) -> Result<Vec<StepId>, RecordError>;

    /// By id.
    fn changes(&self) -> Result<Vec<KeptChange>, RecordError>;

    /// Each file of each view that has heads, by view and path.
    fn paths_with_heads(&self) -> Result<Vec<(ViewId, String)>, RecordError>;
}
