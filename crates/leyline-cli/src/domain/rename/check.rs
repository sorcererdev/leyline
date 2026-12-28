//! The two checks of a rename (structural rename design, decision 6, and its amendment):
//! the read-back, and the indexer run again on HEAD's tree with the edits laid over, with
//! what the engine concludes from that run. Both judge the edited bytes before anything
//! is written; neither writes nor stores anything.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_deps::domain::graph::{DefId, DefNames, Graph, Use};
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::positions::{FilePositions, Implements, Place, Positions, What};
use sorcerer_leyline_deps::domain::tree::{TreeDeps, TreePositions};
use sorcerer_leyline_history::domain::matching::{Matching, Origin, Side, SideFile, match_commit};
use sorcerer_leyline_history::error::{Error, MatchError};
use sorcerer_leyline_lang::budget::Budget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::members::container;
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_store::domain::lineage::{EventKind, LineageId};

use crate::cli::render::clean;
use crate::domain::rename::bytes::over_budget;
use crate::domain::rename::edits::{Edit, EditKind, Tree};

/// How many places a failed check names.
const NAMED: usize = 10;

/// The edited bytes of each file that holds an edit: HEAD's bytes, `head`, with each of
/// `edits`, sorted by path then start and none overlapping, replaced by `new`. Every
/// edit's range holds exactly `old` at HEAD: anything else is a fault of what found it,
/// and stops the command before any byte is used.
pub(crate) fn apply(
    head: &BTreeMap<String, Vec<u8>>,
    edits: &[Edit],
    old: &str,
    new: &str,
) -> BTreeMap<String, Vec<u8>> {
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut by_path: BTreeMap<&str, Vec<&Edit>> = BTreeMap::new();
    for edit in edits {
        by_path.entry(&edit.path).or_default().push(edit);
    }
    for (path, edits) in by_path {
        let bytes = &head[path];
        let mut edited = Vec::with_capacity(bytes.len() + edits.len() * new.len());
        let mut from = 0;
        for edit in edits {
            assert_eq!(
                bytes.get(edit.range.clone()),
                Some(old.as_bytes()),
                "an edit of {path} at {:?} is not the old name",
                edit.range
            );
            edited.extend_from_slice(&bytes[from..edit.range.start]);
            edited.extend_from_slice(new.as_bytes());
            from = edit.range.end;
        }
        edited.extend_from_slice(&bytes[from..]);
        out.insert(path.to_string(), edited);
    }
    out
}

/// Which check failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    ReadBack,
    IndexedAgain,
    ResolvedAgain,
}

impl Check {
    fn name(self) -> &'static str {
        match self {
            Check::ReadBack => "read back",
            Check::IndexedAgain => "indexed again",
            Check::ResolvedAgain => "resolved again",
        }
    }
}

/// A piece of what a check expected or found: text, or a place of the edited tree by
/// byte, written as `path:line` when the message is written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Text(String),
    At(String, usize),
}

/// Where a place is: a line of its file, from 1, or a byte of the edited file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Spot {
    Line(u32),
    Byte(usize),
}

/// A place where a check found something other than what it expected.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Mismatch {
    path: String,
    spot: Spot,
    expected: Vec<Piece>,
    found: Vec<Piece>,
}

/// A failed check: which, why when it is no place, and the places with what was expected
/// and what was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckFailure {
    check: Check,
    reason: Option<String>,
    places: Vec<Mismatch>,
}

impl CheckFailure {
    /// The failure of `check` for `reason`, at no place.
    pub(crate) fn because(check: Check, reason: String) -> CheckFailure {
        CheckFailure {
            check,
            reason: Some(reason),
            places: Vec::new(),
        }
    }

    /// The message, `leyline: ` first: the check, why when there is a reason, then up to
    /// [`NAMED`] places as `path:line`, by path then line, each with what was expected and
    /// what was found, then how many more there were. `line_of(path, byte)` is the line,
    /// from 1, of a byte of a file of the edited tree.
    pub(crate) fn message(&self, line_of: &dyn Fn(&str, usize) -> u32) -> String {
        let render = |pieces: &[Piece]| -> String {
            pieces
                .iter()
                .map(|p| match p {
                    Piece::Text(text) => clean(text),
                    Piece::At(path, byte) => format!("{}:{}", clean(path), line_of(path, *byte)),
                })
                .collect()
        };
        let mut lines: Vec<(String, u32, String, String)> = self
            .places
            .iter()
            .map(|m| {
                let line = match m.spot {
                    Spot::Line(line) => line,
                    Spot::Byte(byte) => line_of(&m.path, byte),
                };
                (m.path.clone(), line, render(&m.expected), render(&m.found))
            })
            .collect();
        lines.sort();
        lines.dedup();
        let mut out = format!("leyline: the rename fails the check {}", self.check.name());
        if let Some(reason) = &self.reason {
            out.push_str(&format!(": {}", clean(reason)));
        }
        out.push_str("; nothing written");
        for (path, line, expected, found) in lines.iter().take(NAMED) {
            out.push_str(&format!(
                "\n  {}:{line}  expected {expected}, found {found}",
                clean(path)
            ));
        }
        if lines.len() > NAMED {
            out.push_str(&format!("\n  and {} more", lines.len() - NAMED));
        }
        out
    }

    /// A failure of `check` at `places`, or none when there is none.
    fn at(check: Check, places: Vec<Mismatch>) -> Result<(), CheckFailure> {
        if places.is_empty() {
            return Ok(());
        }
        Err(CheckFailure {
            check,
            reason: None,
            places,
        })
    }
}

/// `text` as one piece.
fn said(text: impl Into<String>) -> Vec<Piece> {
    vec![Piece::Text(text.into())]
}

/// HEAD's byte positions carried through the edits: a position before an edit of its
/// file stays, one after it moves by the difference of the names' lengths for each edit
/// before it, and the end of an edited range moves with that edit.
struct Carry {
    /// By path, the end of each edit, in order.
    ends: BTreeMap<String, Vec<usize>>,
    /// The new name's length less the old name's.
    delta: isize,
}

impl Carry {
    fn new(edits: &[Edit], old: &str, new: &str) -> Carry {
        let mut ends: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for edit in edits {
            ends.entry(edit.path.clone())
                .or_default()
                .push(edit.range.end);
        }
        for list in ends.values_mut() {
            list.sort_unstable();
        }
        Carry {
            ends,
            delta: new.len() as isize - old.len() as isize,
        }
    }

