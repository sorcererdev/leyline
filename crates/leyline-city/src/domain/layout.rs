//! The layout types and the functions that draw a change.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::describe::Description;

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
    /// Where its bytes begin in its file, and where they end (exclusive).
    pub start_byte: u32,
    pub end_byte: u32,
    /// Its first and last line, counted from 1, both included.
    pub start_line: u32,
    pub end_line: u32,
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
    /// The bytes of the files the code needs (see [`code_paths`]); `None`: no code is
    /// carried.
    pub sources: Option<Sources>,
    /// The lines between definitions of `B`; `None`: no lines are drawn.
    pub lines: Option<Lines>,
}

/// A line between two definitions, addresses at `B`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub from: String,
    pub to: String,
    pub call: u32,
    pub inherits: u32,
    pub other: u32,
    pub import: u32,
    pub implied: u32,
}

/// The lines between the definitions of `B`, as the engine found them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lines {
    /// By `from`, then `to`; one for each pair.
    pub between: Vec<Line>,
    /// Definitions with names not followed, by address, with how many.
    pub unfollowed: Vec<(String, u32)>,
    /// Definitions whose lines out are HEAD's and not certain. Empty between commits.
    pub not_certain: Vec<String>,
    /// Present things whose uses are not known, so whose lines out are not there: at the
    /// working folder, the definitions the folder added in a file of a language whose
    /// table was had at HEAD; between commits and at the folder, the present things of a
    /// file the table (the later commit's, or HEAD's) did not cover; between commits, the
    /// present things of a language whose table could not be had.
    pub not_yet: Vec<String>,
}

/// A file's bytes by its path, at each end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sources {
    pub a: BTreeMap<String, Vec<u8>>,
    pub b: BTreeMap<String, Vec<u8>>,
}

/// The paths of the files whose bytes the code needs, at each end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodePaths {
    pub a: BTreeSet<String>,
    pub b: BTreeSet<String>,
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
    pub causes: Vec<(String, Vec<User>)>,
    pub unattributed: Vec<String>,
    /// Empty between two commits.
    pub cannot_speak_for: Vec<String>,
    pub languages: Vec<ReachLanguage>,
    /// Empty between two commits.
    pub inputs_changed: Vec<String>,
}

/// A definition under a cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    /// Its address at `B`.
    pub address: String,
    /// It uses the cause itself, not only through others.
    pub direct: bool,
    /// The address at `B` of the definition before it on the way from the cause.
    pub through: Option<String>,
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

/// Decides which things are drawn and where every rectangle goes. A function of its
/// input: it never fails, and the same input gives the same result.
pub fn layout(input: &Input) -> Placed {
    super::pack::place(&input.b, &super::tree::tree(input))
}

/// The size of the code a description carries: the bytes of the text of every line of
/// every entry, summed. Marks, numbers and line feeds are not counted. 0 when it carries
/// no code.
pub fn code_bytes(description: &Description) -> u64 {
    description
        .code
        .iter()
        .flatten()
        .flat_map(|entry| &entry.lines)
        .map(|line| line.text.len() as u64)
        .sum()
}

/// The files whose bytes the code of `input.items` needs, at each end: the file of each
/// definition whose text an item shows. A definition that its end does not hold names
/// no file.
pub fn code_paths(input: &Input) -> CodePaths {
    let a = super::sentences::index(&input.a);
    let b = super::sentences::index(&input.b);
    let mut paths = CodePaths::default();
    for item in &input.items {
        let (at_a, at_b) = super::code::texts(item);
        if let Some(def) = at_a.and_then(|address| a.get(address)) {
            paths.a.insert(def.path.clone());
        }
        if let Some(def) = at_b.and_then(|address| b.get(address)) {
            paths.b.insert(def.path.clone());
        }
    }
    paths
}
