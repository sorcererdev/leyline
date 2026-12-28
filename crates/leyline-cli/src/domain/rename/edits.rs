//! The edits of a rename (structural rename design, decisions 1, 2, 3 and 5): every byte
//! range of HEAD's files that holds the old name and is to hold the new one, taken from
//! the index, for the target or for each member of a method's family, and the refusals
//! that come before any of them is used.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_deps::domain::config::DepsConfig;
use sorcerer_leyline_deps::domain::exports::top_level_binding;
use sorcerer_leyline_deps::domain::graph::{DefId, Use};
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::positions::{Place, Positions, What};
use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::extract::Definition;
use sorcerer_leyline_lang::domain::members::{container, own_name};
use sorcerer_leyline_lang::domain::parsed::{ImportStatement, Imported, ParsedFile};
use sorcerer_leyline_lang::domain::registry::Language;

use crate::cli::render::clean;
use crate::domain::rename::family::{self, Base};

/// The most places a refusal names, each on a line of its own.
const NAMED: usize = 10;

/// A range of a file of the tree, by the file's index in its files.
type InFile = (usize, Range<usize>);

/// One place to rewrite: `range` of `path` at HEAD, whose bytes are the old name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub(crate) path: String,
    pub(crate) range: Range<usize>,
    pub(crate) kind: EditKind,
}

/// What an edit is: a definition's own name; a use, or an occurrence the index calls a
/// definition that is none of the engine's; a name an import statement imports; the
/// alias of an import clause spelled as the old name; an entry of an export list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EditKind {
    OwnName,
    Use,
    Import,
    Alias,
    Export,
}

/// Why a rename is refused. Each carries what its message names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The target is a module.
    Module { address: String },
    /// The target is of a kind a rename does not take.
    Kind { address: String, kind: String },
    /// The new name is not an identifier.
    NotIdentifier { new: String },
    /// The new name is the old one.
    SameName { address: String, new: String },
    /// The old name (`old`) or the new one is a name the language itself calls.
    Called { name: String, old: bool },
    /// The target is a method, and the language gives no way to read a class's bases.
    NoBases { address: String, language: String },
    /// A member of the family implements `symbol`, outside the repository.
    Outside { member: String, symbol: String },
    /// The index puts a symbol related to `member` where the graph has no definition: at
    /// each of `at`, a path and its line when the engine reads the file, sorted; or, with
    /// `at` empty, nowhere.
    Unplaced {
        member: String,
        at: Vec<(String, Option<u32>)>,
    },
    /// The class that holds `member`, or a class of the repository above it, names
    /// `base`, which is not settled.
    Unsettled {
        class: String,
        base: String,
        member: String,
    },
    /// The class that holds `member`, or a class of the repository above it, names
    /// `base`, which is settled on definitions of which those of `on` are no class.
    NoClass {
        class: String,
        base: String,
        on: Vec<String>,
        member: String,
    },
    /// A stub the indexer is shown, and the engine does not read, is beside the
    /// target's file.
    Stub { stub: String, path: String },
    /// The indexer did not read the target's file, for `why`.
    NotCovered { path: String, why: String },
    /// Files that hold an edit differ from HEAD in the working folder, are missing from
    /// it, or are symbolic links or reached through one; each list sorted.
    Folder {
        differ: Vec<String>,
        missing: Vec<String>,
        links: Vec<String>,
    },
    /// The new name is the own name of `other`, in the container of `beside`, the
    /// target or a member of its family.
    Taken {
        new: String,
        other: String,
        beside: String,
    },
    /// The target is at the top of the module `path`, and the new name is bound there.
    Bound { new: String, path: String },
    /// These files hold an edit and import something under the new name; sorted.
    Imported { new: String, paths: Vec<String> },
    /// Two edits of the file `path` overlap: a fault of what found them.
    Overlap {
        path: String,
        first: Range<usize>,
        second: Range<usize>,
    },
}

