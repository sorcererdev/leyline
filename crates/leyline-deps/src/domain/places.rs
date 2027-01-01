//! The table the questions read: every name of a tree, with its line, its text and what
//! it is, built from the graph and the parsed files. The questions are answered from
//! this table alone, and it is kept between calls in its own encoding.

use std::collections::BTreeMap;
use std::ops::Range;

use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::members::{container, own_name};

use super::graph::{
    DefId, Graph, Rules, TreeFile, Use, after_separator, alias_pairs, without_ordinal,
};
use super::index::IndexError;
use super::kinds::{Kind, kinds_of};
use super::positions::{Reader, put, put_str};
use super::tree::NotCovered;

/// The first byte of an encoding of [`Places`]: which encoding it is. A kept table is
/// read without deriving it again, so this moves with any change to what the graph or
/// the table compute for the same files, not only with a change to the encoding.
pub const PLACES_VERSION: u32 = 3;

/// A text of [`Places::texts`].
pub type TextId = u32;

/// Every name of a tree, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// Each text once; a [`TextId`] indexes it.
    pub texts: Vec<String>,
    /// By path.
    pub files: Vec<PlacesFile>,
    /// In the order of [`Graph::defs`]: a [`DefId`] indexes it.
    pub defs: Vec<PlacesDef>,
    /// By file, then start.
    pub names: Vec<PlacedName>,
    /// The paths of the language's files that were not read, sorted.
    pub unread: Vec<String>,
}

/// A file of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacesFile {
    pub path: String,
    /// Why the indexer was not shown the file, when it was not.
    pub not_covered: Option<String>,
    /// The two texts of each import alias of the file, the lesser id first: every two
    /// distinct texts of one alias node, as the graph trusts them. Sorted, each once.
    pub aliases: Vec<(TextId, TextId)>,
    /// The file was read with a syntax error: one of its definitions, the module
    /// included, is partial. It is read as far as it goes.
    pub partial: bool,
}

/// A definition of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacesDef {
    pub address: String,
    /// An index into [`Places::files`].
    pub file: u32,
    /// None for a module.
    pub container: Option<DefId>,
    /// Its own name without its ordinal; the empty text for a module.
    pub own: TextId,
    /// It has a container, and its own name is one of the rules' implied members.
    pub implied: bool,
}

/// One name of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedName {
    /// The definition whose name it is; for [`Settled::OnNoName`], the innermost that
    /// holds its start.
    pub def: DefId,
    /// From 1.
    pub line: u32,
    /// Its first byte in the file.
    pub start: u32,
    pub text: TextId,
    /// The bytes just before it are not the separator.
    pub bare: bool,
    /// When it is not bare, the index in `names` of the name of its file that ends where
    /// that separator starts, if there is one.
    pub follows: Option<u32>,
    pub what: Settled,
    /// [`Kind::Import`] when `what` is [`Settled::Binds`], else what [`kinds_of`] says
    /// at `start`, else [`Kind::Other`].
    pub kind: Kind,
    /// What it names when `what` is [`Settled::Binds`] (`DefNames::bound`): sorted, each
    /// once; empty in a file the indexer was not shown, and for any other `what`.
    pub bound: Vec<DefId>,
}

/// What a name is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Inside a node that binds names: no use.
    Binds,
    /// A reference to these definitions.
    Defs(Vec<DefId>),
    Local,
    /// A symbol the repository does not define; `module` when the index says it is a
    /// module's.
    Outside {
        module: bool,
    },
    /// The index says nothing at it.
    Unresolved,
    /// Every definition the index gave was turned away: these, sorted, each once.
    TurnedAway(Vec<DefId>),
    /// Defined in the repository, but not a definition of the tree.
    NoDefinitionRead,
    /// A name of the index that is no name of any definition.
    OnNoName,
    /// In a file the indexer was not shown, and not [`Settled::Binds`].
    FileNotCovered,
}

/// Each file's names as they are found: start, end, definition, what it is and, when it
/// binds, what it names.
type Found = Vec<Vec<(Range<usize>, DefId, Settled, Vec<DefId>)>>;

/// Each text once, by first use.
#[derive(Default)]
struct Texts {
    ids: BTreeMap<String, TextId>,
    list: Vec<String>,
}