    /// `byte` of HEAD's `path`, in the edited file.
    fn byte(&self, path: &str, byte: usize) -> usize {
        match self.ends.get(path) {
            Some(ends) => {
                let before = ends.partition_point(|&end| end <= byte) as isize;
                (byte as isize + before * self.delta) as usize
            }
            None => byte,
        }
    }

    fn range(&self, path: &str, range: &Range<usize>) -> Range<usize> {
        self.byte(path, range.start)..self.byte(path, range.end)
    }

    fn place(&self, place: &Place) -> Place {
        Place {
            path: place.path.clone(),
            range: self.range(&place.path, &place.range),
        }
    }

    /// What a name is, its places carried, and any local the same local.
    fn what(&self, what: &What) -> What {
        match what {
            What::Defined(places) => What::Defined(places.iter().map(|p| self.place(p)).collect()),
            other => same_local(other),
        }
    }
}

/// `what`, with any local numbered 0: a local is equal to any local.
fn same_local(what: &What) -> What {
    match what {
        What::Local(_) => What::Local(0),
        other => other.clone(),
    }
}

/// The places of HEAD's index where a name is not compared by [`indexed_again`]: in each
/// file of the index the engine does not read (a stub, a file over the size limit, an
/// ignored file), each place where the index gives one of the definitions renamed. Such
/// a place is told to the user as not updated, and on the edited tree the indexer no
/// longer resolves it.
pub(crate) struct Told {
    /// The places.
    places: BTreeSet<Place>,
    /// The places of the own names of the definitions renamed: a name of the index gives
    /// one of them when its symbol is defined at one of these.
    own: BTreeSet<Place>,
}

impl Told {
    /// Whether the name `what`, carried by `carry`, gives one of the definitions renamed.
    fn gives_a_member(&self, carry: &Carry, what: &What) -> bool {
        matches!(what, What::Defined(at)
            if at.iter().any(|p| self.own.iter().any(|own| carry.place(own) == *p)))
    }
}

/// The places [`Told`] holds, for `members`, the definitions renamed.
pub(crate) fn told(tree: &Tree, members: &[DefId]) -> Told {
    let read: BTreeSet<&str> = tree.deps.files.iter().map(|(p, _)| p.as_str()).collect();
    let own: BTreeSet<Place> = members
        .iter()
        .flat_map(|&d| {
            let (file, index) = tree.at(d);
            let path = &tree.deps.files[file].0;
            tree.parsed[file]
                .own_name_ranges(index)
                .unwrap_or_default()
                .into_iter()
                .map(move |range| Place {
                    path: path.clone(),
                    range,
                })
        })
        .collect();
    let positions = tree.positions;
    let places = positions
        .files
        .iter()
        .chain(&positions.definitions)
        .filter(|f| !read.contains(f.path.as_str()))
        .flat_map(|f| {
            f.names
                .iter()
                .filter(
                    |n| matches!(&n.what, What::Defined(at) if at.iter().any(|p| own.contains(p))),
                )
                .map(|n| Place {
                    path: f.path.clone(),
                    range: n.range.clone(),
                })
        })
        .collect();
    Told { places, own }
}

/// The "indexed again" part of the second check: HEAD's positions, carried through the
/// edits, are the edited tree's: every name and every defining occurrence at its place
/// moved only by the edits, saying what it said; every relation between methods and
/// between classes, each from a place; and as many names on no position. At a place of
/// `told`, of a file the engine does not read and so carried through no edit, a name of
/// HEAD that gives a definition renamed is not compared: on the edited tree, as many
/// names at that place as were so left out, beside HEAD's other names there, are not
/// compared either. Every other name at such a place is.
pub(crate) fn indexed_again(
    head: &TreePositions,
    edited: &Positions,
    edits: &[Edit],
    old: &str,
    new: &str,
    told: &Told,
) -> Result<(), CheckFailure> {
    let carry = Carry::new(edits, old, new);
    let head = &head.positions;
    let mut places = Vec::new();
    let (expected, found) = compared(
        told,
        &carry,
        carried_files(&carry, &head.files),
        named_files(&edited.files),
    );
    compared_names("", &expected, &found, &mut places);
    let (expected, found) = compared(
        told,
        &carry,
        carried_files(&carry, &head.definitions),
        named_files(&edited.definitions),
    );
    compared_names("a definition of ", &expected, &found, &mut places);
    let relations = |list: &mut dyn Iterator<Item = Implements>| -> BTreeSet<Implements> {
        list.map(|mut i| {
            i.from.sort();
            i.to = same_local(&i.to);
            if let What::Defined(places) = &mut i.to {
                places.sort();
            }
            i
        })
        .collect()
    };
    let expected = relations(&mut head.implements.iter().map(|i| Implements {
        from: i.from.iter().map(|p| carry.place(p)).collect(),
        to: carry.what(&i.to),
    }));
    let found = relations(&mut edited.implements.iter().cloned());
    let mut from_nowhere = 0;
    for (relation, was) in expected
        .symmetric_difference(&found)
        .map(|r| (r, expected.contains(r)))
    {
        let mut what = said("implements ");
        what.extend(described_what(&relation.to));
        let (expected, found) = if was {
            (what, said("no such relation"))
        } else {
            (said("no such relation"), what)
        };
        // A relation from no place of the tree: at the place it goes to, when it has one.
        let at = match (relation.from.first(), &relation.to) {
            (Some(from), _) => from,
            (None, What::Defined(to)) if !to.is_empty() => &to[0],
            (None, _) => {
                from_nowhere += 1;
                continue;
            }
        };
        places.push(Mismatch {
            path: at.path.clone(),
            spot: Spot::Byte(at.range.start),
            expected,
            found,
        });
    }
    // A relation from no place of the tree is no relation the index can give; one that
    // differs fails the check, at the place it goes to or, with none, by its count.
    if from_nowhere > 0 {
        return Err(CheckFailure {
            check: Check::IndexedAgain,
            reason: Some(format!(
                "relations from no place of the tree differ: {from_nowhere}"
            )),
            places,
        });
    }
    if places.is_empty() && head.off_leaf != edited.off_leaf {
        return Err(CheckFailure::because(
            Check::IndexedAgain,
            format!(
                "the index has {} names on no position at HEAD and {} after the edits",
                head.off_leaf, edited.off_leaf
            ),
        ));
    }
    CheckFailure::at(Check::IndexedAgain, places)
}