impl Refusal {
    /// The message of the refusal, `leyline: ` first.
    pub(crate) fn message(&self) -> String {
        let text = match self {
            Refusal::Module { address } => format!(
                "{} is a module; rename renames a function, a class, a constant or a method",
                clean(address)
            ),
            Refusal::Kind { address, kind } => format!(
                "{} is a {}; rename renames a function, a class, a constant or a method",
                clean(address),
                clean(kind)
            ),
            Refusal::NotIdentifier { new } => {
                format!("{} is not an identifier", clean(&format!("{new:?}")))
            }
            Refusal::SameName { address, new } => {
                format!("{} is already named {}", clean(address), clean(new))
            }
            Refusal::Called { name, old } => Self::called(name, *old),
            Refusal::NoBases { address, language } => Self::no_bases(address, language),
            Refusal::Outside { member, symbol } => format!(
                "{} implements {}, outside the repository: its family is not renamed",
                clean(member),
                clean(symbol)
            ),
            Refusal::Unplaced { member, at } => Self::unplaced(member, at),
            Refusal::Unsettled {
                class,
                base,
                member,
            } => Self::unsettled(class, base, member),
            Refusal::NoClass {
                class,
                base,
                on,
                member,
            } => Self::no_class(class, base, on, member),
            Refusal::Stub { stub, path } => format!(
                "{} is a stub beside {}: the index resolves its names through the stub, \
                 which the engine does not read",
                clean(stub),
                clean(path)
            ),
            Refusal::NotCovered { path, why } => format!(
                "the indexer did not read {}, the target's file ({}): the index says \
                 nothing of it",
                clean(path),
                clean(why)
            ),
            Refusal::Folder {
                differ,
                missing,
                links,
            } => Self::folder(differ, missing, links),
            Refusal::Taken { new, other, beside } => format!(
                "{} is already the own name of {}, in the container of {}",
                clean(new),
                clean(other),
                clean(beside)
            ),
            Refusal::Bound { new, path } => format!(
                "{} is already bound at the top of {}",
                clean(new),
                clean(path)
            ),
            Refusal::Imported { new, paths } => Self::imported(new, paths),
            Refusal::Overlap {
                path,
                first,
                second,
            } => Self::overlap(path, first, second),
        };
        // A refusal of several lines prefixes each, as every other message does.
        text.lines()
            .map(|line| format!("leyline: {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The text of a refusal for a name the language itself calls, old or new.
    fn called(name: &str, old: bool) -> String {
        if old {
            format!(
                "{} is a name the language itself calls: a definition of that name is not \
                 renamed",
                clean(name)
            )
        } else {
            format!(
                "{} is a name the language itself calls: no definition is renamed to it",
                clean(name)
            )
        }
    }

    /// The text of a refusal for a method whose language cannot read a class's bases.
    fn no_bases(address: &str, language: &str) -> String {
        format!(
            "{} is a method, and the {} language data gives no way to read a class's \
             bases: its family cannot be worked out, and no method of the language is \
             renamed",
            clean(address),
            clean(language)
        )
    }

    /// The lines of a refusal for related symbols where the engine reads no definition.
    fn unplaced(member: &str, at: &[(String, Option<u32>)]) -> String {
        if at.is_empty() {
            return format!(
                "the index relates {} to a symbol where the engine reads no definition: its \
                 family cannot be worked out",
                clean(member)
            );
        }
        let mut lines: Vec<String> = at
            .iter()
            .take(NAMED)
            .map(|(path, line)| {
                let place = match line {
                    Some(line) => format!("{}:{line}", clean(path)),
                    None => clean(path),
                };
                format!(
                    "the index relates {} to a symbol at {place}, where the engine \
                     reads no definition: its family cannot be worked out",
                    clean(member)
                )
            })
            .collect();
        if at.len() > NAMED {
            lines.push(format!("and {} more", at.len() - NAMED));
        }
        lines.join("\n")
    }

    /// The text of a refusal for a base `class` names that is not settled.
    fn unsettled(class: &str, base: &str, member: &str) -> String {
        format!(
            "{} names the base {}, which is not settled: what {} implements cannot be \
             worked out",
            clean(class),
            clean(base),
            clean(member)
        )
    }

    /// The text of a refusal for a base `class` names that is settled on no class.
    fn no_class(class: &str, base: &str, on: &[String], member: &str) -> String {
        format!(
            "{} names the base {}, which is settled on {}, no class: what {} implements \
             cannot be worked out",
            clean(class),
            clean(base),
            if on.is_empty() {
                "nothing".to_string()
            } else {
                listed(on)
            },
            clean(member)
        )
    }

    /// The lines of a refusal for files to be edited that differ from HEAD in the folder.
    fn folder(differ: &[String], missing: &[String], links: &[String]) -> String {
        let mut lines = Vec::new();
        if !differ.is_empty() {
            lines.push(format!(
                "these files to be edited differ from HEAD in the working folder: {}",
                listed(differ)
            ));
        }
        if !missing.is_empty() {
            lines.push(format!(
                "these files to be edited are missing from the working folder: {}",
                listed(missing)
            ));
        }
        if !links.is_empty() {
            lines.push(format!(
                "these files to be edited are symbolic links, or are reached \
                 through one, in the working folder: {}",
                listed(links)
            ));
        }
        lines.join("\n")
    }

    /// The lines of a refusal for files to be edited that import something under `new`.
    fn imported(new: &str, paths: &[String]) -> String {
        paths
            .iter()
            .map(|path| format!("{} imports something under {}", clean(path), clean(new)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The text of a refusal for two edits of `path` that overlap.
    fn overlap(path: &str, first: &Range<usize>, second: &Range<usize>) -> String {
        format!(
            "two edits overlap in {}, at bytes {}..{} and {}..{}: nothing is edited",
            clean(path),
            first.start,
            first.end,
            second.start,
            second.end
        )
    }
}

/// `paths`, made safe, joined with `, `.
fn listed(paths: &[String]) -> String {
    paths
        .iter()
        .map(|p| clean(p))
        .collect::<Vec<_>>()
        .join(", ")
}

/// HEAD's files of one language, as the edits read them.
pub(crate) struct Tree<'a> {
    pub(crate) language: &'static Language,
    pub(crate) config: &'a DepsConfig,
    /// The language's dependency half at HEAD: the files the engine reads, by path, and
    /// the graph.
    pub(crate) deps: &'a TreeDeps,
    /// Index for index with `deps.files`.
    pub(crate) parsed: &'a [ParsedFile<'a>],
    /// What the index says by position.
    pub(crate) positions: &'a Positions,
    /// Each file's import statements, index for index with `deps.files`.
    imports: Vec<Vec<ImportStatement>>,
    /// Each file's export-list entries, by start; none when the language gives no
    /// export list.
    entries: Vec<Vec<Range<usize>>>,
    /// Each file's identifier leaves, by start then end: the names of every definition's
    /// nodes, import statements included, and every own name.
    leaves: Vec<BTreeSet<(usize, usize)>>,
    /// Each file's bases of classes, by start; none when the language gives no query of
    /// them.
    pub(crate) bases: Vec<Vec<Base>>,
}

impl<'a> Tree<'a> {
    /// The tree, with each file's import statements, export-list entries, identifier
    /// leaves and bases of classes found. The path of a file that takes longer than its
    /// budget to search fails it.
    pub(crate) fn new(
        language: &'static Language,
        config: &'a DepsConfig,
        deps: &'a TreeDeps,
        parsed: &'a [ParsedFile<'a>],
        positions: &'a Positions,
    ) -> Result<Tree<'a>, String> {
        let rules = config.rules();
        let shape = rules.import_shape();
        let mut imports = Vec::with_capacity(parsed.len());
        let mut entries = Vec::with_capacity(parsed.len());
        let mut leaves = Vec::with_capacity(parsed.len());
        let mut bases = Vec::with_capacity(parsed.len());
        for ((path, _), file) in deps.files.iter().zip(parsed) {
            leaves.push(leaves_of(file).map_err(|_| path.clone())?);
            imports.push(file.import_statements(shape).map_err(|_| path.clone())?);
            entries.push(match &config.exports {
                Some(query) => file.captured(query, "entry").map_err(|_| path.clone())?,
                None => Vec::new(),
            });
            bases.push(match &config.bases {
                Some(query) => family::bases_of(file, query).map_err(|_| path.clone())?,
                None => Vec::new(),
            });
        }
        Ok(Tree {
            language,
            config,
            deps,
            parsed,
            positions,
            imports,
            entries,
            leaves,
            bases,
        })
    }

    /// What the graph has each name of each definition as, by file, start and end.
    fn settled(&self) -> BTreeMap<(usize, usize, usize), &Use> {
        let mut settled = BTreeMap::new();
        for (def, names) in self.deps.graph.defs.iter().zip(&self.deps.graph.names) {
            let written = names.written.iter().map(|(range, u)| (range, u));
            for (range, u) in written.chain(names.hidden_at.iter().zip(&names.hidden)) {
                settled
                    .entry((def.file as usize, range.start, range.end))
                    .or_insert(u);
            }
        }
        settled
    }

    /// The identifier leaves of the file `file`, by start then end.
    pub(crate) fn leaves_in(&self, file: usize) -> &BTreeSet<(usize, usize)> {
        &self.leaves[file]
    }

    /// Whether `start..end` of the file `file` is one of its identifier leaves.
    pub(crate) fn is_leaf(&self, file: usize, start: usize, end: usize) -> bool {
        self.leaves[file].contains(&(start, end))
    }

    /// The file and the index in it of the definition `def` of the graph.
    pub(crate) fn at(&self, def: DefId) -> (usize, usize) {
        let d = &self.deps.graph.defs[def as usize];
        (d.file as usize, d.index as usize)
    }

    /// The definitions of the file `file`.
    fn defs(&self, file: usize) -> &[Definition] {
        &self.parsed[file].defs().defs
    }

    /// The bytes of `range` of the file `file`, if it has them.
    fn bytes(&self, file: usize, range: &Range<usize>) -> Option<&[u8]> {
        self.parsed[file].source().get(range.clone())
    }

    /// What a name at `range` of the file `file` is when it is an edit: an alias or an
    /// imported name inside an import statement, else a use.
    fn kind_at(&self, file: usize, range: &Range<usize>) -> EditKind {
        let statement = self.imports[file]
            .iter()
            .find(|s| s.range.start <= range.start && range.end <= s.range.end);
        match statement {
            Some(s) if s.imported.iter().any(|c| c.alias.as_ref() == Some(range)) => {
                EditKind::Alias
            }
            Some(_) => EditKind::Import,
            None => EditKind::Use,
        }
    }

    /// The import clause with an alias whose whole bytes are `range` of the file `file`.
    fn aliased_clause(&self, file: usize, range: &Range<usize>) -> Option<&Imported> {
        self.imports[file]
            .iter()
            .flat_map(|s| &s.imported)
            .find(|c| c.alias.is_some() && c.range == *range)
    }

    /// Whether the definition at `index` of the file `file` is of a container kind, by
    /// the language's data: a class.
    pub(crate) fn is_container(&self, file: usize, index: usize) -> bool {
        index > 0
            && self
                .language
                .config
                .containers
                .contains(&self.defs(file)[index].kind)
    }

    /// Whether the definition at `index` of the file `file` is a method, by the kinds the
    /// language's data gives a rename: of the kind of one, or of the kind of a function
    /// with a container of a container kind.
    pub(crate) fn is_method(&self, file: usize, index: usize) -> bool {
        let defs = self.defs(file);
        let kind = Some(&defs[index].kind);
        let kinds = &self.config.rename;
        kind == kinds.method.as_ref()
            || (kind == kinds.function.as_ref()
                && container(defs, index).is_some_and(|c| self.is_container(file, c)))
    }
}

/// The identifier leaves of `file`, by start then end: the names of every definition's
/// nodes, import statements included, and every own name.
pub(crate) fn leaves_of(file: &ParsedFile) -> Result<BTreeSet<(usize, usize)>, OverBudget> {
    let mut found = BTreeSet::new();
    for index in 0..file.defs().defs.len() {
        let names = file.names(index, &[])?;
        found.extend(
            names
                .unwrap_or_default()
                .iter()
                .map(|n| (n.range.start, n.range.end)),
        );
        found.extend(
            file.own_name_ranges(index)
                .unwrap_or_default()
                .iter()
                .map(|r| (r.start, r.end)),
        );
    }
    Ok(found)
}

/// Whether `name` is an identifier by the rule `unicode-ident` gives for one: a
/// character that starts an identifier, or the connector `_`, then characters that
/// continue one.
fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || unicode_ident::is_xid_start(c))
        && chars.all(unicode_ident::is_xid_continue)
}