impl Texts {
    fn id(&mut self, text: &[u8]) -> TextId {
        let text = String::from_utf8_lossy(text);
        if let Some(&id) = self.ids.get(text.as_ref()) {
            return id;
        }
        let id = self.list.len() as TextId;
        self.ids.insert(text.to_string(), id);
        self.list.push(text.into_owned());
        id
    }
}

/// The table of `files`, of which `graph` is the graph (`files` in the same order), by
/// `rules`. A file whose path is in `not_covered` has every name that does not bind
/// [`Settled::FileNotCovered`]. `unread` are the paths of the language's files that were
/// not read.
pub fn places(
    files: &[TreeFile],
    graph: &Graph,
    rules: Rules,
    not_covered: &[NotCovered],
    unread: &[String],
) -> Result<Places, OverBudget> {
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&f| files[f].path);
    // The index by path of each file, by its index among the files given.
    let mut by_path = vec![0u32; files.len()];
    for (i, &f) in order.iter().enumerate() {
        by_path[f] = i as u32;
    }
    let mut texts = Texts::default();
    let places_files = file_table(files, &order, rules, not_covered, &mut texts)?;
    let (defs, modules) = def_table(files, graph, rules, &by_path, &mut texts);
    let mut found = names_of_defs(files, graph);
    names_on_no_name(files, graph, &modules, &mut found);
    let names = name_table(
        files,
        &order,
        &by_path,
        &places_files,
        found,
        rules,
        &mut texts,
    )?;
    let mut unread = unread.to_vec();
    unread.sort();
    Ok(Places {
        texts: texts.list,
        files: places_files,
        defs,
        names,
        unread,
    })
}

/// The table's files, in path order, each with its aliases' texts.
fn file_table(
    files: &[TreeFile],
    order: &[usize],
    rules: Rules,
    not_covered: &[NotCovered],
    texts: &mut Texts,
) -> Result<Vec<PlacesFile>, OverBudget> {
    let mut places_files = Vec::with_capacity(files.len());
    for &f in order {
        let file = files[f];
        let source = file.parsed.source();
        let groups = file.parsed.alias_groups(rules.alias)?;
        let mut aliases: Vec<(TextId, TextId)> = alias_pairs(&groups, source)
            .into_iter()
            .map(|(a, b)| {
                let (a, b) = (texts.id(a), texts.id(b));
                (a.min(b), a.max(b))
            })
            .collect();
        aliases.sort_unstable();
        aliases.dedup();
        places_files.push(PlacesFile {
            path: file.path.to_string(),
            not_covered: not_covered
                .iter()
                .find(|n| n.path == file.path)
                .map(|n| n.why.clone()),
            aliases,
            partial: file.parsed.defs().defs.iter().any(|d| d.partial),
        });
    }
    Ok(places_files)
}

/// The table's definitions, and the module of each file by its index among the files given.
fn def_table(
    files: &[TreeFile],
    graph: &Graph,
    rules: Rules,
    by_path: &[u32],
    texts: &mut Texts,
) -> (Vec<PlacesDef>, Vec<Option<DefId>>) {
    // The module of each file, by its index among the files given.
    let mut modules: Vec<Option<DefId>> = vec![None; files.len()];
    let mut defs = Vec::with_capacity(graph.defs.len());
    for (d, def) in graph.defs.iter().enumerate() {
        let f = def.file as usize;
        let module = d as DefId - def.index;
        modules[f].get_or_insert(module);
        let file_defs = &files[f].parsed.defs().defs;
        let i = def.index as usize;
        let own = without_ordinal(own_name(file_defs, i));
        let container = container(file_defs, i);
        defs.push(PlacesDef {
            address: def.address.clone(),
            file: by_path[f],
            container: container.map(|c| module + c as DefId),
            own: texts.id(own.as_bytes()),
            implied: container.is_some() && rules.implied_members.iter().any(|m| m == own),
        });
    }
    (defs, modules)
}

