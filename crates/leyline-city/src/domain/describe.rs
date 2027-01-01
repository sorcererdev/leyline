//! The description of a change as it is written: every rectangle, the counts, the list
//! of changes and the sentences. A plain value: it writes no file and prints nothing.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;

use crate::domain::code::{Code, code};
use crate::domain::layout::{
    At, Def, Drawn, Input, Item, Placed, Reach, ReachLanguage, Thing, User, layout,
};
use crate::domain::lines::{DescribedLines, described_lines};
use crate::domain::notes::notes;
use crate::domain::sentences::{index, sentences};
use crate::domain::tree::directory;

/// How many items there are of each kind of change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub added: u32,
    pub removed: u32,
    pub body_changed: u32,
    pub identifiers_changed: u32,
    pub references_updated: u32,
    pub reordered: u32,
    pub moved: u32,
}

/// What a block says about what a change reaches: whether the engine can tell what uses
/// the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockReach {
    Known,
    NotKnown,
}

/// A cause and the definitions drawn that it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReachCause {
    pub cause: String,
    pub definitions: Vec<String>,
    /// Those of `definitions` that use the cause themselves, in the same order.
    pub direct: Vec<String>,
    /// How many definitions use the cause themselves and are not kept; 0 without a path.
    pub direct_elsewhere: u32,
    /// For each of `definitions`, in the same order: the address of the definition
    /// before it on the way from the cause, or `None` when that one is not drawn present.
    pub through: Vec<Option<String>>,
}

/// What the change reaches, as the description writes it: only what is drawn is listed,
/// and the rest is counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DescribedReach {
    pub basis: String,
    /// The definitions kept under a cause or in `unattributed`, each once.
    pub total: u32,
    /// The reached definitions that are not kept, each once.
    pub elsewhere: u32,
    pub causes: Vec<ReachCause>,
    pub unattributed: Vec<String>,
    pub cannot_speak_for: Vec<String>,
    /// The paths of the present blocks the engine cannot tell what uses, sorted.
    pub not_known: Vec<String>,
    pub languages: Vec<ReachLanguage>,
    pub inputs_changed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct District {
    pub path: String,
    pub at: At,
    pub files: u32,
    pub definitions: u32,
    pub changes: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Block {
    pub path: String,
    pub address: String,
    pub drawn: Drawn,
    pub now: Option<String>,
    pub at: At,
    pub language: String,
    pub shape: String,
    pub change: Option<String>,
    pub definitions: u32,
    pub changes: u32,
    pub loud: u32,
    pub reach: Option<BlockReach>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Building {
    pub address: String,
    pub drawn: Drawn,
    pub now: Option<String>,
    pub at: At,
    pub lot: bool,
    pub kind: String,
    pub shape: String,
    pub change: Option<String>,
}

/// The keys are written in the order the fields are declared here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Description {
    pub version: u32,
    pub from: String,
    pub to: String,
    /// The two revisions as the command was given them.
    pub from_given: String,
    pub to_given: String,
    pub within: Option<String>,
    pub complete: bool,
    pub files: u32,
    pub files_not_read: u32,
    pub sentences: Vec<String>,
    /// What the page must say about how far the sentences and the map can be trusted.
    pub notes: Vec<String>,
    pub counts: Counts,
    pub changes: Vec<Item>,
    /// The code of each change, in the order of `changes`: absent when the input carries
    /// no files' bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<Vec<Code>>,
    pub size: [u32; 2],
    pub districts: Vec<District>,
    pub blocks: Vec<Block>,
    pub buildings: Vec<Building>,
    /// `null` unless the reach was asked.
    pub reach: Option<DescribedReach>,
    /// `null` unless the input carries lines.
    pub lines: Option<DescribedLines>,
    /// The three keys of the working folder: absent from a description of two commits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broken: Option<Vec<String>>,
}

fn count(items: &[Item], kind: &str) -> u32 {
    items.iter().filter(|item| item.change == kind).count() as u32
}

fn is_loud(change: &str) -> bool {
    matches!(
        change,
        "added" | "removed" | "body_changed" | "identifiers_changed"
    )
}

fn within(inner: At, outer: At) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[0] + inner[2] <= outer[0] + outer[2]
        && inner[1] + inner[3] <= outer[1] + outer[3]
}