/// What renaming a target does: the family renamed with it, empty when it is no method;
/// the old name; and the edits.
pub(crate) struct Renamed {
    /// The target's own name, without its ordinal.
    pub(crate) old: String,
    /// Sorted by address, then by id.
    pub(crate) family: Vec<DefId>,
    /// Sorted by path then start, none overlapping.
    pub(crate) edits: Vec<Edit>,
    /// The places of the index's occurrences of the target, or of a member of its
    /// family, that are not edits and are listed, and those found that are no whole
    /// name; by path then range, each once.
    pub(crate) unedited: Vec<Unedited>,
}

/// A place the index gives the target, or a member of its family, that is no edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unedited {
    pub(crate) path: String,
    pub(crate) range: Range<usize>,
    pub(crate) left: Left,
}

/// Why such a place is no edit, as the lists give it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Left {
    /// Its bytes are not the old name, or it is no whole name.
    AnotherText,
    /// Its bytes are the old name, and the graph settles it on other definitions.
    AnotherDefinition,
}

/// Whether an occurrence of a member that is no edit is listed, and why: `is_old`, its
/// bytes are the old name; `graph`, what the graph has at its range. One whose bytes are
/// another text and that the graph settles on definitions none of which is a member
/// was read right by the engine, and is not listed.
fn left_as(is_old: bool, graph: Option<&Use>, members: &BTreeSet<DefId>) -> Option<Left> {
    let elsewhere =
        matches!(graph, Some(Use::Defs(ids)) if !ids.iter().any(|d| members.contains(d)));
    match (is_old, elsewhere) {
        (false, true) => None,
        (true, true) => Some(Left::AnotherDefinition),
        (_, false) => Some(Left::AnotherText),
    }
}