/// Names by file, as compared.
type Named = BTreeMap<String, Vec<(Range<usize>, What)>>;

/// `head`, HEAD's names carried by `carry`, and `edited`, the edited tree's, as
/// [`indexed_again`] compares them: at each place of `told`, HEAD's names that give a
/// definition renamed left out, and on the edited side, of the names that are not HEAD's
/// others there, as many left out as HEAD's were.
fn compared(told: &Told, carry: &Carry, mut head: Named, mut edited: Named) -> (Named, Named) {
    if told.places.is_empty() {
        return (head, edited);
    }
    for (path, names) in &mut head {
        let at_told = |range: &Range<usize>| {
            told.places.contains(&Place {
                path: path.clone(),
                range: range.clone(),
            })
        };
        // By range, how many names were left out, and the others.
        let mut left: BTreeMap<(usize, usize), (usize, Vec<What>)> = BTreeMap::new();
        names.retain(|(range, what)| {
            if !at_told(range) {
                return true;
            }
            let slot = left.entry((range.start, range.end)).or_default();
            if told.gives_a_member(carry, what) {
                slot.0 += 1;
                false
            } else {
                slot.1.push(what.clone());
                true
            }
        });
        let Some(after) = edited.get_mut(path) else {
            continue;
        };
        for ((start, end), (count, mut others)) in left {
            let mut dropped = 0;
            after.retain(|(range, what)| {
                if (range.start, range.end) != (start, end) {
                    return true;
                }
                if let Some(i) = others.iter().position(|o| o == what) {
                    others.remove(i);
                    return true;
                }
                if dropped < count {
                    dropped += 1;
                    return false;
                }
                true
            });
        }
    }
    (head, edited)
}

/// Each file's names, by path: by start, then end, what each is, carried through the
/// edits, any local the same local.
fn carried_files(
    carry: &Carry,
    files: &[FilePositions],
) -> BTreeMap<String, Vec<(Range<usize>, What)>> {
    files
        .iter()
        .map(|f| {
            let mut names: Vec<(Range<usize>, What)> = f
                .names
                .iter()
                .map(|n| (carry.range(&f.path, &n.range), carry.what(&n.what)))
                .collect();
            names.sort_by(|a, b| (a.0.start, a.0.end, &a.1).cmp(&(b.0.start, b.0.end, &b.1)));
            (f.path.clone(), names)
        })
        .collect()
}

/// The same, of the edited tree, carried through nothing.
fn named_files(files: &[FilePositions]) -> BTreeMap<String, Vec<(Range<usize>, What)>> {
    let carry = Carry {
        ends: BTreeMap::new(),
        delta: 0,
    };
    carried_files(&carry, files)
}

/// The places where `expected` and `found`, names by file, differ: each range of a file
/// at which they do not say the same, with what each says there; `label` before what.
fn compared_names(
    label: &str,
    expected: &BTreeMap<String, Vec<(Range<usize>, What)>>,
    found: &BTreeMap<String, Vec<(Range<usize>, What)>>,
    places: &mut Vec<Mismatch>,
) {
    let none = Vec::new();
    let paths: BTreeSet<&String> = expected.keys().chain(found.keys()).collect();
    for path in paths {
        let before = expected.get(path).unwrap_or(&none);
        let after = found.get(path).unwrap_or(&none);
        if before == after {
            continue;
        }
        let by_range = |names: &[(Range<usize>, What)]| {
            let mut at: BTreeMap<(usize, usize), Vec<What>> = BTreeMap::new();
            for (range, what) in names {
                at.entry((range.start, range.end))
                    .or_default()
                    .push(what.clone());
            }
            at
        };
        let before = by_range(before);
        let after = by_range(after);
        let ranges: BTreeSet<&(usize, usize)> = before.keys().chain(after.keys()).collect();
        for range in ranges {
            let (b, a) = (before.get(range), after.get(range));
            if b == a {
                continue;
            }
            let described = |whats: Option<&Vec<What>>| match whats {
                None => said("nothing"),
                Some(whats) => {
                    let mut out = Vec::new();
                    for (i, what) in whats.iter().enumerate() {
                        if i > 0 {
                            out.push(Piece::Text(" and ".to_string()));
                        }
                        out.push(Piece::Text(label.to_string()));
                        out.extend(described_what(what));
                    }
                    out
                }
            };
            places.push(Mismatch {
                path: path.clone(),
                spot: Spot::Byte(range.0),
                expected: described(b),
                found: described(a),
            });
        }
    }
}

/// What the index says a name is, in words.
fn described_what(what: &What) -> Vec<Piece> {
    match what {
        What::Local(_) => said("a local"),
        What::Defined(places) if places.is_empty() => said("a symbol defined nowhere in the tree"),
        What::Defined(places) => {
            let mut out = said("the symbol defined at ");
            for (i, place) in places.iter().enumerate() {
                if i > 0 {
                    out.push(Piece::Text(", ".to_string()));
                }
                out.push(Piece::At(place.path.clone(), place.range.start));
            }
            out
        }
        What::Outside(symbol) => said(format!("the outside symbol {symbol}")),
        What::Module { name, .. } => said(format!("the module {name}")),
    }
}

/// What one name of a definition refers to, compared: a local is any local; a reference
/// to definitions is the set of them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Refers {
    Binds,
    Local,
    Defs(Vec<DefId>),
    Outside(String),
    Text,
    Unresolved,
}

impl Refers {
    fn of(u: &Use) -> Refers {
        match u {
            Use::Binds => Refers::Binds,
            Use::Local(_) => Refers::Local,
            Use::Defs(ids) => {
                let mut ids = ids.clone();
                ids.sort_unstable();
                ids.dedup();
                Refers::Defs(ids)
            }
            Use::Outside(symbol) => Refers::Outside(symbol.clone()),
            Use::Text => Refers::Text,
            Use::Unresolved => Refers::Unresolved,
        }
    }

    /// In words, the definitions named by their address in `graph`.
    fn described(&self, graph: &Graph) -> String {
        match self {
            Refers::Binds => "a name that binds".to_string(),
            Refers::Local => "a local".to_string(),
            Refers::Defs(ids) => ids
                .iter()
                .map(|&d| graph.defs[d as usize].address.clone())
                .collect::<Vec<_>>()
                .join(" and "),
            Refers::Outside(symbol) => format!("the outside symbol {symbol}"),
            Refers::Text => "a name of the repository that is no definition".to_string(),
            Refers::Unresolved => "nothing".to_string(),
        }
    }
}

