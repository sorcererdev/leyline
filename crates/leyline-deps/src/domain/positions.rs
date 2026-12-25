//! What the index says by position: for each file, each name's byte range and what the
//! index says it is. It depends on the tree and the indexer alone (design 8.6): a target
//! is a file and a byte range, not one of the engine's definitions.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use super::index::{Columns, Index, IndexError, Lines, Relation};

/// Where a symbol is defined: a byte range of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub range: Range<usize>,
}

/// By path, then start, then end.
impl Ord for Place {
    fn cmp(&self, other: &Place) -> Ordering {
        (&self.path, self.range.start, self.range.end).cmp(&(
            &other.path,
            other.range.start,
            other.range.end,
        ))
    }
}

impl PartialOrd for Place {
    fn partial_cmp(&self, other: &Place) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What the index says a name is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// A local of its file, by the index's number for it.
    Local(u32),
    /// A symbol defined in the tree, at each of these places, by path then start. Empty
    /// when the index defines it only where the tree has no such file or position. Never
    /// a module's symbol.
    Defined(Vec<Place>),
    /// A symbol the index does not define: its package and descriptors, without the
    /// package's version.
    Outside(String),
    /// A module's symbol: its name as the index writes it; the files the index defines
    /// it in, by path (a path the tree does not have is kept); and how it is reported
    /// when it has no file (what `Outside` holds for any other symbol). Which file it
    /// is, the graph decides (module-file design, 6.3).
    Module {
        name: String,
        defined: Vec<String>,
        outside: String,
    },
}

/// A name of a file, by its byte range, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameAt {
    pub range: Range<usize>,
    pub what: What,
}

/// The names of one file, by where they start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePositions {
    pub path: String,
    pub names: Vec<NameAt>,
}

/// What the index says by position, for every document the tree gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Positions {
    /// By path.
    pub files: Vec<FilePositions>,
    /// Occurrences other than definitions that are not at a position of the tree: they
    /// spanned lines, their line or a column is not there, or the tree has no such
    /// file; and locals the index does not number.
    pub off_leaf: u32,
    /// The occurrences that define their symbol, in the form of `files`.
    pub definitions: Vec<FilePositions>,
    /// Sorted, without duplicates.
    pub implements: Vec<Implements>,
}

/// The symbol defined at `from` implements `to`, which is `Defined` or `Outside`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Implements {
    /// Where the implementing symbol is defined in the tree, by path then start; never
    /// empty.
    pub from: Vec<Place>,
    pub to: What,
}

/// How a module's symbol is recognised and matched to a file (design 8.3; module-file
/// design, 6.3). [`positions`] reads only the suffix; the graph reads the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRule {
    /// The end of a module symbol's descriptors.
    pub symbol_suffix: String,
    /// Between the parts of a module's name.
    pub separator: String,
    /// Candidate paths, in order, with `{name}` for the name as a path.
    pub files: Vec<String>,
}

/// The version of what [`positions`] computes: part of the key of a cached index, it
/// moves with any change to what `positions` computes for some index.
pub const POSITIONS_VERSION: u32 = 3;