/// What renaming `target`, the definitions of the graph that share an address, to `new`
/// does; or why the rename is refused. The refusals of the target and of the names come
/// first, then the family, then the edits are found, of the target or of each member of
/// its family, then the clashes are looked for among them.
pub(crate) fn edits(tree: &Tree, target: &[DefId], new: &str) -> Result<Renamed, Refusal> {
    let first = *target.first().expect("a target has a definition");
    let address = without_ordinals(&tree.deps.graph.defs[first as usize].address);
    for &d in target {
        let (file, index) = tree.at(d);
        if index == 0 {
            return Err(Refusal::Module { address });
        }
        let kind = &tree.defs(file)[index].kind;
        if !tree.config.rename.takes(kind) {
            return Err(Refusal::Kind {
                address,
                kind: kind.clone(),
            });
        }
    }
    let (file, index) = tree.at(first);
    let old = without_ordinals(own_name(tree.defs(file), index));
    if !is_identifier(new) {
        return Err(Refusal::NotIdentifier {
            new: new.to_string(),
        });
    }
    if old == new {
        return Err(Refusal::SameName {
            address,
            new: new.to_string(),
        });
    }
    for (name, is_old) in [(old.as_str(), true), (new, false)] {
        if tree.config.calls(name) {
            return Err(Refusal::Called {
                name: name.to_string(),
                old: is_old,
            });
        }
    }
    let family = family::family(tree, target)?;
    // The target, or each member of its family with those that share its address.
    let mut groups: Vec<Vec<DefId>> = Vec::new();
    if family.is_empty() {
        groups.push(target.to_vec());
    }
    for &d in &family {
        let address = without_ordinals(&tree.deps.graph.defs[d as usize].address);
        match groups.last_mut() {
            Some(group)
                if without_ordinals(&tree.deps.graph.defs[group[0] as usize].address)
                    == address =>
            {
                group.push(d)
            }
            _ => groups.push(vec![d]),
        }
    }
    let mut places = BTreeMap::new();
    for group in &groups {
        for (place, kind) in found(tree, group, &old) {
            let slot = places.entry(place).or_insert(kind);
            if kind == EditKind::OwnName {
                *slot = kind;
            }
        }
    }
    let (edits, dropped) = admit(tree, places, &old)?;
    for group in &groups {
        beside(tree, group, new)?;
    }
    imported(tree, &edits, new)?;
    let members: Vec<DefId> = groups.into_iter().flatten().collect();
    let unedited = unedited(tree, &members, &edits, dropped, &old);
    Ok(Renamed {
        old,
        family,
        edits,
        unedited,
    })
}