/// The "resolved again" part of the second check: what the engine concludes from the
/// edited tree's index, `edited`, against what it concluded at HEAD, `head`. Definitions
/// are paired by file and by index within the file. Every name of a definition at HEAD,
/// written or hidden, its range carried through the edits, is a name of its pair at that
/// range that refers to the same thing, and no name is added; the names turned away and
/// those the index says are a module's symbol are the same, carried.
pub(crate) fn resolved_again(
    head: &TreeDeps,
    edited: &Graph,
    edits: &[Edit],
    old: &str,
    new: &str,
) -> Result<(), CheckFailure> {
    let before = &head.graph;
    let same_definitions = before.defs.len() == edited.defs.len()
        && before
            .defs
            .iter()
            .zip(&edited.defs)
            .all(|(b, a)| (b.file, b.index) == (a.file, a.index));
    if !same_definitions {
        return Err(CheckFailure::because(
            Check::ResolvedAgain,
            "the edited tree's definitions are not HEAD's".to_string(),
        ));
    }
    let carry = Carry::new(edits, old, new);
    let mut places = Vec::new();
    for (d, def) in before.defs.iter().enumerate() {
        let path = &head.files[def.file as usize].0;
        let (b, a) = (&before.names[d], &edited.names[d]);
        places.extend(names_compared(&carry, path, (b, before), (a, edited)));
        places.extend(turned_away_compared(&carry, path, b, a));
        places.extend(module_symbols_compared(&carry, path, b, a));
    }
    CheckFailure::at(Check::ResolvedAgain, places)
}

/// Where the names of one definition refer to other things at HEAD and once edited.
fn names_compared(
    carry: &Carry,
    path: &str,
    (b_names, before): (&DefNames, &Graph),
    (a_names, edited): (&DefNames, &Graph),
) -> Vec<Mismatch> {
    let mut places = Vec::new();
    let all = |names: &DefNames, carried: bool| {
        let mut out: Vec<((usize, usize), Refers)> = names
            .written
            .iter()
            .map(|(range, u)| (range, u))
            .chain(names.hidden_at.iter().zip(&names.hidden))
            .map(|(range, u)| {
                let range = if carried {
                    carry.range(path, range)
                } else {
                    range.clone()
                };
                ((range.start, range.end), Refers::of(u))
            })
            .collect();
        out.sort();
        out
    };
    let (b, a) = (all(b_names, true), all(a_names, false));
    if b != a {
        let grouped = |names: &[((usize, usize), Refers)]| {
            let mut at: BTreeMap<(usize, usize), Vec<Refers>> = BTreeMap::new();
            for (range, refers) in names {
                at.entry(*range).or_default().push(refers.clone());
            }
            at
        };
        let (gb, ga) = (grouped(&b), grouped(&a));
        let ranges: BTreeSet<&(usize, usize)> = gb.keys().chain(ga.keys()).collect();
        for range in ranges {
            let (x, y) = (gb.get(range), ga.get(range));
            if x == y {
                continue;
            }
            let described = |refers: Option<&Vec<Refers>>, graph: &Graph| match refers {
                None => said("no name"),
                Some(list) => said(
                    list.iter()
                        .map(|r| r.described(graph))
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
            };
            places.push(Mismatch {
                path: path.to_string(),
                spot: Spot::Byte(range.0),
                expected: described(x, before),
                found: described(y, edited),
            });
        }
    }
    places
}

/// Where the names one definition turned away first differ at HEAD and once edited.
fn turned_away_compared(carry: &Carry, path: &str, b: &DefNames, a: &DefNames) -> Option<Mismatch> {
    let turned = |list: &[(Range<usize>, Vec<DefId>)], carried: bool| {
        let mut out: Vec<(usize, usize, Vec<DefId>)> = list
            .iter()
            .map(|(range, ids)| {
                let range = if carried {
                    carry.range(path, range)
                } else {
                    range.clone()
                };
                (range.start, range.end, ids.clone())
            })
            .collect();
        out.sort();
        out
    };
    let (tb, ta) = (turned(&b.turned_away, true), turned(&a.turned_away, false));
    if tb != ta {
        let at = tb
            .iter()
            .zip(&ta)
            .position(|(x, y)| x != y)
            .unwrap_or(tb.len().min(ta.len()));
        let start = tb.get(at).or(ta.get(at)).map_or(0, |t| t.0);
        return Some(Mismatch {
            path: path.to_string(),
            spot: Spot::Byte(start),
            expected: said(format!("{} names turned away", tb.len())),
            found: said(format!("{} names turned away", ta.len())),
        });
    }
    None
}

/// Each name a module's symbol at HEAD or once edited, but not both, of one definition.
fn module_symbols_compared(carry: &Carry, path: &str, b: &DefNames, a: &DefNames) -> Vec<Mismatch> {
    let mut places = Vec::new();
    let modules = |list: &[Range<usize>], carried: bool| {
        let mut out: Vec<(usize, usize)> = list
            .iter()
            .map(|range| {
                let range = if carried {
                    carry.range(path, range)
                } else {
                    range.clone()
                };
                (range.start, range.end)
            })
            .collect();
        out.sort();
        out
    };
    let (mb, ma) = (
        modules(&b.module_symbols, true),
        modules(&a.module_symbols, false),
    );
    if mb != ma {
        let (sb, sa): (BTreeSet<_>, BTreeSet<_>) = (mb.iter().collect(), ma.iter().collect());
        for range in sb.symmetric_difference(&sa) {
            let yes = said("a module's symbol");
            let no = said("no module's symbol");
            let (expected, found) = if sb.contains(range) {
                (yes, no)
            } else {
                (no, yes)
            };
            places.push(Mismatch {
                path: path.to_string(),
                spot: Spot::Byte(range.0),
                expected,
                found,
            });
        }
    }
    places
}

/// What the read-back is given.
pub(crate) struct ReadBack<'a> {
    pub(crate) tree: &'a Tree<'a>,
    /// The edited bytes of each file that holds an edit.
    pub(crate) edited: &'a BTreeMap<String, Vec<u8>>,
    /// Sorted by path then start.
    pub(crate) edits: &'a [Edit],
    /// The definitions renamed: the target, or each member of its family.
    pub(crate) renamed: &'a [DefId],
    pub(crate) old: &'a str,
    pub(crate) new: &'a str,
    /// The file budget, in seconds.
    pub(crate) seconds: f64,
}