/// The names of the definitions of the graph, by file, in the order the graph lists them.
fn names_of_defs(files: &[TreeFile], graph: &Graph) -> Found {
    let mut found: Found = vec![Vec::new(); files.len()];
    for (d, (def, names)) in graph.defs.iter().zip(&graph.names).enumerate() {
        let written = names.written.iter().map(|(range, u)| (range, u));
        let hidden = names.hidden_at.iter().zip(&names.hidden);
        for (range, u) in written.chain(hidden) {
            let has = |list: &[Range<usize>]| {
                list.binary_search_by_key(&range.start, |r| r.start)
                    .is_ok_and(|i| list[i] == *range)
            };
            let turned_away = names
                .turned_away
                .binary_search_by_key(&range.start, |(r, _)| r.start)
                .ok()
                .map(|i| &names.turned_away[i])
                .filter(|(r, _)| r == range);
            let mut bound = Vec::new();
            let what = match u {
                Use::Binds => {
                    bound = bound_at(&names.bound, range);
                    Settled::Binds
                }
                Use::Defs(ids) => Settled::Defs(ids.clone()),
                Use::Local(_) => Settled::Local,
                Use::Outside(_) => Settled::Outside {
                    module: has(&names.module_symbols),
                },
                Use::Text => Settled::NoDefinitionRead,
                Use::Unresolved => match turned_away {
                    Some((_, ids)) => Settled::TurnedAway(ids.clone()),
                    None => Settled::Unresolved,
                },
            };
            found[def.file as usize].push((range.clone(), d as DefId, what, bound));
        }
    }
    found
}

/// What the name at `range` names by `bound`, a graph's `DefNames::bound`; nothing
/// when the name is not there.
fn bound_at(bound: &[(Range<usize>, Vec<DefId>)], range: &Range<usize>) -> Vec<DefId> {
    bound
        .binary_search_by_key(&range.start, |(r, _)| r.start)
        .ok()
        .map(|i| &bound[i])
        .filter(|(r, _)| r == range)
        .map(|(_, ids)| ids.clone())
        .unwrap_or_default()
}

/// Adds to `found` the names of the index that are no name of any definition.
fn names_on_no_name(
    files: &[TreeFile],
    graph: &Graph,
    modules: &[Option<DefId>],
    found: &mut Found,
) {
    for (f, range) in &graph.on_no_name {
        let f = *f as usize;
        // Every parsed file has its module, even an empty one; a file with no
        // definition would have no name to place.
        let Some(module) = modules[f] else { continue };
        // The positions are read from the store: a range not inside the file is not
        // placed.
        if files[f].parsed.source().get(range.clone()).is_none() {
            continue;
        }
        let owner = files[f].parsed.owner_of(range.start).unwrap_or(0);
        found[f].push((
            range.clone(),
            module + owner as DefId,
            Settled::OnNoName,
            Vec::new(),
        ));
    }
}

/// The table's names: each file's, in path order, with their lines, what they follow
/// and their kinds, by `rules`.
fn name_table(
    files: &[TreeFile],
    order: &[usize],
    by_path: &[u32],
    places_files: &[PlacesFile],
    mut found: Found,
    rules: Rules,
    texts: &mut Texts,
) -> Result<Vec<PlacedName>, OverBudget> {
    let separator = rules.separator.as_bytes();
    let mut names = Vec::new();
    for &f in order {
        let source = files[f].parsed.source();
        let kinds = kinds_of(files[f].parsed, rules.calls, rules.bases)?;
        let covered = places_files[by_path[f] as usize].not_covered.is_none();
        let mut of_file = std::mem::take(&mut found[f]);
        of_file.sort_by_key(|(range, _, _, _)| (range.start, range.end));
        // The index in `names` of each name of the file, by where it ends.
        let mut by_end: BTreeMap<usize, u32> = BTreeMap::new();
        let (mut line, mut counted) = (1u32, 0usize);
        for (range, def, what, bound) in of_file {
            line += source[counted..range.start]
                .iter()
                .filter(|&&b| b == b'\n')
                .count() as u32;
            counted = range.start;
            let bare = !after_separator(source, range.start, separator);
            let follows = match bare {
                true => None,
                false => by_end.get(&(range.start - separator.len())).copied(),
            };
            let what = match what {
                Settled::Binds => Settled::Binds,
                _ if !covered => Settled::FileNotCovered,
                what => what,
            };
            let kind = match what {
                Settled::Binds => Kind::Import,
                _ => kinds.get(&range.start).copied().unwrap_or(Kind::Other),
            };
            // In a file the indexer was not shown, what the index says is not taken.
            let bound = match covered {
                true => bound,
                false => Vec::new(),
            };
            by_end.insert(range.end, names.len() as u32);
            names.push(PlacedName {
                def,
                line,
                start: range.start as u32,
                text: texts.id(&source[range]),
                bare,
                follows,
                what,
                kind,
                bound,
            });
        }
    }
    Ok(names)
}