/// What `index` says each name of the tree is, a name being an occurrence that is not a
/// definition; the occurrences that are definitions, in the same form; and which symbol
/// defined in the tree implements which. A relation whose implementing symbol is a
/// local, a module's or has no place in the tree is dropped, and so is one whose `of` is
/// a local or a module. `source(path)` is the file's bytes at the tree, None if the tree has no
/// such file. Columns are counted in `unit`.
///
/// A symbol is, in this order: a local (`local <n>`); a module's, as the index names it
/// and with the files it defines it in, if any ([`What::Module`]); defined where the
/// index has its definition occurrences; else outside.
pub fn positions(
    index: &Index,
    source: &dyn Fn(&str) -> Option<Vec<u8>>,
    unit: Columns,
    modules: &ModuleRule,
) -> Positions {
    // Each document's source is loaded once, and the starts of its lines found once.
    let sources: BTreeMap<&str, Option<Vec<u8>>> = index
        .documents
        .iter()
        .map(|d| (d.path.as_str(), source(&d.path)))
        .collect();
    let lines: BTreeMap<&str, Option<Lines>> = sources
        .iter()
        .map(|(&path, text)| (path, text.as_deref().map(Lines::of)))
        .collect();
    let symbols = Symbols::of(index, &lines, unit, modules);
    let mut off_leaf = index.multi_line;
    let mut files: BTreeMap<&str, Vec<NameAt>> = BTreeMap::new();
    let mut definitions: BTreeMap<&str, Vec<NameAt>> = BTreeMap::new();
    for document in &index.documents {
        let text = &lines[document.path.as_str()];
        let references = document
            .occurrences
            .iter()
            .filter(|o| !o.definition && !o.symbol.is_empty());
        let Some(text) = text else {
            off_leaf += references.count() as u32;
            continue;
        };
        let defined = definitions.entry(&document.path).or_default();
        for o in document
            .occurrences
            .iter()
            .filter(|o| o.definition && !o.symbol.is_empty())
        {
            if let Some(range) = text.byte_range(o.line, o.start, o.end, unit)
                && let Some(what) = symbols.what(&o.symbol)
            {
                defined.push(NameAt { range, what });
            }
        }
        let names = files.entry(&document.path).or_default();
        for o in references {
            let Some(range) = text.byte_range(o.line, o.start, o.end, unit) else {
                off_leaf += 1;
                continue;
            };
            let Some(what) = symbols.what(&o.symbol) else {
                off_leaf += 1;
                continue;
            };
            names.push(NameAt { range, what });
        }
    }
    Positions {
        files: sorted(files),
        off_leaf,
        definitions: sorted(definitions),
        implements: implements(&index.relations, &symbols),
    }
}

/// The files of `names` by path, each file's names by start, then end, then what, and
/// without duplicates.
fn sorted(names: BTreeMap<&str, Vec<NameAt>>) -> Vec<FilePositions> {
    names
        .into_iter()
        .map(|(path, mut names)| {
            names.sort_by(|a, b| {
                (a.range.start, a.range.end, &a.what).cmp(&(b.range.start, b.range.end, &b.what))
            });
            names.dedup();
            FilePositions {
                path: path.to_string(),
                names,
            }
        })
        .collect()
}