/// What a definition of a file that holds an edit is to the read-back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The target, or a member of its family.
    Renamed,
    /// Inside a renamed definition.
    Inside,
    /// It holds an edit; `excepted` when it falls under the first exception, `export`
    /// when an edit it holds is an export entry.
    Holds { excepted: bool, export: bool },
    /// None of these.
    Other,
}

/// The read-back: HEAD's files that hold an edit matched with their edited bytes by the
/// step that reads a commit, nothing stored. It passes when every edited file parses as
/// HEAD's did; every definition continues the one at its place, surely or by a guess
/// ([`link`]), and none is deleted or created; each renamed definition is `renamed`, and
/// each inside one `moved_with_parent`, each with at most `references_updated` beside
/// it ([`event_rule`]); every other definition that holds
/// an edit is exactly `references_updated`, or, under one of the two exceptions, exactly
/// `body_changed` or `identifiers_changed`; every other definition has no event; and the
/// export entries of each file with an export edit are HEAD's with those edited
/// replaced. Its answer is the addresses, without ordinals, sorted, of the definitions
/// that read as changed under the first exception: at HEAD they hold an identifier leaf
/// spelled as the old name that is no edit, or one spelled as the new name. A file or a
/// match over the file budget is the error.
pub(crate) fn read_back(r: &ReadBack) -> Result<Result<Vec<String>, CheckFailure>, Error> {
    let mut by_path: BTreeMap<&str, Vec<&Edit>> = BTreeMap::new();
    for edit in r.edits {
        by_path.entry(&edit.path).or_default().push(edit);
    }
    let paths: Vec<&str> = by_path.keys().copied().collect();
    let (heads, editeds) = parsed_both(r, &paths)?;

    // A file the edits keep from parsing is read no further.
    let mut places = syntax_errors(&paths, &heads, &editeds, &by_path);
    if !places.is_empty() {
        return Ok(Err(CheckFailure {
            check: Check::ReadBack,
            reason: None,
            places,
        }));
    }

    let roles = roles(r, &paths, &heads, &by_path);
    places.extend(
        exports(r, &paths, &heads, &editeds, &by_path).map_err(|p| over_budget(&p, r.seconds))?,
    );

    let (old, new) = sides(&paths, heads, editeds);
    let matching = match_commit(&old, &new).map_err(|e| match e {
        MatchError::OverBudget { path } => over_budget(&path, r.seconds),
    })?;

    let (judged, changed) = judged(&matching, &old, &new, &roles);
    places.extend(judged);
    for &(file, index) in &matching.deleted {
        let side = &old.files[file];
        places.push(Mismatch {
            path: side.path.clone(),
            spot: Spot::Line(side.parsed.defs().defs[index].start_line),
            expected: said("the definition continued"),
            found: said("it deleted"),
        });
    }
    if !places.is_empty() {
        return Ok(Err(CheckFailure {
            check: Check::ReadBack,
            reason: None,
            places,
        }));
    }
    Ok(Ok(changed.into_iter().collect()))
}

/// Each file of `paths` parsed within the file budget: HEAD's bytes, then the edited.
fn parsed_both<'a>(
    r: &ReadBack<'a>,
    paths: &[&str],
) -> Result<(Vec<ParsedFile<'a>>, Vec<ParsedFile<'a>>), Error> {
    let tree = r.tree;
    let file_of: BTreeMap<&str, usize> = tree
        .deps
        .files
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.as_str(), i))
        .collect();
    let mut heads = Vec::with_capacity(paths.len());
    let mut editeds = Vec::with_capacity(paths.len());
    for path in paths {
        let file = file_of[path];
        let head = parse_file(
            tree.language,
            tree.parsed[file].source(),
            Budget::seconds(r.seconds),
        )
        .map_err(|_| over_budget(path, r.seconds))?;
        let edited = parse_file(tree.language, &r.edited[*path], Budget::seconds(r.seconds))
            .map_err(|_| over_budget(path, r.seconds))?;
        heads.push(head);
        editeds.push(edited);
    }
    Ok((heads, editeds))
}

/// A place at the first edit of each file that parsed at HEAD and no longer parses.
fn syntax_errors(
    paths: &[&str],
    heads: &[ParsedFile],
    editeds: &[ParsedFile],
    by_path: &BTreeMap<&str, Vec<&Edit>>,
) -> Vec<Mismatch> {
    let mut places = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let partial = |p: &ParsedFile| p.defs().defs.first().is_some_and(|m| m.partial);
        if partial(&editeds[i]) && !partial(&heads[i]) {
            places.push(Mismatch {
                path: path.to_string(),
                spot: Spot::Byte(by_path[path][0].range.start),
                expected: said("a file that parses"),
                found: said("a syntax error"),
            });
        }
    }
    places
}

/// The two sides the matcher is given: HEAD's files, with made-up lineages, and the edited.
fn sides<'a>(
    paths: &[&str],
    heads: Vec<ParsedFile<'a>>,
    editeds: Vec<ParsedFile<'a>>,
) -> (Side<'a>, Side<'a>) {
    let mut old = Side { files: Vec::new() };
    let mut new = Side { files: Vec::new() };
    for (i, (head, edited)) in heads.into_iter().zip(editeds).enumerate() {
        let lineages = (0..head.defs().defs.len()).map(|j| lineage(i, j)).collect();
        old.files.push(SideFile {
            path: paths[i].to_string(),
            parsed: head,
            lineages,
        });
        new.files.push(SideFile {
            path: paths[i].to_string(),
            parsed: edited,
            lineages: Vec::new(),
        });
    }
    (old, new)
}