impl Places {
    /// The definition at `address`.
    pub fn id(&self, address: &str) -> Option<DefId> {
        self.defs
            .iter()
            .position(|d| d.address == address)
            .map(|d| d as DefId)
    }

    /// The file of `name`.
    pub fn file_of(&self, name: &PlacedName) -> &PlacesFile {
        &self.files[self.defs[name.def as usize].file as usize]
    }

    /// A deterministic encoding, versioned by its first byte.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![PLACES_VERSION as u8];
        put(&mut out, self.texts.len() as u64);
        for text in &self.texts {
            put_str(&mut out, text);
        }
        put(&mut out, self.files.len() as u64);
        for file in &self.files {
            put_str(&mut out, &file.path);
            match &file.not_covered {
                None => out.push(0),
                Some(why) => {
                    out.push(1);
                    put_str(&mut out, why);
                }
            }
            put(&mut out, file.aliases.len() as u64);
            for &(a, b) in &file.aliases {
                put(&mut out, u64::from(a));
                put(&mut out, u64::from(b));
            }
            out.push(u8::from(file.partial));
        }
        put(&mut out, self.defs.len() as u64);
        for def in &self.defs {
            put_str(&mut out, &def.address);
            put(&mut out, u64::from(def.file));
            put_option(&mut out, def.container);
            put(&mut out, u64::from(def.own));
            out.push(u8::from(def.implied));
        }
        put(&mut out, self.names.len() as u64);
        for name in &self.names {
            put(&mut out, u64::from(name.def));
            put(&mut out, u64::from(name.line));
            put(&mut out, u64::from(name.start));
            put(&mut out, u64::from(name.text));
            out.push(u8::from(name.bare));
            put_option(&mut out, name.follows);
            match &name.what {
                Settled::Binds => out.push(0),
                Settled::Defs(ids) => {
                    out.push(1);
                    put_ids(&mut out, ids);
                }
                Settled::Local => out.push(2),
                Settled::Outside { module } => {
                    out.push(3);
                    out.push(u8::from(*module));
                }
                Settled::Unresolved => out.push(4),
                Settled::TurnedAway(ids) => {
                    out.push(5);
                    put_ids(&mut out, ids);
                }
                Settled::NoDefinitionRead => out.push(6),
                Settled::OnNoName => out.push(7),
                Settled::FileNotCovered => out.push(8),
            }
            out.push(match name.kind {
                Kind::Import => 0,
                Kind::Call => 1,
                Kind::Inherits => 2,
                Kind::Other => 3,
            });
            put_ids(&mut out, &name.bound);
        }
        put(&mut out, self.unread.len() as u64);
        for path in &self.unread {
            put_str(&mut out, path);
        }
        out
    }

    /// Reads what [`Places::encode`] wrote. Every length, text, definition, file and
    /// `follows` is checked against what was read, and every container is a definition
    /// before the one it holds.
    pub fn decode(bytes: &[u8]) -> Result<Places, IndexError> {
        let mut r = Reader {
            bytes,
            at: 0,
            of: "places",
        };
        let version = r.byte()?;
        if u32::from(version) != PLACES_VERSION {
            return Err(IndexError::Unreadable(format!(
                "places of encoding {version}, not {PLACES_VERSION}"
            )));
        }
        let mut texts = Vec::new();
        for _ in 0..r.count()? {
            texts.push(r.string()?);
        }
        let text_count = texts.len();
        let mut files = Vec::new();
        for _ in 0..r.count()? {
            let path = r.string()?;
            let not_covered = match r.flag()? {
                false => None,
                true => Some(r.string()?),
            };
            let mut aliases = Vec::new();
            for _ in 0..r.count()? {
                aliases.push((r.below(text_count, "text")?, r.below(text_count, "text")?));
            }
            files.push(PlacesFile {
                path,
                not_covered,
                aliases,
                partial: r.flag()?,
            });
        }
        let def_count = r.count()?;
        let mut defs = Vec::new();
        for d in 0..def_count {
            let address = r.string()?;
            let file = r.below(files.len(), "file")?;
            // A container is an earlier definition, so a walk upward always ends.
            let container = r.option(d, "container")?;
            defs.push(PlacesDef {
                address,
                file,
                container,
                own: r.below(text_count, "text")?,
                implied: r.flag()?,
            });
        }
        let name_count = r.count()?;
        let mut names: Vec<PlacedName> = Vec::new();
        for n in 0..name_count {
            let def = r.below(def_count, "definition")?;
            let line = r.u32()?;
            let start = r.u32()?;
            let text = r.below(text_count, "text")?;
            let bare = r.flag()?;
            // The name followed is an earlier name of the same file.
            let follows = r.option(n, "name")?;
            if let Some(f) = follows {
                let file_of = |d: DefId| defs[d as usize].file;
                if file_of(names[f as usize].def) != file_of(def) {
                    return Err(r.error("a name follows a name of another file"));
                }
            }
            let what = r.settled(def_count)?;
            let kind = r.kind()?;
            let bound = r.ids(def_count)?;
            names.push(PlacedName {
                def,
                line,
                start,
                text,
                bare,
                follows,
                what,
                kind,
                bound,
            });
        }
        let mut unread = Vec::new();
        for _ in 0..r.count()? {
            unread.push(r.string()?);
        }
        if r.at != bytes.len() {
            return Err(r.error("bytes after the end"));
        }
        Ok(Places {
            texts,
            files,
            defs,
            names,
            unread,
        })
    }
}

