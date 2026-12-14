//! An index made from sources, as an indexer would write it, for tests: every
//! definition's own name and every file's module is defined, and a test adds the
//! references it wants.

use std::collections::BTreeSet;
use std::ops::Range;

use protobuf::Message;
use sorcerer_leyline_lang::{Budget, Language, address, parse_address, parse_file};

use crate::Positions;
use crate::entry::Entry;
use crate::index::{Document, Index, Occurrence, Relation};

/// The positions in what the dependency store holds for a key. That is an entry: a
/// header of the files not covered, then the positions' bytes. An error is the entry's
/// not being readable.
pub fn stored_positions(bytes: &[u8]) -> Result<Positions, String> {
    Entry::decode(bytes).map(|entry| entry.positions)
}

/// A leaf of a file: its path, its text, and which leaf with that text it is, the
/// first being 1.
pub struct At<'a>(pub &'a str, pub &'a str, pub usize);

/// An index of some files, written by no indexer. Columns are UTF-16 code units.
pub struct FakeIndex {
    files: Vec<FakeFile>,
    /// How many symbols [`FakeIndex::other`] has made.
    others: u32,
    /// The implementations [`FakeIndex::implements`] and the like have added.
    relations: Vec<Relation>,
}

struct FakeFile {
    path: String,
    text: String,
    /// The identifier leaves of the file, in source order.
    leaves: Vec<Range<usize>>,
    occurrences: Vec<Occurrence>,
}

/// The scheme, manager, package and version of a symbol of the files.
const HERE: &str = "fake . repo 0";
/// The same, of a symbol made by [`FakeIndex::outside`].
const ELSEWHERE: &str = "fake . elsewhere 1.0";
/// The end of a module's symbol.
const MODULE: &str = "/__init__:";
/// The stem of a package's own file: its module is named after its directory.
const PACKAGE: &str = "__init__";
/// The symbol roles of a definition and of a read.
const DEFINITION: i32 = 1;
const READ: i32 = 8;

impl FakeIndex {
    /// Every definition's own name and every file's module get a definition occurrence, with a symbol made from the address.
    ///
    /// A definition's symbol is its address with the `#<n>` that tells apart
    /// definitions of the same name removed, so that they share it. A module's is the
    /// file's path without its extension, `/` written `.`, then [`MODULE`]; a package's
    /// own file ([`PACKAGE`]) below the root is named after its directory; it is
    /// defined at line 0, column 0.
    pub fn new(language: &'static Language, files: &[(&str, &str)]) -> FakeIndex {
        let files = files
            .iter()
            .map(|&(path, text)| {
                let parsed = parse_file(language, text.as_bytes(), Budget::unlimited())
                    .unwrap_or_else(|_| unreachable!("an unlimited budget is never exceeded"));
                let defs = &parsed.defs().defs;
                let mut leaves = BTreeSet::new();
                let mut occurrences = vec![Occurrence {
                    line: 0,
                    start: 0,
                    end: 0,
                    symbol: module_symbol(path),
                    definition: true,
                }];
                for (i, def) in defs.iter().enumerate() {
                    let names = parsed
                        .names(i, &[])
                        .unwrap_or_else(|_| unreachable!("an unlimited budget"))
                        .unwrap_or_default();
                    leaves.extend(names.into_iter().map(|n| (n.range.start, n.range.end)));
                    let own = parsed.own_name_ranges(i).unwrap_or_default();
                    for range in own {
                        leaves.insert((range.start, range.end));
                        if i > 0 {
                            occurrences.push(occurrence(
                                text,
                                range,
                                symbol(&address(path, &def.name)),
                                true,
                            ));
                        }
                    }
                }
                FakeFile {
                    path: path.to_string(),
                    text: text.to_string(),
                    leaves: leaves.into_iter().map(|(s, e)| s..e).collect(),
                    occurrences,
                }
            })
            .collect();
        FakeIndex {
            files,
            others: 0,
            relations: Vec::new(),
        }
    }

    /// `at` refers to the definition or module at `to_address`.
    pub fn refer(self, at: At, to_address: &str) -> Self {
        self.with(at, symbol(to_address), false)
    }

    /// The `nth` (1-based) place where `text` occurs in the file's source, whatever
    /// its nodes (`._a`, `explicit as shown`), refers to `to_address`. Panics when the
    /// file has fewer occurrences: a fixture that names a place it does not have is
    /// broken.
    pub fn refer_text(self, path: &str, text: &str, nth: usize, to_address: &str) -> Self {
        self.with_text(path, text, nth, symbol(to_address))
    }