/// What `relations` say, for the symbols defined in the tree.
fn implements(relations: &[Relation], symbols: &Symbols) -> Vec<Implements> {
    let mut found: Vec<Implements> = relations
        .iter()
        .filter_map(|relation| {
            let from = symbols.defined.get(relation.symbol.as_str())?;
            if from.is_empty() {
                return None;
            }
            let to = symbols.what(&relation.of)?;
            matches!(to, What::Defined(_) | What::Outside(_)).then(|| Implements {
                from: from.iter().cloned().collect(),
                to,
            })
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

/// What the whole index says about its global symbols.
struct Symbols<'a> {
    modules: &'a ModuleRule,
    /// Each symbol other than a module's with a definition occurrence, and the places of
    /// those the tree has.
    defined: BTreeMap<&'a str, BTreeSet<Place>>,
    /// Each module's symbol with a definition occurrence, and the documents that have
    /// one.
    module_files: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

impl<'a> Symbols<'a> {
    fn of(
        index: &'a Index,
        lines: &BTreeMap<&str, Option<Lines>>,
        unit: Columns,
        modules: &'a ModuleRule,
    ) -> Symbols<'a> {
        let mut symbols = Symbols {
            modules,
            defined: BTreeMap::new(),
            module_files: BTreeMap::new(),
        };
        for document in &index.documents {
            let path = document.path.as_str();
            for o in &document.occurrences {
                if !o.definition || o.symbol.is_empty() || local_id(&o.symbol).is_some() {
                    continue;
                }
                if symbols.module_name(&o.symbol).is_some() {
                    symbols
                        .module_files
                        .entry(&o.symbol)
                        .or_default()
                        .insert(path);
                    continue;
                }
                let places = symbols.defined.entry(&o.symbol).or_default();
                let range = lines[path]
                    .as_ref()
                    .and_then(|text| text.byte_range(o.line, o.start, o.end, unit));
                if let Some(range) = range {
                    places.insert(Place {
                        path: path.to_string(),
                        range,
                    });
                }
            }
        }
        symbols
    }

    /// What `symbol` is; `None` for a local the index does not number.
    fn what(&self, symbol: &str) -> Option<What> {
        if symbol.starts_with(LOCAL) {
            return local_id(symbol).map(What::Local);
        }
        if let Some(name) = self.module_name(symbol) {
            let defined = self.module_files.get(symbol).into_iter().flatten();
            return Some(What::Module {
                name,
                defined: defined.map(|path| path.to_string()).collect(),
                outside: outside(symbol),
            });
        }
        if let Some(places) = self.defined.get(symbol) {
            return Some(What::Defined(places.iter().cloned().collect()));
        }
        Some(What::Outside(outside(symbol)))
    }

    /// The module's name, if `symbol` is a module's: its descriptors without the
    /// module suffix and without backticks.
    fn module_name(&self, symbol: &str) -> Option<String> {
        let (_, descriptors) = split_symbol(symbol)?;
        let name = descriptors.strip_suffix(self.modules.symbol_suffix.as_str())?;
        Some(name.replace('`', ""))
    }
}

const LOCAL: &str = "local ";

/// The number of a local symbol, `local <n>`.
fn local_id(symbol: &str) -> Option<u32> {
    symbol.strip_prefix(LOCAL)?.parse().ok()
}

/// A global symbol's package name and descriptors: it is
/// `<scheme> <manager> <package> <version> <descriptors>`, where a space inside one
/// of the first four is written as two.
fn split_symbol(symbol: &str) -> Option<(&str, &str)> {
    let mut fields = [""; 4];
    let mut rest = symbol;
    for field in &mut fields {
        let mut at = 0;
        loop {
            let space = at + rest[at..].find(' ')?;
            if rest[space + 1..].starts_with(' ') {
                at = space + 2;
            } else {
                *field = &rest[..space];
                rest = &rest[space + 1..];
                break;
            }
        }
    }
    Some((fields[2], rest))
}

/// An outside symbol as it is recorded: its package and descriptors, so that its
/// version does not matter and two packages stay apart. The whole symbol when it is
/// not of that form.
fn outside(symbol: &str) -> String {
    match split_symbol(symbol) {
        Some((package, descriptors)) => format!("{package} {descriptors}"),
        None => symbol.to_string(),
    }
}

/// The first byte of an encoding: which encoding it is. A stored entry has it only
/// behind its own version byte, which moved when the definitions and implementations
/// were added after the files.
const ENCODING: u8 = 2;

impl Positions {
    /// A deterministic encoding, versioned by its first byte: the count of off-leaf
    /// occurrences, the files, the definitions in the same form, then each
    /// implementation as its places and what it implements.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![ENCODING];
        put(&mut out, u64::from(self.off_leaf));
        put_files(&mut out, &self.files);
        put_files(&mut out, &self.definitions);
        put(&mut out, self.implements.len() as u64);
        for implements in &self.implements {
            put_places(&mut out, &implements.from);
            put_what(&mut out, &implements.to);
        }
        out
    }

    /// Reads what [`Positions::encode`] wrote.
    pub fn decode(bytes: &[u8]) -> Result<Positions, IndexError> {
        let mut r = Reader {
            bytes,
            at: 0,
            of: "positions",
        };
        let version = r.byte()?;
        if version != ENCODING {
            return Err(IndexError::Unreadable(format!(
                "positions of encoding {version}, not {ENCODING}"
            )));
        }
        let off_leaf = r.u32()?;
        let files = r.files()?;
        let definitions = r.files()?;
        let mut implements = Vec::new();
        for _ in 0..r.count()? {
            implements.push(Implements {
                from: r.places()?,
                to: r.what()?,
            });
        }
        if r.at != bytes.len() {
            return Err(r.error("bytes after the end"));
        }
        Ok(Positions {
            files,
            off_leaf,
            definitions,
            implements,
        })
    }
}

fn put_files(out: &mut Vec<u8>, files: &[FilePositions]) {
    put(out, files.len() as u64);
    for file in files {
        put_str(out, &file.path);
        put(out, file.names.len() as u64);
        for name in &file.names {
            put_range(out, &name.range);
            put_what(out, &name.what);
        }
    }
}

fn put_places(out: &mut Vec<u8>, places: &[Place]) {
    put(out, places.len() as u64);
    for place in places {
        put_str(out, &place.path);
        put_range(out, &place.range);
    }
}

fn put_what(out: &mut Vec<u8>, what: &What) {
    match what {
        What::Local(n) => {
            out.push(0);
            put(out, u64::from(*n));
        }
        What::Defined(places) => {
            out.push(1);
            put_places(out, places);
        }
        What::Outside(s) => {
            out.push(2);
            put_str(out, s);
        }
        What::Module {
            name,
            defined,
            outside,
        } => {
            out.push(3);
            put_str(out, name);
            put(out, defined.len() as u64);
            for path in defined {
                put_str(out, path);
            }
            put_str(out, outside);
        }
    }
}

/// Appends `n` as a LEB128 varint.
pub(crate) fn put(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

pub(crate) fn put_str(out: &mut Vec<u8>, s: &str) {
    put(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn put_range(out: &mut Vec<u8>, range: &Range<usize>) {
    put(out, range.start as u64);
    put(out, range.end as u64);
}

/// Reads what [`put`] and [`put_str`] wrote; `of` names what is read in its errors.
pub(crate) struct Reader<'b> {
    pub(crate) bytes: &'b [u8],
    pub(crate) at: usize,
    pub(crate) of: &'static str,
}

impl Reader<'_> {
    pub(crate) fn error(&self, what: &str) -> IndexError {
        IndexError::Unreadable(format!("{} at byte {}: {what}", self.of, self.at))
    }

    pub(crate) fn byte(&mut self) -> Result<u8, IndexError> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| self.error("cut short"))?;
        self.at += 1;
        Ok(b)
    }

    fn varint(&mut self) -> Result<u64, IndexError> {
        let mut n = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            n |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err(self.error("a number too long"))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, IndexError> {
        let n = self.varint()?;
        u32::try_from(n).map_err(|_| self.error("a number too large"))
    }

    fn usize(&mut self) -> Result<usize, IndexError> {
        let n = self.varint()?;
        usize::try_from(n).map_err(|_| self.error("a number too large"))
    }

    /// A count of items each at least one byte long, so no more than the bytes left.
    pub(crate) fn count(&mut self) -> Result<usize, IndexError> {
        let n = self.usize()?;
        if n > self.bytes.len() - self.at {
            return Err(self.error("a count past the end"));
        }
        Ok(n)
    }

    fn range(&mut self) -> Result<Range<usize>, IndexError> {
        Ok(self.usize()?..self.usize()?)
    }

    fn files(&mut self) -> Result<Vec<FilePositions>, IndexError> {
        let mut files = Vec::new();
        for _ in 0..self.count()? {
            let path = self.string()?;
            let mut names = Vec::new();
            for _ in 0..self.count()? {
                names.push(NameAt {
                    range: self.range()?,
                    what: self.what()?,
                });
            }
            files.push(FilePositions { path, names });
        }
        Ok(files)
    }

    fn places(&mut self) -> Result<Vec<Place>, IndexError> {
        let mut places = Vec::new();
        for _ in 0..self.count()? {
            places.push(Place {
                path: self.string()?,
                range: self.range()?,
            });
        }
        Ok(places)
    }

    fn what(&mut self) -> Result<What, IndexError> {
        Ok(match self.byte()? {
            0 => What::Local(self.u32()?),
            1 => What::Defined(self.places()?),
            2 => What::Outside(self.string()?),
            3 => {
                let name = self.string()?;
                let mut defined = Vec::new();
                for _ in 0..self.count()? {
                    defined.push(self.string()?);
                }
                What::Module {
                    name,
                    defined,
                    outside: self.string()?,
                }
            }
            tag => return Err(self.error(&format!("no kind of name {tag}"))),
        })
    }

    pub(crate) fn string(&mut self) -> Result<String, IndexError> {
        let n = self.count()?;
        let bytes = &self.bytes[self.at..self.at + n];
        self.at += n;
        String::from_utf8(bytes.to_vec()).map_err(|_| self.error("a string not UTF-8"))
    }
}