/// What a thing adds to the count of the block that holds it.
#[derive(Default, Clone, Copy)]
struct Tally {
    definitions: u32,
    changes: u32,
    loud: u32,
}

impl Tally {
    /// A thing counts when it is a definition of `B` or one that was removed.
    fn add(&mut self, thing: &Thing) {
        if !matches!(thing.drawn, Drawn::Present | Drawn::Removed) {
            return;
        }
        self.definitions += 1;
        if let Some(change) = &thing.change {
            self.changes += 1;
            self.loud += u32::from(is_loud(change));
        }
    }
}

/// Whether the dependency half was had for the language of `entry`.
fn half_had(entry: &ReachLanguage) -> bool {
    matches!(entry.status.as_str(), "ok" | "head")
}

/// Whether the dependency half was had for at least one language: only then has the
/// engine looked for what uses what changed.
pub(crate) fn any_half_had(languages: &[ReachLanguage]) -> bool {
    languages.iter().any(half_had)
}

/// Whether the engine cannot tell what uses the file at `path` of `language`: the
/// language has no entry, or an entry that is neither `ok` nor `head`, or the indexer was
/// not shown the file.
fn not_known(languages: &[ReachLanguage], language: &str, path: &str) -> bool {
    match languages.iter().find(|entry| entry.language == language) {
        None => true,
        Some(entry) => !half_had(entry) || entry.not_covered.iter().any(|file| file == path),
    }
}

/// What the change reaches that is drawn, and what is counted: the keys of `reach` that
/// need the things drawn.
fn reached(
    reach: &Reach,
    drawn: &HashSet<&str>,
    within: Option<&str>,
    not_known: Vec<String>,
) -> DescribedReach {
    let kept = |address: &String| drawn.contains(address.as_str());
    let addresses = |users: &[&User]| -> Vec<String> {
        users.iter().map(|user| user.address.clone()).collect()
    };
    let mut causes = Vec::new();
    for (cause, users) in &reach.causes {
        let (here, away): (Vec<&User>, Vec<&User>) =
            users.iter().partition(|user| kept(&user.address));
        let direct: Vec<&User> = here.iter().copied().filter(|user| user.direct).collect();
        // Without a path, everything reached is drawn.
        let direct_elsewhere = if within.is_some() {
            away.iter().filter(|user| user.direct).count() as u32
        } else {
            0
        };
        // A cause whose only users are direct and not kept is still listed.
        if !here.is_empty() || direct_elsewhere > 0 {
            causes.push(ReachCause {
                cause: cause.clone(),
                definitions: addresses(&here),
                direct: addresses(&direct),
                direct_elsewhere,
                through: here
                    .iter()
                    .map(|user| user.through.clone().filter(|before| kept(before)))
                    .collect(),
            });
        }
    }
    let reached = reach
        .causes
        .iter()
        .flat_map(|(_, users)| users.iter().map(|u| &u.address))
        .chain(&reach.unattributed);
    let (listed, outside): (BTreeSet<&str>, BTreeSet<&str>) = {
        let (mut listed, mut outside) = (BTreeSet::new(), BTreeSet::new());
        for address in reached {
            let side = if kept(address) {
                &mut listed
            } else {
                &mut outside
            };
            side.insert(address.as_str());
        }
        (listed, outside)
    };
    DescribedReach {
        basis: reach.basis.clone(),
        total: listed.len() as u32,
        // Without a path, everything reached is drawn.
        elsewhere: if within.is_some() {
            outside.len() as u32
        } else {
            0
        },
        causes,
        unattributed: reach
            .unattributed
            .iter()
            .filter(|a| kept(a))
            .cloned()
            .collect(),
        cannot_speak_for: reach
            .cannot_speak_for
            .iter()
            .filter(|a| kept(a))
            .cloned()
            .collect(),
        not_known,
        languages: reach.languages.clone(),
        inputs_changed: reach.inputs_changed.clone(),
    }
}