/// The places that may be edits, by file, start and end, with what each is: the
/// target's own names; each occurrence of a file the engine reads whose symbol is
/// defined at one of them, when its bytes are the old name, and the leaves of an aliased
/// import clause it covers; each name of a definition of the graph that refers to the
/// target, when its bytes are the old name; each export-list entry of the old name in a
/// module whose top level binds that name to exactly the target. A place found twice
/// keeps the first kind found, own names being found first, then the occurrences.
///
/// An occurrence that is not a definition, at a name of a definition of the graph, is
/// taken only when the graph has that name inside an import statement or referring to
/// the target: a name the engine turned away, or settled elsewhere, is no edit. An
/// occurrence that defines, and one at no name of the graph (an own name, an aliased
/// clause), is taken by the index alone.
fn found(tree: &Tree, target: &[DefId], old: &str) -> BTreeMap<(usize, usize, usize), EditKind> {
    let mut found = BTreeMap::new();
    let mut add = |file: usize, range: &Range<usize>, kind: EditKind| {
        found.entry((file, range.start, range.end)).or_insert(kind);
    };
    let mut own: BTreeSet<Place> = BTreeSet::new();
    for &d in target {
        let (file, index) = tree.at(d);
        for range in tree.parsed[file].own_name_ranges(index).unwrap_or_default() {
            add(file, &range, EditKind::OwnName);
            own.insert(Place {
                path: tree.deps.files[file].0.clone(),
                range,
            });
        }
    }
    let file_of: BTreeMap<&str, usize> = tree
        .deps
        .files
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.as_str(), i))
        .collect();
    let wanted: BTreeSet<DefId> = target.iter().copied().collect();
    let refers = |u: &Use| matches!(u, Use::Defs(ids) if ids.iter().any(|d| wanted.contains(d)));
    let settled = tree.settled();
    let positions = tree.positions;
    let occurrences = positions.files.iter().map(|at| (at, false));
    for (at, defines) in occurrences.chain(positions.definitions.iter().map(|at| (at, true))) {
        // A file the engine does not read holds no edit.
        let Some(&file) = file_of.get(at.path.as_str()) else {
            continue;
        };
        for name in &at.names {
            let What::Defined(places) = &name.what else {
                continue;
            };
            if !places.iter().any(|p| own.contains(p)) {
                continue;
            }
            let graph_has = settled.get(&(file, name.range.start, name.range.end));
            if !defines && graph_has.is_some_and(|u| **u != Use::Binds && !refers(u)) {
                continue;
            }
            if tree.bytes(file, &name.range) == Some(old.as_bytes()) {
                add(file, &name.range, tree.kind_at(file, &name.range));
            } else if let Some(clause) = tree.aliased_clause(file, &name.range) {
                if let Some(last) = clause.path.last() {
                    add(file, last, EditKind::Import);
                }
                if let Some(alias) = &clause.alias {
                    add(file, alias, EditKind::Alias);
                }
            }
        }
    }
    // The names the engine settled on the target, its own lookups among them: a
    // reference to a class is one name, however many implied members follow it.
    for (&(file, start, end), u) in &settled {
        if refers(u) && tree.bytes(file, &(start..end)) == Some(old.as_bytes()) {
            add(file, &(start..end), EditKind::Use);
        }
    }
    for (file, entries) in tree.entries.iter().enumerate() {
        let named: Vec<&Range<usize>> = entries
            .iter()
            .filter(|r| tree.bytes(file, r) == Some(old.as_bytes()))
            .collect();
        if named.is_empty() {
            continue;
        }
        let bound: BTreeSet<DefId> = top_level_binding(tree.deps, file, old)
            .into_iter()
            .collect();
        if bound == wanted {
            for range in named {
                add(file, range, EditKind::Export);
            }
        }
    }
    found
}

