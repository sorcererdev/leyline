//! A definition at a commit: its file, blob, place and language.

use sorcerer_leyline_lang::domain::extract::Definition;

use crate::domain::git::BlobId;

pub struct DefAt {
    pub path: String,
    pub blob: BlobId,
    pub index: u32,
    pub language: String,
    pub def: Definition,
}