/// Describes the change between two revisions: where everything is drawn, what each
/// count is, and what is said in words. A function of its input.
///
/// # Panics
///
/// When `input.sources` is given and lacks a file that
/// [`code_paths`](crate::domain::layout::code_paths) names, or when a definition whose code is
/// carried has bytes that lie outside its file, or is missing from its end. The message names the
/// path or the address.
pub fn describe(input: &Input) -> Description {
    let placed = layout(input);
    let a = index(&input.a);
    let b = index(&input.b);

    let tallies = tally_blocks(&placed, &a, &b);
    let districts = describe_districts(&placed, &tallies);
    let blocks = describe_blocks(input, &placed, (&a, &b), &tallies);
    let reach = describe_reach(input, &placed, &blocks);
    let buildings = describe_buildings(&placed);

    let (base, held, broken) = match &input.folder {
        Some(folder) => (
            Some(folder.base.clone()),
            Some(folder.held.clone()),
            Some(folder.broken.clone()),
        ),
        None => (None, None, None),
    };
    let unsettled = input
        .folder
        .as_ref()
        .is_some_and(|folder| !folder.held.is_empty() || !folder.broken.is_empty());

    Description {
        version: 1,
        from: input.from.clone(),
        to: input.to.clone(),
        from_given: input.from_given.clone(),
        to_given: input.to_given.clone(),
        within: input.within.clone(),
        complete: input.files_not_read == 0 && !unsettled,
        files: crate::domain::renames::files_counted(input),
        files_not_read: input.files_not_read,
        sentences: sentences(input, reach.as_ref()),
        notes: notes(reach.as_ref(), input.sources.is_some()),
        counts: Counts {
            added: count(&input.items, "added"),
            removed: count(&input.items, "removed"),
            body_changed: count(&input.items, "body_changed"),
            identifiers_changed: count(&input.items, "identifiers_changed"),
            references_updated: count(&input.items, "references_updated"),
            reordered: count(&input.items, "reordered"),
            moved: count(&input.items, "moved"),
        },
        changes: input.items.clone(),
        code: input.sources.as_ref().map(|sources| code(input, sources)),
        size: placed.size,
        districts,
        blocks,
        buildings,
        reach,
        lines: input
            .lines
            .as_ref()
            .map(|lines| described_lines(lines, &placed, &b)),
        base,
        held,
        broken,
    }
}

/// The definitions of one end of the change by address.
type Index<'a> = HashMap<&'a str, &'a Def>;

/// The end a thing is drawn from: `B`'s for a present one, `A`'s for the others.
fn def_of<'a>(thing: &Thing, a: &Index<'a>, b: &Index<'a>) -> Option<&'a Def> {
    let end = if thing.drawn == Drawn::Present { b } else { a };
    end.get(thing.address.as_str()).copied()
}

/// The language of the definition a thing is drawn from; empty when it has none.
fn language_of(thing: &Thing, a: &Index<'_>, b: &Index<'_>) -> String {
    def_of(thing, a, b)
        .map(|def| def.language.clone())
        .unwrap_or_default()
}