/// The edits of `found`: the one place every edit passes through. A place is an edit
/// only when its bytes are exactly the old name and it is a whole name of its file, as
/// the file was parsed: an export-list entry the language's query captured, for an
/// [`EditKind::Export`]; an identifier leaf, for any other kind. Whoever found a place,
/// one that is anything else, such as the old name's letters inside a longer name, is
/// never an edit. Sorted by path then start; edits that overlap refuse the rename.
/// Beside the edits, the places whose bytes are the old name and that are no whole name,
/// by file and range: they are listed with what was not updated.
fn admit(
    tree: &Tree,
    found: BTreeMap<(usize, usize, usize), EditKind>,
    old: &str,
) -> Result<(Vec<Edit>, Vec<InFile>), Refusal> {
    let whole = |file: usize, range: &Range<usize>, kind: EditKind| match kind {
        EditKind::Export => tree.entries[file].contains(range),
        _ => tree.leaves[file].contains(&(range.start, range.end)),
    };
    let mut edits = Vec::new();
    let mut dropped = Vec::new();
    for ((file, start, end), kind) in found {
        if tree.bytes(file, &(start..end)) != Some(old.as_bytes()) {
            continue;
        }
        if !whole(file, &(start..end), kind) {
            dropped.push((file, start..end));
            continue;
        }
        edits.push(Edit {
            path: tree.deps.files[file].0.clone(),
            range: start..end,
            kind,
        });
    }
    edits.sort_by(|a, b| (&a.path, a.range.start).cmp(&(&b.path, b.range.start)));
    apart(&edits)?;
    Ok((edits, dropped))
}

/// The places of the index's occurrences of `members`, in the files the engine reads,
/// that are not `edits`, with `dropped`, the places found that are no whole name; by
/// path then range, each once. An occurrence that is an import clause with an alias whose
/// imported name is an edit, or a use written as such an alias in the clause's file, is
/// right as it stands and left out: the imported name is edited and the alias kept. So
/// is one that [`left_as`] does not list.
fn unedited(
    tree: &Tree,
    members: &[DefId],
    edits: &[Edit],
    dropped: Vec<InFile>,
    old: &str,
) -> Vec<Unedited> {
    let settled = tree.settled();
    let wanted: BTreeSet<DefId> = members.iter().copied().collect();
    let mut own: BTreeSet<Place> = BTreeSet::new();
    for &d in members {
        let (file, index) = tree.at(d);
        for range in tree.parsed[file].own_name_ranges(index).unwrap_or_default() {
            own.insert(Place {
                path: tree.deps.files[file].0.clone(),
                range,
            });
        }
    }
    let file_of: BTreeMap<&str, usize> = tree
        .deps
        .files
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.as_str(), i))
        .collect();
    let edited: BTreeSet<(usize, usize, usize)> = edits
        .iter()
        .map(|e| (file_of[e.path.as_str()], e.range.start, e.range.end))
        .collect();
    // Each file's import clauses with an alias whose imported name is an edit.
    let kept: Vec<Vec<&Imported>> = (0..tree.deps.files.len())
        .map(|file| {
            tree.imports[file]
                .iter()
                .flat_map(|s| &s.imported)
                .filter(|c| c.alias.is_some())
                .filter(|c| {
                    c.path
                        .last()
                        .is_some_and(|last| edited.contains(&(file, last.start, last.end)))
                })
                .collect()
        })
        .collect();
    let right_as_it_stands = |file: usize, range: &Range<usize>| {
        kept[file].iter().any(|c| {
            c.range == *range
                || c.alias
                    .as_ref()
                    .and_then(|alias| tree.bytes(file, alias))
                    .is_some_and(|alias| tree.bytes(file, range) == Some(alias))
        })
    };
    let mut out: BTreeMap<(usize, usize, usize), Left> = dropped
        .into_iter()
        .map(|(file, range)| ((file, range.start, range.end), Left::AnotherText))
        .collect();
    let positions = tree.positions;
    for at in positions.files.iter().chain(&positions.definitions) {
        let Some(&file) = file_of.get(at.path.as_str()) else {
            continue;
        };
        for name in &at.names {
            let What::Defined(places) = &name.what else {
                continue;
            };
            if !places.iter().any(|p| own.contains(p)) {
                continue;
            }
            let key = (file, name.range.start, name.range.end);
            if edited.contains(&key) || right_as_it_stands(file, &name.range) {
                continue;
            }
            let is_old = tree.bytes(file, &name.range) == Some(old.as_bytes());
            if let Some(left) = left_as(is_old, settled.get(&key).copied(), &wanted) {
                out.entry(key).or_insert(left);
            }
        }
    }
    let mut out: Vec<Unedited> = out
        .into_iter()
        .map(|((file, start, end), left)| Unedited {
            path: tree.deps.files[file].0.clone(),
            range: start..end,
            left,
        })
        .collect();
    out.sort_by(|a, b| {
        (&a.path, a.range.start, a.range.end).cmp(&(&b.path, b.range.start, b.range.end))
    });
    out
}

