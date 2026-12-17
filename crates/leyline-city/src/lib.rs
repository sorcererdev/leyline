//! The layout of a change between two revisions: which things are drawn, and where each
//! rectangle goes. It takes plain data and holds no git and no store.

use serde::Serialize;

/// One definition at one end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    pub address: String,
    /// The address of the definition that holds it; `None` for a module.
    pub parent: Option<String>,
    /// Its own name within its container, ordinal kept; empty for a module.
    pub own: String,
    pub path: String,
    pub kind: String,
    pub language: String,
    /// 64 hex characters.
    pub shape: String,
    pub size: u32,
}

/// One item of `changed`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub address: String,
    pub from: Option<String>,
    pub kind: String,
    pub change: String,
    pub guess: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The two revisions as an answer names them.
    pub from: String,
    pub to: String,
    /// The two revisions as the command was given them.
    pub from_given: String,
    pub to_given: String,
    pub within: Option<String>,
    /// Every definition of each end, modules included.
    pub a: Vec<Def>,
    pub b: Vec<Def>,
    /// As `changed` gives them, in its order.
    pub items: Vec<Item>,
    /// Every definition whose address differs between the ends, listed or not: its
    /// address at `A`, then at `B`.
    pub carried: Vec<(String, String)>,
    pub files: u32,
    pub files_not_read: u32,
    pub folder: Option<Folder>,
    pub reach: Option<Reach>,
}

/// The keys an answer about the working folder adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub base: String,
    pub held: Vec<String>,
    pub broken: Vec<String>,
}

/// What the change reaches, as the engine found it: the answer of `diff --deps`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach {
    /// `meaning` between two commits, `uses_at_head` at the folder.
    pub basis: String,
    /// Each cause with the definitions under it, addresses at `B`, in `diff`'s order.
    pub causes: Vec<(String, Vec<String>)>,
    pub unattributed: Vec<String>,
    /// Empty between two commits.
    pub cannot_speak_for: Vec<String>,
    pub languages: Vec<ReachLanguage>,
    /// Empty between two commits.
    pub inputs_changed: Vec<String>,
}

/// One language's entry of the dependency half.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReachLanguage {
    pub language: String,
    pub status: String,
    pub reason: Option<String>,
    pub names: Option<u64>,
    pub unresolved: Option<u64>,
    /// The paths of `B`'s files the indexer was not shown; at the folder, HEAD's.
    pub not_covered: Vec<String>,
}

/// How a thing is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Drawn {
    /// A definition of `B`.
    Present,
    /// A definition of `A` that nothing continues: an outline at its place at `A`.
    Removed,
    /// The place at `A` of a definition listed with a `from`: an outline, joined to
    /// where it is now.
    Was,
    /// The place at `A` of a definition that went with its container: an outline that
    /// holds another, with no join.
    Carried,
}

/// One rectangle of the map: `[x, y, width, height]`, whole units, from the top left.
pub type At = [u32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub size: [u32; 2],
    /// Every directory that holds something drawn, the root (`""`) first, in path order.
    pub districts: Vec<(String, At)>,
    /// Every module drawn, by path, a present one before another at the same path.
    pub blocks: Vec<Thing>,
    /// Every other definition drawn, by address, a present one first.
    pub buildings: Vec<Thing>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub address: String,
    pub drawn: Drawn,
    /// For `Was` and `Carried`: the address at `B` of the definition it was.
    pub now: Option<String>,
    pub at: At,
    /// A building that holds another thing drawn.
    pub lot: bool,
    /// The item of `changed` it is drawn for: of a present thing, the one at its
    /// address; of a removed one, its removal. `None` for the plain and the outlines.
    pub change: Option<String>,
    pub kind: String,
    pub shape: String,
}

mod describe;
mod notes;
mod pack;
mod page;
mod sentences;
mod tree;

pub use describe::{
    Block, BlockReach, Building, Counts, DescribedReach, Description, District, ReachCause,
    describe,
};
pub use page::page;

/// Decides which things are drawn and where every rectangle goes. A function of its
/// input: it never fails, and the same input gives the same result.
pub fn layout(input: &Input) -> Placed {
    pack::place(&input.b, &tree::tree(input))
}
