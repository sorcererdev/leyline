//! An index made from sources, as an indexer would write it, for tests: every
//! definition's own name and every file's module is defined, and a test adds the
//! references it wants.

use std::collections::BTreeSet;
use std::ops::Range;

use protobuf::Message;
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::{
    Budget, Grammars, Language, address, for_path, parse_address, parse_file,
};

use crate::Positions;
use crate::domain::entry::Entry;
use crate::domain::index::{Document, Index, Occurrence, Relation};

/// Lets runs of the indexer go on again after [`crate::stop_runs`], which holds for the
/// whole process: for a test of stopping, in a test binary of its own.
#[doc(hidden)]
pub fn resume_runs() {
    crate::adapters::runner::resume_runs();
}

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
    /// Every definition's own name and every file's module get a definition occurrence, with a
    /// symbol made from the address.
    ///
    /// A definition's symbol is its address with the `#<n>` that tells apart
    /// definitions of the same name removed, so that they share it. A module's is the
    /// file's path without its extension, `/` written `.`, then [`MODULE`]; a package's
    /// own file ([`PACKAGE`]) below the root is named after its directory; it is
    /// defined at line 0, column 0. The files are parsed with the tests' grammars.
    pub fn new(language: &'static Language, files: &[(&str, &str)]) -> FakeIndex {
        let language = grammars().ready(language).unwrap_or_else(|e| panic!("{e}"));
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

    /// A repository symbol that is not a definition: `at` refers to the symbol defined at the
    /// leaf `defined_at`.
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

    /// No occurrence at `at` any more, whatever its symbol.
    pub fn without(mut self, at: At) -> Self {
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
        let text = file.text.clone();
        file.occurrences
            .retain(|o| byte_range_of(&text, o) != Some(range.clone()));
        self
    }

    /// This index carried through renaming the definitions at `addresses` to `new`, as
    /// an indexer would write it for the files so edited: in each file of a language
    /// the engine reads, each identifier leaf spelled as their own name (the last part
    /// of the first address) that an occurrence of their symbols covers, whole or within
    /// a longer range, is written `new`, and every occurrence after it moves with it.
    /// The symbols stay as they were. A name the index has no occurrence of theirs over,
    /// such as an export entry, is not rewritten, so an occurrence after one on its line
    /// is not moved; [`FakeIndex::renamed_with`] names such leaves.
    pub fn renamed(&self, addresses: &[&str], new: &str) -> FakeIndex {
        self.renamed_with(addresses, new, &[])
    }

    /// [`FakeIndex::renamed`], with the leaves `also` rewritten too: names the engine
    /// settles on the renamed definitions where the index does not.
    pub fn renamed_with(&self, addresses: &[&str], new: &str, also: &[At]) -> FakeIndex {
        let symbols: BTreeSet<String> = addresses.iter().map(|a| symbol(a)).collect();
        let old = addresses.first().map_or(String::new(), |a| {
            let (_, name) = parse_address(a);
            let last = name.rsplit('.').next().unwrap_or(name);
            last.rsplit_once('#')
                .filter(|(_, n)| n.bytes().all(|b| b.is_ascii_digit()))
                .map_or(last, |(part, _)| part)
                .to_string()
        });
        let files = self
            .files
            .iter()
            .map(|f| {
                let read = for_path(&f.path).is_some();
                let more: Vec<Range<usize>> = also
                    .iter()
                    .filter(|At(path, _, _)| *path == f.path)
                    .map(|&At(_, text, n)| {
                        f.leaves
                            .iter()
                            .filter(|r| &f.text[(*r).clone()] == text)
                            .nth(n.checked_sub(1).expect("leaves are counted from 1"))
                            .unwrap_or_else(|| panic!("no leaf {text} #{n} in {}", f.path))
                            .clone()
                    })
                    .collect();
                let covers: Vec<Range<usize>> = f
                    .occurrences
                    .iter()
                    .filter(|o| symbols.contains(&o.symbol))
                    .filter_map(|o| byte_range_of(&f.text, o))
                    .collect();
                let edited: Vec<Range<usize>> = f
                    .leaves
                    .iter()
                    .filter(|r| read && f.text[(*r).clone()] == old)
                    .filter(|r| {
                        more.contains(r)
                            || covers.iter().any(|c| c.start <= r.start && r.end <= c.end)
                    })
                    .cloned()
                    .collect();
                let carry = |byte: usize| {
                    let before = edited.iter().filter(|r| r.end <= byte).count();
                    (byte + before * new.len()) - before * old.len()
                };
                let mut text = String::new();
                let mut from = 0;
                for r in &edited {
                    text.push_str(&f.text[from..r.start]);
                    text.push_str(new);
                    from = r.end;
                }
                text.push_str(&f.text[from..]);
                let occurrences = f
                    .occurrences
                    .iter()
                    .map(|o| match byte_range_of(&f.text, o) {
                        Some(r) => occurrence(
                            &text,
                            carry(r.start)..carry(r.end),
                            o.symbol.clone(),
                            o.definition,
                        ),
                        None => o.clone(),
                    })
                    .collect();
                FakeFile {
                    path: f.path.clone(),
                    leaves: f
                        .leaves
                        .iter()
                        .map(|r| carry(r.start)..carry(r.end))
                        .collect(),
                    text,
                    occurrences,
                }
            })
            .collect();
        FakeIndex {
            files,
            others: self.others,
            relations: self.relations.clone(),
        }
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

/// The bytes of `text` an occurrence of it covers, its columns being UTF-16 code units;
/// None when its line or a column is not there.
fn byte_range_of(text: &str, o: &Occurrence) -> Option<Range<usize>> {
    let line_start = if o.line == 0 {
        0
    } else {
        text.match_indices('\n').nth(o.line as usize - 1)?.0 + 1
    };
    let line = &text[line_start..];
    let line = &line[..line.find('\n').unwrap_or(line.len())];
    let byte = |column: u32| {
        let mut units = 0;
        for (i, c) in line.char_indices() {
            if units == column {
                return Some(line_start + i);
            }
            units += c.len_utf16() as u32;
        }
        (units == column).then_some(line_start + line.len())
    };
    Some(byte(o.start)?..byte(o.end)?)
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