/// What each block holds, in the order of the blocks: the block itself, then every
/// building whose rectangle lies in it.
fn tally_blocks(placed: &Placed, a: &Index<'_>, b: &Index<'_>) -> Vec<Tally> {
    // Blocks by path: more than one when a file is drawn present and as an outline.
    let mut by_path: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, block) in placed.blocks.iter().enumerate() {
        by_path.entry(block.address.as_str()).or_default().push(i);
    }
    let mut tallies = vec![Tally::default(); placed.blocks.len()];
    for (i, block) in placed.blocks.iter().enumerate() {
        tallies[i].add(block);
    }
    for building in &placed.buildings {
        let Some(def) = def_of(building, a, b) else {
            continue;
        };
        let holder = by_path.get(def.path.as_str()).and_then(|candidates| {
            candidates
                .iter()
                .copied()
                .find(|&i| within(building.at, placed.blocks[i].at))
        });
        if let Some(i) = holder {
            tallies[i].add(building);
        }
    }
    tallies
}

/// The districts with the files, definitions and changes of the blocks below each one.
fn describe_districts(placed: &Placed, tallies: &[Tally]) -> Vec<District> {
    let mut districts: Vec<District> = placed
        .districts
        .iter()
        .map(|(path, at)| District {
            path: path.clone(),
            at: *at,
            files: 0,
            definitions: 0,
            changes: 0,
        })
        .collect();
    let at_path: HashMap<String, usize> = placed
        .districts
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.clone(), i))
        .collect();
    for (i, block) in placed.blocks.iter().enumerate() {
        let file = matches!(block.drawn, Drawn::Present | Drawn::Removed);
        let mut dir = directory(&block.address);
        loop {
            if let Some(&d) = at_path.get(dir) {
                districts[d].files += u32::from(file);
                districts[d].definitions += tallies[i].definitions;
                districts[d].changes += tallies[i].changes;
            }
            if dir.is_empty() {
                break;
            }
            dir = directory(dir);
        }
    }
    districts
}

/// The blocks as they are written, each with its tally and what it says about the reach.
fn describe_blocks(
    input: &Input,
    placed: &Placed,
    (a, b): (&Index<'_>, &Index<'_>),
    tallies: &[Tally],
) -> Vec<Block> {
    // What each present block says about the reach, when it was asked.
    let block_reach = |block: &Thing| {
        let languages = &input.reach.as_ref()?.languages;
        (block.drawn == Drawn::Present).then(|| {
            if not_known(languages, &language_of(block, a, b), &block.address) {
                BlockReach::NotKnown
            } else {
                BlockReach::Known
            }
        })
    };
    placed
        .blocks
        .iter()
        .zip(tallies)
        .map(|(block, tally)| Block {
            path: block.address.clone(),
            address: block.address.clone(),
            drawn: block.drawn,
            now: block.now.clone(),
            at: block.at,
            language: language_of(block, a, b),
            shape: block.shape.clone(),
            change: block.change.clone(),
            definitions: tally.definitions,
            changes: tally.changes,
            loud: tally.loud,
            reach: block_reach(block),
        })
        .collect()
}

/// What the change reaches, when it was asked, from the things drawn present and the
/// blocks the engine cannot tell what uses.
fn describe_reach(input: &Input, placed: &Placed, blocks: &[Block]) -> Option<DescribedReach> {
    input.reach.as_ref().map(|reach| {
        let drawn: HashSet<&str> = placed
            .blocks
            .iter()
            .chain(&placed.buildings)
            .filter(|thing| thing.drawn == Drawn::Present)
            .map(|thing| thing.address.as_str())
            .collect();
        let mut unknown: Vec<String> = blocks
            .iter()
            .filter(|block| block.reach == Some(BlockReach::NotKnown))
            .map(|block| block.path.clone())
            .collect();
        unknown.sort();
        unknown.dedup();
        reached(reach, &drawn, input.within.as_deref(), unknown)
    })
}

/// The buildings as they are written, in the order they are placed.
fn describe_buildings(placed: &Placed) -> Vec<Building> {
    placed
        .buildings
        .iter()
        .map(|thing| Building {
            address: thing.address.clone(),
            drawn: thing.drawn,
            now: thing.now.clone(),
            at: thing.at,
            lot: thing.lot,
            kind: thing.kind.clone(),
            shape: thing.shape.clone(),
            change: thing.change.clone(),
        })
        .collect()
}