/// Appends how many `ids` there are, then each.
fn put_ids(out: &mut Vec<u8>, ids: &[DefId]) {
    put(out, ids.len() as u64);
    for &id in ids {
        put(out, u64::from(id));
    }
}

/// Appends `n` as 0 for none, else `n + 1`.
fn put_option(out: &mut Vec<u8>, n: Option<u32>) {
    put(out, n.map_or(0, |n| u64::from(n) + 1));
}

impl Reader<'_> {
    /// What [`Places::encode`] wrote of what a name is, each definition below
    /// `def_count`.
    fn settled(&mut self, def_count: usize) -> Result<Settled, IndexError> {
        Ok(match self.byte()? {
            0 => Settled::Binds,
            1 => Settled::Defs(self.ids(def_count)?),
            2 => Settled::Local,
            3 => Settled::Outside {
                module: self.flag()?,
            },
            4 => Settled::Unresolved,
            5 => Settled::TurnedAway(self.ids(def_count)?),
            6 => Settled::NoDefinitionRead,
            7 => Settled::OnNoName,
            8 => Settled::FileNotCovered,
            tag => return Err(self.error(&format!("no kind of name {tag}"))),
        })
    }

    /// What [`Places::encode`] wrote of the kind of a name.
    fn kind(&mut self) -> Result<Kind, IndexError> {
        Ok(match self.byte()? {
            0 => Kind::Import,
            1 => Kind::Call,
            2 => Kind::Inherits,
            3 => Kind::Other,
            tag => return Err(self.error(&format!("no kind of use {tag}"))),
        })
    }

    /// A byte that is 0 or 1.
    fn flag(&mut self) -> Result<bool, IndexError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            b => Err(self.error(&format!("a flag of {b}"))),
        }
    }

    /// An index of a `what` below `count`.
    fn below(&mut self, count: usize, what: &str) -> Result<u32, IndexError> {
        let n = self.u32()?;
        match (n as usize) < count {
            true => Ok(n),
            false => Err(self.error(&format!("a {what} past the end"))),
        }
    }

    /// What [`put_ids`] wrote, each a definition below `count`.
    fn ids(&mut self, count: usize) -> Result<Vec<DefId>, IndexError> {
        let mut ids = Vec::new();
        for _ in 0..self.count()? {
            ids.push(self.below(count, "definition")?);
        }
        Ok(ids)
    }

    /// What [`put_option`] wrote, an index of a `what` below `count`.
    fn option(&mut self, count: usize, what: &str) -> Result<Option<u32>, IndexError> {
        match self.u32()? {
            0 => Ok(None),
            n if ((n - 1) as usize) < count => Ok(Some(n - 1)),
            _ => Err(self.error(&format!("a {what} past the end"))),
        }
    }
}