/// Refuses `edits`, sorted by path then start, when two of one file overlap, naming the
/// file and both ranges. Two distinct leaves never overlap, and one leaf found twice is
/// one edit; this stands for whatever else could reach it.
fn apart(edits: &[Edit]) -> Result<(), Refusal> {
    match edits
        .windows(2)
        .find(|pair| pair[0].path == pair[1].path && pair[1].range.start < pair[0].range.end)
    {
        Some(pair) => Err(Refusal::Overlap {
            path: pair[0].path.clone(),
            first: pair[0].range.clone(),
            second: pair[1].range.clone(),
        }),
        None => Ok(()),
    }
}

/// Two of the three clashes refused before any edit is used (design, decision 5), for
/// `target`, the definitions of the graph that share an address, renamed itself or as a
/// member of a family: `new` is the own name of another definition in its container; it
/// is at the top of its module and `new` is bound there.
fn beside(tree: &Tree, target: &[DefId], new: &str) -> Result<(), Refusal> {
    let (file, index) = tree.at(target[0]);
    let defs = tree.defs(file);
    let path = &tree.deps.files[file].0;
    let holder = container(defs, index);
    let own: BTreeSet<usize> = target.iter().map(|&d| tree.at(d).1).collect();
    if let Some(other) = (1..defs.len()).find(|&j| {
        container(defs, j) == holder
            && !own.contains(&j)
            && without_ordinals(own_name(defs, j)) == new
    }) {
        return Err(Refusal::Taken {
            new: new.to_string(),
            other: without_ordinals(&address(path, &defs[other].name)),
            beside: without_ordinals(&tree.deps.graph.defs[target[0] as usize].address),
        });
    }
    if holder == Some(0) && !top_level_binding(tree.deps, file, new).is_empty() {
        return Err(Refusal::Bound {
            new: new.to_string(),
            path: path.clone(),
        });
    }
    Ok(())
}