/// The places where a new definition breaks [`link`] or [`event_rule`], and those read as changed.
fn judged(
    matching: &Matching,
    old: &Side,
    new: &Side,
    roles: &BTreeMap<(usize, usize), Role>,
) -> (Vec<Mismatch>, BTreeSet<String>) {
    let mut places = Vec::new();
    let mut changed = BTreeSet::new();
    for outcome in &matching.outcomes {
        let file = &new.files[outcome.file];
        let def = &file.parsed.defs().defs[outcome.index];
        let at = |expected: Vec<Piece>, found: Vec<Piece>| Mismatch {
            path: file.path.clone(),
            spot: Spot::Line(def.start_line),
            expected,
            found,
        };
        match link(&outcome.origin, (outcome.file, outcome.index)) {
            Link::Right => {}
            Link::Elsewhere(old_file, old_index) => {
                let other = &old.files[old_file];
                places.push(at(
                    said("the definition at its place continued"),
                    said(format!(
                        "{} continued",
                        address(&other.path, &other.parsed.defs().defs[old_index].name)
                    )),
                ));
                continue;
            }
            Link::Created => {
                places.push(at(
                    said("the definition at its place continued"),
                    said("a new definition"),
                ));
                continue;
            }
        }
        let kinds: Vec<EventKind> = outcome.events.iter().map(|e| e.kind).collect();
        let role = roles
            .get(&(outcome.file, outcome.index))
            .copied()
            .unwrap_or(Role::Other);
        if let Role::Holds { excepted: true, .. } = role
            && changed_body(&kinds)
        {
            changed.insert(without_ordinals(&address(&file.path, &def.name)));
        }
        let (right, expected) = event_rule(role, &kinds);
        if !right {
            let found = if kinds.is_empty() {
                "no event".to_string()
            } else {
                kinds
                    .iter()
                    .map(|k| k.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            places.push(at(said(expected), said(found)));
        }
    }
    (places, changed)
}

/// Whether `kinds` are exactly one change of the body: `body_changed` or
/// `identifiers_changed`.
fn changed_body(kinds: &[EventKind]) -> bool {
    kinds == [EventKind::BodyChanged] || kinds == [EventKind::IdentifiersChanged]
}

/// The event rule: whether the events `kinds` of a definition linked to the one at its
/// place are what its `role` allows, and what that is, in words.
fn event_rule(role: Role, kinds: &[EventKind]) -> (bool, &'static str) {
    let only = |wanted: EventKind| {
        kinds.contains(&wanted)
            && kinds
                .iter()
                .all(|k| *k == wanted || *k == EventKind::ReferencesUpdated)
            && kinds.len() <= 2
    };
    match role {
        Role::Renamed => (
            only(EventKind::Renamed),
            "renamed, with at most references_updated",
        ),
        Role::Inside => (
            only(EventKind::MovedWithParent),
            "moved_with_parent, with at most references_updated",
        ),
        Role::Holds { excepted, export } => (
            kinds == [EventKind::ReferencesUpdated]
                || ((excepted || export) && changed_body(kinds)),
            if excepted || export {
                "references_updated, body_changed or identifiers_changed"
            } else {
                "references_updated"
            },
        ),
        Role::Other => (kinds.is_empty(), "no event"),
    }
}

/// How the origin of a new definition stands against the read-back's first rule.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Link {
    /// It continues the old definition at its place, as the rule asks.
    Right,
    /// It continues the old definition at this other place, by file and index.
    Elsewhere(usize, usize),
    /// It continues none.
    Created,
}

/// How `origin`, that of the new definition at `place` (its file and index), stands: it
/// must continue the old definition at the same place, surely or by a guess. A guess
/// reaches only a definition whose full name changed, as the matcher links surely every
/// definition whose path and name are on both sides before it guesses; and the events
/// of a guessed pair are computed from its content with its own rename, as those of a
/// sure one, so the event rules judge it in full. A guessed pair records no rename: when
/// no sure link shows the rename, the definitions that hold an edit read as changed, and
/// the rename is refused.
fn link(origin: &Origin, place: (usize, usize)) -> Link {
    match origin {
        Origin::Continues {
            old_file,
            old_index,
            ..
        } if (*old_file, *old_index) == place => Link::Right,
        Origin::Continues {
            old_file,
            old_index,
            ..
        } => Link::Elsewhere(*old_file, *old_index),
        Origin::Created { .. } => Link::Created,
    }
}

/// A lineage made up for the definition at `index` of the `file`th file of the old side:
/// distinct for each definition, stored nowhere.
fn lineage(file: usize, index: usize) -> LineageId {
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&(file as u64).to_be_bytes());
    id[8..].copy_from_slice(&(index as u64).to_be_bytes());
    LineageId(id)
}

/// What each definition of the files that hold an edit is to the read-back, by its file
/// among `paths` and its index; a definition not given is [`Role::Other`].
fn roles(
    r: &ReadBack,
    paths: &[&str],
    heads: &[ParsedFile],
    by_path: &BTreeMap<&str, Vec<&Edit>>,
) -> BTreeMap<(usize, usize), Role> {
    let tree = r.tree;
    let side_of: BTreeMap<&str, usize> = paths.iter().enumerate().map(|(i, p)| (*p, i)).collect();
    let mut roles = BTreeMap::new();
    let mut renamed: BTreeSet<(usize, usize)> = BTreeSet::new();
    for &d in r.renamed {
        let (file, index) = tree.at(d);
        if let Some(&side) = side_of.get(tree.deps.files[file].0.as_str()) {
            renamed.insert((side, index));
        }
    }
    for (side, head) in heads.iter().enumerate() {
        let defs = &head.defs().defs;
        let path = paths[side];
        let file = tree
            .deps
            .files
            .iter()
            .position(|(p, _)| p == path)
            .expect("a file that holds an edit is read");
        let edited: BTreeSet<(usize, usize)> = by_path[path]
            .iter()
            .map(|e| (e.range.start, e.range.end))
            .collect();
        // The holders of each edit, and of each leaf of the first exception.
        let mut holds: BTreeMap<usize, (bool, bool)> = BTreeMap::new();
        for edit in &by_path[path] {
            let owner = head.owner_of(edit.range.start).unwrap_or(0);
            let slot = holds.entry(owner).or_default();
            slot.1 |= edit.kind == EditKind::Export;
        }
        let source = head.source();
        let mut excepted: BTreeSet<usize> = BTreeSet::new();
        for &(start, end) in tree.leaves_in(file) {
            let bytes = &source[start..end];
            let unedited_old = bytes == r.old.as_bytes() && !edited.contains(&(start, end));
            if unedited_old || bytes == r.new.as_bytes() {
                excepted.insert(head.owner_of(start).unwrap_or(0));
            }
        }
        for index in 0..defs.len() {
            let mut up = container(defs, index);
            let mut inside = false;
            while let Some(c) = up {
                if renamed.contains(&(side, c)) {
                    inside = true;
                    break;
                }
                up = container(defs, c);
            }
            let role = if renamed.contains(&(side, index)) {
                Role::Renamed
            } else if inside {
                Role::Inside
            } else if let Some(&(_, export)) = holds.get(&index) {
                Role::Holds {
                    excepted: excepted.contains(&index),
                    export,
                }
            } else {
                Role::Other
            };
            roles.insert((side, index), role);
        }
    }
    roles
}