    /// Adds an occurrence of `symbol` at the `nth` (1-based) place `text` occurs in the
    /// file's source.
    fn with_text(mut self, path: &str, text: &str, nth: usize, symbol: String) -> Self {
        let file = self
            .files
            .iter_mut()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("no file {path}"));
        let (start, _) = file
            .text
            .match_indices(text)
            .nth(nth.checked_sub(1).expect("occurrences are counted from 1"))
            .unwrap_or_else(|| panic!("no occurrence {nth} of {text:?} in {path}"));
        let o = occurrence(&file.text, start..start + text.len(), symbol, false);
        file.occurrences.push(o);
        self
    }

    /// The leaf refers to a module the index names `name` and defines nowhere: the
    /// symbol of a module of the files written `name`, so defined only if one of the
    /// files is that module (the index names a relative import's module without its
    /// levels, which may be another module's name).
    pub fn module(self, at: At, name: &str) -> Self {
        self.with(at, named_module_symbol(HERE, name), false)
    }

    /// The same at the `nth` (1-based) place `text` occurs in the file's source
    /// (`..base`, `base as sib`), whatever its nodes.
    pub fn module_text(self, path: &str, text: &str, nth: usize, name: &str) -> Self {
        self.with_text(path, text, nth, named_module_symbol(HERE, name))
    }

    /// The same, in another package (a standard-library module).
    pub fn outside_module(self, at: At, name: &str) -> Self {
        self.with(at, named_module_symbol(ELSEWHERE, name), false)
    }

    /// `at` is the local numbered `id`.
    pub fn local(self, at: At, id: u32) -> Self {
        self.with(at, format!("local {id}"), false)
    }

    /// `at` refers to a symbol of the package `elsewhere`, with these descriptors.
    pub fn outside(self, at: At, descriptors: &str) -> Self {
        self.with(at, format!("{ELSEWHERE} {descriptors}"), false)
    }

    /// A repository symbol that is not a definition: `at` refers to the symbol defined at the leaf `defined_at`.
    pub fn other(mut self, at: At, defined_at: At) -> Self {
        self.others += 1;
        let symbol = format!("{HERE} `other {}`.", self.others);
        self.with(defined_at, symbol.clone(), true)
            .with(at, symbol, false)
    }

    /// A defining occurrence at `at` of the symbol of the definition or module at
    /// `address`, which is no definition's own name.
    pub fn define(self, at: At, address: &str) -> Self {
        self.with(at, symbol(address), true)
    }

    /// The definition at `address` implements the one at `of`; both are addresses of the
    /// tree.
    pub fn implements(mut self, address: &str, of: &str) -> Self {
        self.relations.push(Relation {
            symbol: symbol(address),
            of: symbol(of),
        });
        self
    }

    /// The definition at `address` implements a symbol of the package `elsewhere`, with
    /// these descriptors.
    pub fn implements_outside(mut self, address: &str, descriptors: &str) -> Self {
        self.relations.push(Relation {
            symbol: symbol(address),
            of: format!("{ELSEWHERE} {descriptors}"),
        });
        self
    }

    pub fn index(&self) -> Index {
        Index {
            tool: "fake".to_string(),
            tool_version: "0".to_string(),
            documents: self
                .files
                .iter()
                .map(|f| Document {
                    path: f.path.clone(),
                    occurrences: f.occurrences.clone(),
                })
                .collect(),
            relations: self.relations.clone(),
            multi_line: 0,
        }
    }

    /// [`FakeIndex::index`] in SCIP's binary form.
    pub fn scip(&self) -> Vec<u8> {
        let index = self.index();
        let mut scip = scip::types::Index::new();
        let tool = scip
            .metadata
            .mut_or_insert_default()
            .tool_info
            .mut_or_insert_default();
        tool.name = index.tool;
        tool.version = index.tool_version;
        for d in index.documents {
            let mut document = scip::types::Document::new();
            document.relative_path = d.path;
            for o in d.occurrences {
                let mut occurrence = scip::types::Occurrence::new();
                occurrence.range = [o.line, o.start, o.end]
                    .map(|n| i32::try_from(n).expect("a small file"))
                    .to_vec();
                occurrence.symbol = o.symbol;
                occurrence.symbol_roles = if o.definition { DEFINITION } else { READ };
                document.occurrences.push(occurrence);
            }
            scip.documents.push(document);
        }
        for r in index.relations {
            let mut info = scip::types::SymbolInformation::new();
            info.symbol = r.symbol;
            let mut relationship = scip::types::Relationship::new();
            relationship.symbol = r.of;
            relationship.is_implementation = true;
            info.relationships.push(relationship);
            scip.external_symbols.push(info);
        }
        scip.write_to_bytes()
            .unwrap_or_else(|e| unreachable!("an index in memory is written: {e}"))
    }

    /// Adds an occurrence of `symbol` at `at`.
    fn with(mut self, at: At, symbol: String, definition: bool) -> Self {
        let At(path, text, n) = at;
        let file = self
            .files
            .iter_mut()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("no file {path}"));
        let range = file
            .leaves
            .iter()
            .filter(|r| &file.text[(*r).clone()] == text)
            .nth(n.checked_sub(1).expect("leaves are counted from 1"))
            .unwrap_or_else(|| panic!("no leaf {text} #{n} in {path}"))
            .clone();
        let o = occurrence(&file.text, range, symbol, definition);
        file.occurrences.push(o);
        self
    }
}

/// The symbol of the definition or module at `address`.
fn symbol(address: &str) -> String {
    let (path, name) = parse_address(address);
    if name.is_empty() {
        return module_symbol(path);
    }
    let name: Vec<&str> = name
        .split('.')
        .map(|part| {
            part.rsplit_once('#')
                .filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit()))
                .map_or(part, |(part, _)| part)
        })
        .collect();
    format!("{HERE} `{path}:{}`.", name.join("."))
}

/// The symbol of the module of the file at `path`.
fn module_symbol(path: &str) -> String {
    let (dir, file) = path.rsplit_once('/').map_or(("", path), |(d, f)| (d, f));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let name = match (dir, stem) {
        ("", _) => stem.to_string(),
        (_, PACKAGE) => dir.replace('/', "."),
        _ => format!("{}.{stem}", dir.replace('/', ".")),
    };
    named_module_symbol(HERE, &name)
}

/// The symbol of the module named `name` in the package `package` (scheme, manager,
/// package and version).
fn named_module_symbol(package: &str, name: &str) -> String {
    format!("{package} `{name}`{MODULE}")
}

/// An occurrence at the bytes `range` of `text`, within one line.
fn occurrence(text: &str, range: Range<usize>, symbol: String, definition: bool) -> Occurrence {
    let line_start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let column = |byte: usize| text[line_start..byte].encode_utf16().count() as u32;
    Occurrence {
        line: text[..range.start].matches('\n').count() as u32,
        start: column(range.start),
        end: column(range.end),
        symbol,
        definition,
    }
}