/// The third clash refused before any edit is used (design, decision 5): a file that
/// holds one of `edits` has an import statement with a leaf spelled `new`.
fn imported(tree: &Tree, edits: &[Edit], new: &str) -> Result<(), Refusal> {
    let holding: BTreeSet<&str> = edits.iter().map(|e| e.path.as_str()).collect();
    let paths: Vec<String> = tree
        .deps
        .files
        .iter()
        .enumerate()
        .filter(|(_, (path, _))| holding.contains(path.as_str()))
        .filter(|&(file, _)| {
            tree.imports[file].iter().any(|s| {
                s.names
                    .iter()
                    .any(|leaf| tree.bytes(file, leaf) == Some(new.as_bytes()))
            })
        })
        .map(|(_, (path, _))| path.clone())
        .collect();
    if !paths.is_empty() {
        return Err(Refusal::Imported {
            new: new.to_string(),
            paths,
        });
    }
    Ok(())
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
    fn edits_that_overlap_are_refused() {
        let apart_edits = [edit("a.x", 0..2), edit("a.x", 2..4), edit("b.x", 1..3)];
        assert_eq!(apart(&apart_edits), Ok(()));
        let overlapping = [edit("a.x", 0..2), edit("a.x", 1..3), edit("b.x", 1..3)];
        let refusal = apart(&overlapping).unwrap_err();
        assert_eq!(
            refusal,
            Refusal::Overlap {
                path: "a.x".to_string(),
                first: 0..2,
                second: 1..3,
            }
        );
        assert_eq!(
            refusal.message(),
            "leyline: two edits overlap in a.x, at bytes 0..2 and 1..3: nothing is edited"
        );
        // A refusal, status 1.
        assert_eq!(crate::rename::refused(refusal).code, 1);
    }

    /// A symbol the index relates to a member with no place (no command reaches it:
    /// `positions` keeps no such relation) leaves the message as it was; at most
    /// [`NAMED`] places are named, then how many more.
    #[test]
    fn a_symbol_related_with_no_place_is_named_nowhere_and_places_are_counted_past_ten() {
        let nowhere = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: Vec::new(),
        };
        assert_eq!(
            nowhere.message(),
            "leyline: the index relates a.x:C.f to a symbol where the engine reads no \
             definition: its family cannot be worked out"
        );
        let many = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: (1..=12).map(|n| ("b.x".to_string(), Some(n))).collect(),
        };
        let message = many.message();
        let lines: Vec<&str> = message.lines().collect();
        assert_eq!(lines.len(), 11, "{message}");
        assert_eq!(
            lines[9],
            "leyline: the index relates a.x:C.f to a symbol at b.x:10, where the engine \
             reads no definition: its family cannot be worked out"
        );
        assert_eq!(lines[10], "leyline: and 2 more");
        // A place in a file the engine does not read is named by its path alone.
        let unread = Refusal::Unplaced {
            member: "a.x:C.f".to_string(),
            at: vec![("b.y".to_string(), None)],
        };
        assert!(
            unread.message().contains(" at b.y, where"),
            "{}",
            unread.message()
        );
    }

    #[test]
    fn a_refusal_that_names_several_files_prefixes_each_line() {
        let refusal = Refusal::Imported {
            new: "g".to_string(),
            paths: vec!["a.x".to_string(), "b.x".to_string()],
        };
        assert_eq!(
            refusal.message(),
            "leyline: a.x imports something under g\nleyline: b.x imports something under g"
        );
    }

    /// The rule that lists an occurrence of the target that is no edit. The graph keeps
    /// a definition the index gives at a name spelled as its own name, so a planted
    /// tree cannot give the old name settled on another definition; the rule is checked
    /// here.
    #[test]
    fn an_occurrence_that_is_no_edit_is_listed_by_what_the_graph_reads() {
        let members: BTreeSet<DefId> = [3, 4].into_iter().collect();
        let other = Use::Defs(vec![7]);
        let with_member = Use::Defs(vec![4, 7]);
        // Another text, settled on another definition: read right, not listed.
        assert_eq!(left_as(false, Some(&other), &members), None);
        // The old name, settled on another definition.
        assert_eq!(
            left_as(true, Some(&other), &members),
            Some(Left::AnotherDefinition)
        );
        // Settled on a member, on nothing of the graph, or not settled at all.
        for graph in [
            Some(&with_member),
            Some(&Use::Unresolved),
            Some(&Use::Binds),
            None,
        ] {
            for is_old in [false, true] {
                assert_eq!(
                    left_as(is_old, graph, &members),
                    Some(Left::AnotherText),
                    "{graph:?} {is_old}"
                );
            }
        }
    }

    #[test]
    fn a_new_name_is_an_identifier() {
        for name in ["f", "_f", "start", "Größe", "x1", "_"] {
            assert!(is_identifier(name), "{name}");
        }
        for name in ["", "1f", "a-b", "a.b", "a b", "f()"] {
            assert!(!is_identifier(name), "{name}");
        }
    }

    /// No language with an indexer has a definition of a kind a rename does not take,
    /// so the refusal is checked here, by its rule and its message: the kinds a rename
    /// takes are the language's, and a kind that is not one of them is refused.
    #[test]
    fn a_definition_that_is_no_function_class_constant_or_method_is_refused() {
        // Kinds of a made-up language's data.
        let kinds = sorcerer_leyline_deps::RenameKinds {
            kinds: ["routine", "record", "member"].map(String::from).to_vec(),
            method: Some("member".to_string()),
            function: Some("routine".to_string()),
        };
        for kind in ["struct", "trait", "macro", "module", "routines", ""] {
            assert!(!kinds.takes(kind), "{kind}");
        }
        for kind in &kinds.kinds {
            assert!(kinds.takes(kind), "{kind}");
        }
        // A language that gives no kinds has none a rename takes.
        assert!(!sorcerer_leyline_deps::RenameKinds::default().takes("routine"));
        let refusal = Refusal::Kind {
            address: "a.x:T".to_string(),
            kind: "struct".to_string(),
        };
        assert_eq!(
            refusal.message(),
            "leyline: a.x:T is a struct; rename renames a function, a class, a constant or \
             a method"
        );
    }
}