/// The places where the export entries of a file with an export edit, as the language's
/// query captures them in the edited file, are not HEAD's with those edited replaced by
/// the new name; the path of a file over its budget is the error.
fn exports(
    r: &ReadBack,
    paths: &[&str],
    heads: &[ParsedFile],
    editeds: &[ParsedFile],
    by_path: &BTreeMap<&str, Vec<&Edit>>,
) -> Result<Vec<Mismatch>, String> {
    let Some(query) = &r.tree.config.exports else {
        return Ok(Vec::new());
    };
    let carry = Carry::new(r.edits, r.old, r.new);
    let mut places = Vec::new();
    for (side, path) in paths.iter().enumerate() {
        let edits = &by_path[path];
        if !edits.iter().any(|e| e.kind == EditKind::Export) {
            continue;
        }
        let exported: BTreeSet<(usize, usize)> = edits
            .iter()
            .filter(|e| e.kind == EditKind::Export)
            .map(|e| (e.range.start, e.range.end))
            .collect();
        let head = &heads[side];
        let edited = &editeds[side];
        let entries =
            |file: &ParsedFile| file.captured(query, "entry").map_err(|_| path.to_string());
        let expected: Vec<(Range<usize>, Vec<u8>)> = entries(head)?
            .into_iter()
            .map(|range| {
                let text = if exported.contains(&(range.start, range.end)) {
                    r.new.as_bytes().to_vec()
                } else {
                    head.source()[range.clone()].to_vec()
                };
                (carry.range(path, &range), text)
            })
            .collect();
        let found: Vec<(Range<usize>, Vec<u8>)> = entries(edited)?
            .into_iter()
            .map(|range| (range.clone(), edited.source()[range].to_vec()))
            .collect();
        if expected != found {
            let at = expected
                .iter()
                .zip(&found)
                .position(|(x, y)| x != y)
                .unwrap_or(expected.len().min(found.len()));
            let start = expected
                .get(at)
                .or(found.get(at))
                .map_or(0, |(range, _)| range.start);
            let listed = |entries: &[(Range<usize>, Vec<u8>)]| {
                said(format!(
                    "the entries {}",
                    entries
                        .iter()
                        .map(|(_, text)| String::from_utf8_lossy(text).into_owned())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            };
            places.push(Mismatch {
                path: path.to_string(),
                spot: Spot::Byte(start),
                expected: listed(&expected),
                found: listed(&found),
            });
        }
    }
    Ok(places)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(path: &str, range: Range<usize>) -> Edit {
        Edit {
            path: path.to_string(),
            range,
            kind: EditKind::Use,
        }
    }

    #[test]
    fn the_edits_are_applied_and_positions_carried() {
        let head: BTreeMap<String, Vec<u8>> = [("a.x".to_string(), b"f(f) g f".to_vec())]
            .into_iter()
            .collect();
        let edits = [edit("a.x", 0..1), edit("a.x", 2..3), edit("a.x", 7..8)];
        let edited = apply(&head, &edits, "f", "run");
        assert_eq!(edited["a.x"], b"run(run) g run".to_vec());
        let carry = Carry::new(&edits, "f", "run");
        // Before, at, and after an edit; and a file with none.
        assert_eq!(carry.range("a.x", &(0..1)), 0..3);
        assert_eq!(carry.range("a.x", &(2..3)), 4..7);
        assert_eq!(carry.byte("a.x", 3), 7);
        assert_eq!(carry.range("a.x", &(5..6)), 9..10);
        assert_eq!(carry.range("a.x", &(7..8)), 11..14);
        assert_eq!(carry.range("b.x", &(7..8)), 7..8);
        // A range that holds an edit grows with it.
        assert_eq!(carry.range("a.x", &(0..4)), 0..8);
    }

    /// A new name shorter than the old, two edits on one line, after text of several
    /// bytes a character.
    #[test]
    fn positions_are_carried_by_a_shorter_name_after_wide_text() {
        let head: BTreeMap<String, Vec<u8>> =
            [("a.x".to_string(), "é run(run) x".as_bytes().to_vec())]
                .into_iter()
                .collect();
        let edits = [edit("a.x", 3..6), edit("a.x", 7..10)];
        let edited = apply(&head, &edits, "run", "f");
        assert_eq!(edited["a.x"], "é f(f) x".as_bytes().to_vec());
        let carry = Carry::new(&edits, "run", "f");
        // The wide character and the blank before the first edit stay.
        assert_eq!(carry.range("a.x", &(0..2)), 0..2);
        assert_eq!(carry.byte("a.x", 2), 2);
        // Each edit, and what is between and after them, moves back by two a time.
        assert_eq!(carry.range("a.x", &(3..6)), 3..4);
        assert_eq!(carry.byte("a.x", 6), 4);
        assert_eq!(carry.range("a.x", &(7..10)), 5..6);
        assert_eq!(carry.byte("a.x", 10), 6);
        assert_eq!(carry.range("a.x", &(12..13)), 8..9);
        assert_eq!(&edited["a.x"][8..9], b"x");
        // A range that holds both edits shrinks with them.
        assert_eq!(carry.range("a.x", &(3..11)), 3..7);
    }

    #[test]
    #[should_panic(expected = "is not the old name")]
    fn an_edit_whose_bytes_are_not_the_old_name_stops() {
        let head: BTreeMap<String, Vec<u8>> =
            [("a.x".to_string(), b"g".to_vec())].into_iter().collect();
        apply(&head, &[edit("a.x", 0..1)], "f", "run");
    }

    #[test]
    fn a_link_to_the_definition_at_its_place_is_accepted_sure_or_guessed() {
        let continues = |old_file, old_index, guess| Origin::Continues {
            old_file,
            old_index,
            guess,
        };
        // To the definition at its place, surely or by a guess.
        assert_eq!(link(&continues(0, 2, None), (0, 2)), Link::Right);
        assert_eq!(link(&continues(0, 2, Some(0.8)), (0, 2)), Link::Right);
        // To a definition at another place, surely or by a guess.
        assert_eq!(link(&continues(0, 1, None), (0, 2)), Link::Elsewhere(0, 1));
        assert_eq!(
            link(&continues(1, 2, Some(0.8)), (0, 2)),
            Link::Elsewhere(1, 2)
        );
        assert_eq!(
            link(&Origin::Created { copied_from: None }, (0, 2)),
            Link::Created
        );
    }

    /// A guessed link no longer stands for "something else changed": the content of a
    /// renamed definition is judged by its events, whatever its link. A renamed
    /// definition whose body differs by one more identifier than the rename explains
    /// reads `renamed` with `identifiers_changed`, or with `body_changed`, and fails.
    #[test]
    fn a_renamed_definition_that_differs_by_more_than_the_rename_fails() {
        use EventKind::*;
        for kinds in [
            vec![Renamed, IdentifiersChanged],
            vec![Renamed, BodyChanged],
            vec![IdentifiersChanged],
            vec![],
        ] {
            assert!(!event_rule(Role::Renamed, &kinds).0, "{kinds:?}");
        }
        for kinds in [vec![Renamed], vec![Renamed, ReferencesUpdated]] {
            assert!(event_rule(Role::Renamed, &kinds).0, "{kinds:?}");
        }
        assert_eq!(
            event_rule(Role::Renamed, &[Renamed, IdentifiersChanged]).1,
            "renamed, with at most references_updated"
        );
    }

    fn place(path: &str, range: Range<usize>) -> Place {
        Place {
            path: path.to_string(),
            range,
        }
    }

    fn positions(files: Vec<FilePositions>, implements: Vec<Implements>) -> Positions {
        Positions {
            files,
            off_leaf: 0,
            definitions: Vec::new(),
            implements,
        }
    }

    fn at_head(positions: Positions) -> TreePositions {
        TreePositions {
            indexer: sorcerer_leyline_deps::IndexerId {
                name: "fake".to_string(),
                version: "0".to_string(),
                mode: "isolated".to_string(),
            },
            positions,
            not_covered: Vec::new(),
        }
    }

    fn named(path: &str, names: Vec<(Range<usize>, What)>) -> FilePositions {
        FilePositions {
            path: path.to_string(),
            names: names
                .into_iter()
                .map(|(range, what)| sorcerer_leyline_deps::NameAt { range, what })
                .collect(),
        }
    }

    fn nothing_told() -> Told {
        Told {
            places: BTreeSet::new(),
            own: BTreeSet::new(),
        }
    }

    #[test]
    fn a_relation_from_no_place_fails_the_check() {
        let relation = |from: Vec<Place>, to: What| Implements { from, to };
        let to = What::Defined(vec![place("a.x", 10..13)]);
        let head = at_head(positions(Vec::new(), Vec::new()));
        // A relation from no place, going to a place of the tree: failed there.
        let edited = positions(Vec::new(), vec![relation(Vec::new(), to.clone())]);
        let failure = indexed_again(&head, &edited, &[], "f", "g", &nothing_told()).unwrap_err();
        assert_eq!(
            failure.message(&|_, byte| byte as u32),
            "leyline: the rename fails the check indexed again; nothing written\n  \
             a.x:10  expected no such relation, found implements the symbol defined at a.x:10"
        );
        // Going outside: failed by its count.
        let outside = What::Outside("lib Base#".to_string());
        let edited = positions(Vec::new(), vec![relation(Vec::new(), outside)]);
        let failure = indexed_again(&head, &edited, &[], "f", "g", &nothing_told()).unwrap_err();
        assert_eq!(
            failure.message(&|_, byte| byte as u32),
            "leyline: the rename fails the check indexed again: relations from no place of \
             the tree differ: 1; nothing written"
        );
    }

    /// At a told place of a file the engine does not read, HEAD's index gives a member of
    /// the target and another symbol; on the edited tree the member's name is no longer
    /// resolved (a local), and the other is compared.
    #[test]
    fn a_name_at_a_told_place_that_gives_no_member_is_compared() {
        let member = What::Defined(vec![place("a.x", 4..5)]);
        let other = What::Defined(vec![place("c.x", 0..5)]);
        let told = Told {
            places: [place("s.x", 0..5)].into_iter().collect(),
            own: [place("a.x", 4..5)].into_iter().collect(),
        };
        let head = at_head(positions(
            vec![named(
                "s.x",
                vec![(0..5, member.clone()), (0..5, other.clone())],
            )],
            Vec::new(),
        ));
        // The other name says the same: the check passes.
        let same = positions(
            vec![named(
                "s.x",
                vec![(0..5, What::Local(1)), (0..5, other.clone())],
            )],
            Vec::new(),
        );
        assert_eq!(indexed_again(&head, &same, &[], "f", "g", &told), Ok(()));
        // The other name's meaning differs: the check fails at the place.
        let differs = positions(
            vec![named(
                "s.x",
                vec![(0..5, What::Local(1)), (0..5, What::Local(2))],
            )],
            Vec::new(),
        );
        let failure = indexed_again(&head, &differs, &[], "f", "g", &told).unwrap_err();
        assert_eq!(failure.places.len(), 1, "{failure:?}");
        assert_eq!(failure.places[0].path, "s.x");
    }

    #[test]
    fn a_message_names_ten_places_by_path_then_line() {
        let places = (0..12)
            .rev()
            .map(|i| Mismatch {
                path: if i % 2 == 0 { "b.x" } else { "a.x" }.to_string(),
                spot: Spot::Line(i + 1),
                expected: said("this"),
                found: said("that"),
            })
            .collect();
        let failure = CheckFailure {
            check: Check::ResolvedAgain,
            reason: None,
            places,
        };
        let message = failure.message(&|_, _| 0);
        let lines: Vec<&str> = message.lines().collect();
        assert_eq!(
            lines[0],
            "leyline: the rename fails the check resolved again; nothing written"
        );
        assert_eq!(lines[1], "  a.x:2  expected this, found that");
        assert_eq!(lines[6], "  a.x:12  expected this, found that");
        assert_eq!(lines[7], "  b.x:1  expected this, found that");
        assert_eq!(lines[10], "  b.x:7  expected this, found that");
        assert_eq!(lines[11], "  and 2 more");
        assert_eq!(lines.len(), 12);
    }
}
