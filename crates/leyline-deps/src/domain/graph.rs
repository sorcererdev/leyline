//! The reference graph of a tree: each name of each definition classified by what the
//! index says it is (design 8.3, 8.4), and the edges from each definition to the
//! definitions it refers to.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::members::{container, own_name};
use sorcerer_leyline_lang::domain::names::Name;
use sorcerer_leyline_lang::domain::parsed::{ImportShape, ImportStatement, ParsedFile};

use super::exports::{Exports, ModuleFile};
use super::modules::{Imports, Named, Resolved, file_in, package_dir, resolve};
use super::positions::{NameAt, Place, Positions, What};

/// A file of the tree, parsed.
#[derive(Clone, Copy)]
pub struct TreeFile<'a> {
    pub path: &'a str,
    pub parsed: &'a ParsedFile<'a>,
}

/// A definition of the graph: an index into [`Graph::defs`].
pub type DefId = u32;

/// A definition of a file of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphDef {
    /// The index of its file in the files given to [`graph`].
    pub file: u32,
    /// Its index among its file's definitions, the module being 0.
    pub index: u32,
    pub address: String,
}

/// What one name of a definition is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// Inside a node that binds names: no use, whatever the index says.
    Binds,
    /// A local, numbered from 1 by its first occurrence in the definition.
    Local(u32),
    /// A reference to definitions, in address order; a container is followed by its
    /// implied members, in address order.
    Defs(Vec<DefId>),
    /// A symbol the repository does not define: its package and descriptors.
    Outside(String),
    /// Defined in the repository, but not a definition of the tree; written as its text.
    Text,
    /// The index says nothing at it.
    Unresolved,
}

/// The names of one definition, and what each is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefNames {
    /// The names the `meaning` walk writes, in the order it writes them, by byte range.
    pub written: Vec<(Range<usize>, Use)>,
    /// The names it does not write, in source order.
    pub hidden: Vec<Use>,
    /// Index for index with `hidden`, each name's bytes in the file.
    pub hidden_at: Vec<Range<usize>>,
    /// The names that are [`Use::Unresolved`] because every definition the index gave
    /// was turned away (those `distrusted` counts), by start: each name's bytes, with
    /// the definitions turned away, sorted, each once.
    pub turned_away: Vec<(Range<usize>, Vec<DefId>)>,
    /// The names the index says are a module's symbol ([`What::Module`]), whatever
    /// they were given, by start.
    pub module_symbols: Vec<Range<usize>>,
    /// Each name inside a node that binds names ([`Use::Binds`]), by start, with what it
    /// names, sorted, each once: for a symbol the index defines in the tree, the
    /// definitions a name outside such a node would refer to, without the members only
    /// implied by their container; for a module's symbol, the module of the file the
    /// statement means there, as [`module_references`] gives it, when that file is among
    /// those given; else nothing. The second name of an import alias names nothing.
    pub bound: Vec<(Range<usize>, Vec<DefId>)>,
    /// How many names, written or hidden, outside the nodes that bind (design 8.9): a
    /// name inside an import is never unresolved, so counting it would flatter the share
    /// resolved.
    pub names: u32,
    /// How many of them are [`Use::Unresolved`].
    pub unresolved: u32,
    /// How many of the unresolved the index said were definitions of another name.
    pub distrusted: u32,
    /// Names the engine resolved by the module lookup (design 6.2): not unresolved,
    /// not distrusted.
    pub recovered: u32,
    /// Of those, bare names the index said were a module.
    pub recovered_bare: u32,
}

/// A name the index says is a module, and the file the engine gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRef {
    pub path: String,
    pub range: Range<usize>,
    pub name: String,
    pub file: Option<String>,
}

/// By path, then start, then end, then name, then file.
impl Ord for ModuleRef {
    fn cmp(&self, other: &ModuleRef) -> std::cmp::Ordering {
        (
            &self.path,
            self.range.start,
            self.range.end,
            &self.name,
            &self.file,
        )
            .cmp(&(
                &other.path,
                other.range.start,
                other.range.end,
                &other.name,
                &other.file,
            ))
    }
}

impl PartialOrd for ModuleRef {
    fn partial_cmp(&self, other: &ModuleRef) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Every definition of a tree and what each refers to. The default is the graph of a
/// tree with no file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graph {
    /// By path, then index in the file.
    pub defs: Vec<GraphDef>,
    /// Index for index with `defs`.
    pub names: Vec<DefNames>,
    /// The definitions each refers to, written or hidden: sorted, without duplicates. A
    /// definition that refers to itself is in its own list.
    pub uses: Vec<Vec<DefId>>,
    /// The inverse of `uses`: sorted, without duplicates.
    pub used_by: Vec<Vec<DefId>>,
    /// The outside symbols each refers to: sorted, without duplicates.
    pub outside: Vec<Vec<String>>,
    /// Occurrences on no name of a definition: those `positions` counted, and the names
    /// of `positions` in the files given whose range is no name of any definition of
    /// the file. Names of `positions` in a file not among those given are not counted.
    pub off_leaf: u32,
    /// The names of `positions` in the files given whose range is no name of any
    /// definition of the file: the index of the file among the files given, and the
    /// range. By path, then start. `off_leaf` counts them.
    pub on_no_name: Vec<(u32, Range<usize>)>,
    /// How many names the index said were definitions of another name, and which are
    /// unresolved for it.
    pub distrusted: u32,
    /// How many names the engine resolved by the module lookup, over the definitions.
    pub recovered: u32,
    /// Of those, bare names the index said were a module.
    pub recovered_bare: u32,
    /// For each definition, the definitions it uses only through recovered names:
    /// sorted, a subset of `uses`.
    pub recovered_uses: Vec<Vec<DefId>>,
    /// Each definition by address.
    by_address: BTreeMap<String, DefId>,
    /// What the top level of each module binds, as the build read it, with no answer
    /// remembered: [`crate::top_level_binding`] asks it. Its size is that of what each
    /// module's own top level binds.
    pub(crate) exports: Exports,
}

/// What the language's data says the graph needs.
#[derive(Clone, Copy, Debug)]
pub struct Rules<'a> {
    /// Node kinds that bind names without using them.
    pub binds: &'a [String],
    /// Node kinds of an import alias.
    pub alias: &'a [String],
    /// Node kinds of a star import.
    pub star: &'a [String],
    /// What separates the parts of a module's name (`ModuleRule::separator`).
    pub separator: &'a str,
    /// The candidate files of a module, with `{name}` for its name as a path
    /// (`ModuleRule::files`).
    pub module_files: &'a [String],
    /// Members a class has without defining them.
    pub implied_members: &'a [String],
    /// Node kinds whose text is levels of an import statement.
    pub level: &'a [String],
    /// The field of an import statement that holds its module.
    pub module_field: &'a str,
    /// The field of an import statement that holds each imported name.
    pub name_field: &'a str,
    /// A query whose capture `callee` is the name a call calls (`calls.scm`), if the
    /// language gives one.
    pub calls: Option<&'a str>,
    /// A query of the bases each class names (`bases` of `deps.toml`), if the language
    /// gives one.
    pub bases: Option<&'a str>,
}

impl Rules<'_> {
    /// Where the parts of an import statement are, by these rules.
    pub fn import_shape(&self) -> ImportShape<'_> {
        ImportShape {
            binds: self.binds,
            star: self.star,
            alias: self.alias,
            level: self.level,
            separator: self.separator,
            module_field: self.module_field,
            name_field: self.name_field,
        }
    }
}

/// The graph of `files`, by what `positions` says, in any order of `files`: the
/// definitions are ordered by path then index, and [`GraphDef::file`] says where in
/// `files` each one's file is. Paths are distinct.
///
/// Each name of each definition (`ParsedFile::names` under `binds`) is, in this order:
/// [`Use::Binds`] inside a node of a kind in `binds`; [`Use::Unresolved`] when no name
/// of `positions` has exactly its range; a local or outside as the index says; for a
/// module's symbol, the module of the file the import statements of its file give it
/// ([`module_references`] lists them), else outside under the symbol's own name; for a
/// symbol defined in the repository, the definitions whose own name is at one of its
/// places (a file not among `files` has none), else [`Use::Text`].
/// A reference by another name is not trusted (design 8.3): a definition other than a
/// module is kept only when its own name without its ordinal is the leaf's text, or
/// when both are texts of identifier leaves inside one same node of a kind in `alias`
/// in the leaf's file (an import alias, `from a import f as g`). A leaf all of whose
/// definitions are turned away is [`Use::Unresolved`], and counted in
/// [`DefNames::distrusted`] and [`Graph::distrusted`].
///
/// The file of a module's symbol `N` at a name outside import statements is the first
/// of these that gives one (module-file design, 6.3), the candidate files and the
/// separator being those of `rules`:
/// 2. when the bytes just before the name are not `separator`, and an import statement
///    of the file binds its text: the file that statement means at that imported name.
///    Of several statements, the last one before the name whose owner is the name's
///    definition or one that contains it, else the first in the file. This decides,
///    a file or none;
/// 3. when the name directly follows, across exactly `separator`, a name of the same
///    definition that refers to exactly one module whose file is a package's: the
///    candidate file of `N` as a path in that package's directory, else of `N`'s last
///    name;
/// 4. when the index defines `N`: the files it defines it in that are among `files`,
///    all of them; none among them, none;
/// 5. when the bytes just before the name are not `separator`, and the file has a
///    top-level star import whose module path is `N`: the module of the last of them,
///    a file or none;
/// 6. none.
///
/// The index's definition is asked by 2 and 5 only for a statement with no level.
/// When several names of `positions` have exactly a leaf's range, the first of them in
/// the order of `positions` (by what they are) is the one taken.
/// A reference to a container that is kept also refers to its direct members whose own
/// name is in `implied_members`.
///
/// Two names the index gets wrong are then looked up in a module (star re-exports
/// design, 6.2), by what the module's top level binds ([`crate::domain::exports`]):
/// - a name that is [`Use::Unresolved`] and that directly follows, across exactly
///   `separator`, a name of the same definition referring to exactly one module, when
///   that module exports its text;
/// - a bare name the index says is a module, which refers to exactly one module or to
///   none (the six rules gave it no file), whose bytes just before are not
///   `separator`, whose text no import statement of its file other than a star import
///   names, no direct member of its file's module has as its own name, and no name of
///   its file's own top level (definition 0) has without directly following
///   `separator`: the first star import of its file's top level, the last first, whose
///   module exports anything under that text decides; its definitions other than
///   modules are the answer, and if it exports only modules the name is left as it is.
///
/// Such a name is counted in [`DefNames::recovered`] (and the second kind also in
/// [`DefNames::recovered_bare`]), not in `unresolved` nor in `distrusted`. The lists and
/// the separator are those of `rules`.
pub fn graph<'a>(
    files: &[TreeFile<'a>],
    positions: &Positions,
    rules: Rules,
) -> Result<Graph, OverBudget> {
    build(files, positions, rules, None)
}

/// Every name of `positions`, in the files given, that the index says is a module,
/// inside import statements and outside, with the file the six rules give it: by
/// path, then range.
///
/// A name of a definition outside import statements has the file [`graph`] decided for
/// it, before the bare-name lookup of the star re-exports (which may make it another
/// definition); of several files, the first by path. A name inside an import statement
/// has the file rule 1 gives at its range: the file the statement means there, or, at
/// a statement with no level whose module the index defines, the first by path of the
/// files it defines it in that are given. Any other name (on no name of a definition
/// and in no statement, or a second name of the index at the range of one taken) has
/// the first such file by rule 4, else none. Each name is listed once.
pub fn module_references(
    files: &[TreeFile],
    positions: &Positions,
    rules: Rules,
) -> Result<Vec<ModuleRef>, OverBudget> {
    let mut refs = BTreeSet::new();
    build(files, positions, rules, Some(&mut refs))?;
    Ok(refs.into_iter().collect())
}

/// [`graph`], and when `refs` is given, [`module_references`] into it.
fn build<'a>(
    files: &[TreeFile<'a>],
    positions: &Positions,
    rules: Rules,
    mut refs: Option<&mut BTreeSet<ModuleRef>>,
) -> Result<Graph, OverBudget> {
    let shape = rules.import_shape();
    let Rules {
        binds,
        alias,
        star: _,
        separator,
        module_files,
        implied_members,
        level: _,
        module_field: _,
        name_field: _,
        calls: _,
        bases: _,
    } = rules;
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&f| files[f].path);
    let (defs, first) = lay_out_defs(files, &order);
    let by_path = names_by_path(positions);
    let of_files = import_lists(files, &order, shape, alias)?;
    let imports = file_imports(files, &order, &of_files, separator);
    let imports_by_path: BTreeMap<&str, &Imports> = order
        .iter()
        .zip(&imports)
        .map(|(&f, imports)| (files[f].path, imports))
        .collect();
    let targets = Targets::of(
        files,
        &order,
        &first,
        &defs,
        implied_members,
        separator,
        module_files,
        &imports_by_path,
    );
    let mut exports = module_exports(
        files, &order, &first, &by_path, &of_files, &imports, &targets,
    );
    let mut classified = Classified::new(defs.len());
    for ((&f, (statements, aliases)), imports) in order.iter().zip(&of_files).zip(&imports) {
        let file = files[f];
        let at: &[NameAt] = by_path.get(file.path).copied().unwrap_or_default();
        let source = file.parsed.source();
        let (of_defs, leaves) = leaf_names(file, binds)?;
        let separator_bytes = separator.as_bytes();
        let top = top_texts(&of_defs, source, separator_bytes);
        let context = FileContext {
            at,
            path: file.path,
            source,
            aliases,
            alias_leaves: alias_leaves(statements),
            imports,
            module: first[file.path],
            separator: separator_bytes,
            top,
        };
        // The file each module's symbol outside import statements was given, by range.
        let mut decided: BTreeMap<(usize, usize), Option<DefId>> = BTreeMap::new();
        classified.defs_of_file(
            &of_defs,
            file,
            &context,
            &targets,
            &mut exports,
            &mut decided,
        );
        classified.on_no_name.extend(
            at.iter()
                .filter(|n| !leaves.contains(&(n.range.start, n.range.end)))
                .map(|n| (f as u32, n.range.clone())),
        );
        if let Some(refs) = refs.as_deref_mut() {
            refs.extend(file_module_refs(&context, &decided, &targets));
        }
    }
    let (uses, outside, used_by) = use_lists(&classified.names, defs.len());
    exports.forget();
    Ok(Graph {
        by_address: ids_by_address(&defs),
        defs,
        names: classified.names,
        uses,
        used_by: used_by
            .into_iter()
            .map(|s| s.into_iter().collect())
            .collect(),
        outside,
        off_leaf: positions.off_leaf + classified.on_no_name.len() as u32,
        on_no_name: classified.on_no_name,
        distrusted: classified.distrusted,
        recovered: classified.recovered,
        recovered_bare: classified.recovered_bare,
        recovered_uses: classified.recovered_uses,
        exports,
    })
}

/// The definitions of every file, files by path, and the first definition of each file.
fn lay_out_defs<'a>(
    files: &[TreeFile<'a>],
    order: &[usize],
) -> (Vec<GraphDef>, BTreeMap<&'a str, DefId>) {
    let mut defs = Vec::new();
    // The first definition of each file, by path.
    let mut first: BTreeMap<&str, DefId> = BTreeMap::new();
    for &f in order {
        let file = files[f];
        first.insert(file.path, defs.len() as DefId);
        for (i, def) in file.parsed.defs().defs.iter().enumerate() {
            defs.push(GraphDef {
                file: f as u32,
                index: i as u32,
                address: address(file.path, &def.name),
            });
        }
    }
    (defs, first)
}

/// What the index says in each file, by path.
fn names_by_path(positions: &Positions) -> BTreeMap<&str, &[NameAt]> {
    positions
        .files
        .iter()
        .map(|p| (p.path.as_str(), p.names.as_slice()))
        .collect()
}

/// Each definition's id, by address.
fn ids_by_address(defs: &[GraphDef]) -> BTreeMap<String, DefId> {
    defs.iter()
        .enumerate()
        .map(|(d, def)| (def.address.clone(), d as DefId))
        .collect()
}

/// A file's import statements, and its aliases.
type FileImports<'a> = (Vec<ImportStatement>, AliasPairs<'a>);

/// Each file's import statements and aliases, in the order of `order`.
fn import_lists<'a>(
    files: &[TreeFile<'a>],
    order: &[usize],
    shape: ImportShape,
    alias: &[String],
) -> Result<Vec<FileImports<'a>>, OverBudget> {
    let mut of_files = Vec::with_capacity(order.len());
    for &f in order {
        let file = files[f];
        let statements = file.parsed.import_statements(shape)?;
        let aliases = alias_pairs(&file.parsed.alias_groups(alias)?, file.parsed.source());
        of_files.push((statements, aliases));
    }
    Ok(of_files)
}

/// What each file's import statements name, once per file, every file's before any is
/// asked: rule 1 follows a module's own import of a name into another file.
fn file_imports<'s>(
    files: &[TreeFile<'s>],
    order: &[usize],
    of_files: &'s [FileImports],
    separator: &str,
) -> Vec<Imports<'s>> {
    order
        .iter()
        .zip(of_files)
        .map(|(&f, (statements, _))| Imports::of(statements, files[f].parsed.source(), separator))
        .collect()
}

/// What the top level of each file binds, every file added before the lookups start.
fn module_exports(
    files: &[TreeFile],
    order: &[usize],
    first: &BTreeMap<&str, DefId>,
    by_path: &BTreeMap<&str, &[NameAt]>,
    of_files: &[FileImports],
    imports: &[Imports],
    targets: &Targets,
) -> Exports {
    let mut exports = Exports::new();
    for ((&f, (statements, aliases)), imports) in order.iter().zip(of_files).zip(imports) {
        let file = files[f];
        exports.add(
            ModuleFile {
                module: first[file.path],
                path: file.path,
                parsed: file.parsed,
                at: by_path.get(file.path).copied().unwrap_or_default(),
                statements,
                imports,
                aliases,
            },
            targets,
        );
    }
    exports.seal();
    exports
}

/// The names of each definition of a file, and the byte ranges of all of them.
type LeafNames = (Vec<Vec<Name>>, BTreeSet<(usize, usize)>);

/// The names in each definition of `file`, and the byte ranges of all of them.
fn leaf_names(file: TreeFile, binds: &[String]) -> Result<LeafNames, OverBudget> {
    let mut leaves: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut of_defs = Vec::with_capacity(file.parsed.defs().defs.len());
    for i in 0..file.parsed.defs().defs.len() {
        let leaf_names = file.parsed.names(i, binds)?.unwrap_or_default();
        leaves.extend(leaf_names.iter().map(|n| (n.range.start, n.range.end)));
        of_defs.push(leaf_names);
    }
    Ok((of_defs, leaves))
}

/// The texts the file's own top level writes, other than right after the separator: a
/// bare name of one of them is not rewritten.
fn top_texts<'a>(of_defs: &[Vec<Name>], source: &'a [u8], separator: &[u8]) -> BTreeSet<&'a [u8]> {
    of_defs
        .first()
        .into_iter()
        .flatten()
        .filter(|n| !after_separator(source, n.range.start, separator))
        .map(|n| &source[n.range.clone()])
        .collect()
}

/// What each definition refers to, what is outside, and the inverse of the first.
type UseLists = (Vec<Vec<DefId>>, Vec<Vec<String>>, Vec<BTreeSet<DefId>>);

/// The uses of each of `defs` definitions, read from `names`: inside, outside, and inverse.
fn use_lists(names: &[DefNames], defs: usize) -> UseLists {
    let mut uses = Vec::with_capacity(defs);
    let mut outside = Vec::with_capacity(defs);
    let mut used_by: Vec<BTreeSet<DefId>> = vec![BTreeSet::new(); defs];
    for (d, def_names) in names.iter().enumerate() {
        let mut to: BTreeSet<DefId> = BTreeSet::new();
        let mut out: BTreeSet<String> = BTreeSet::new();
        for u in def_names.all() {
            match u {
                Use::Defs(ids) => to.extend(ids),
                Use::Outside(s) => {
                    out.insert(s.clone());
                }
                _ => {}
            }
        }
        for &t in &to {
            used_by[t as usize].insert(d as DefId);
        }
        uses.push(to.into_iter().collect());
        outside.push(out.into_iter().collect());
    }
    (uses, outside, used_by)
}

/// What the classification of every file's definitions adds up to.
struct Classified {
    names: Vec<DefNames>,
    recovered_uses: Vec<Vec<DefId>>,
    on_no_name: Vec<(u32, Range<usize>)>,
    distrusted: u32,
    recovered: u32,
    recovered_bare: u32,
}

impl Classified {
    fn new(defs: usize) -> Classified {
        Classified {
            names: Vec::with_capacity(defs),
            recovered_uses: Vec::with_capacity(defs),
            on_no_name: Vec::new(),
            distrusted: 0,
            recovered: 0,
            recovered_bare: 0,
        }
    }

    /// Classifies the names of each definition of one file, in order, and adds them up.
    fn defs_of_file(
        &mut self,
        of_defs: &[Vec<Name>],
        file: TreeFile,
        context: &FileContext,
        targets: &Targets,
        exports: &mut Exports,
        decided: &mut BTreeMap<(usize, usize), Option<DefId>>,
    ) {
        let defs_of_file = &file.parsed.defs().defs;
        for (i, leaf_names) in of_defs.iter().enumerate() {
            let mut ancestors = Vec::new();
            let mut up = container(defs_of_file, i);
            while let Some(c) = up {
                ancestors.push(c);
                up = container(defs_of_file, c);
            }
            let owner = Owner {
                def: i,
                ancestors: &ancestors,
            };
            let (def_names, only_recovered) =
                classify(leaf_names, context, owner, targets, exports, decided);
            self.distrusted += def_names.distrusted;
            self.recovered += def_names.recovered;
            self.recovered_bare += def_names.recovered_bare;
            self.names.push(def_names);
            self.recovered_uses.push(only_recovered);
        }
    }
}

impl DefNames {
    /// What each name is, written then hidden.
    fn all(&self) -> impl Iterator<Item = &Use> {
        self.written.iter().map(|(_, u)| u).chain(&self.hidden)
    }
}

/// Two texts of one alias node of a file, the lesser first: the two names of one
/// definition under an import alias.
pub(crate) type AliasPairs<'s> = BTreeSet<(&'s [u8], &'s [u8])>;

/// The pairs of distinct texts that share a group of `groups`, ranges of `source`. A
/// dotted name on the left of an alias (`a.b as c`) pairs every two of its leaves; that
/// is accepted because the target of such an alias is a module, trusted anyway, and a
/// definition other than a module excused this way needs both the indexer to be wrong
/// and the names to coincide.
pub(crate) fn alias_pairs<'s>(groups: &[Vec<Range<usize>>], source: &'s [u8]) -> AliasPairs<'s> {
    let mut pairs = BTreeSet::new();
    for group in groups {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                let (a, b) = (&source[a.clone()], &source[b.clone()]);
                if a != b {
                    pairs.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
    pairs
}

/// The ranges of the alias leaves of `statements` (`g` in `from a import f as g`).
fn alias_leaves(statements: &[ImportStatement]) -> BTreeSet<(usize, usize)> {
    statements
        .iter()
        .flat_map(|s| &s.imported)
        .filter_map(|imported| imported.alias.as_ref())
        .map(|alias| (alias.start, alias.end))
        .collect()
}

/// What one file gives the classification of its definitions' names.
struct FileContext<'c, 'a> {
    /// What the index says by position in the file.
    at: &'c [NameAt],
    /// The file's path.
    path: &'c str,
    /// The file's bytes.
    source: &'a [u8],
    /// The file's import aliases.
    aliases: &'c AliasPairs<'a>,
    /// The ranges of the alias leaves of the file's import statements.
    alias_leaves: BTreeSet<(usize, usize)>,
    /// What the file's import statements name.
    imports: &'c Imports<'c>,
    /// The id of the file's module.
    module: DefId,
    /// What separates the parts of a module's name.
    separator: &'c [u8],
    /// The texts of the names of the module's own top level (definition 0, written or
    /// hidden, binding or not) that do not directly follow the separator.
    top: BTreeSet<&'a [u8]>,
}

/// The definition whose names are classified, and the definitions that contain it,
/// nearest first, the module (0) last; none for the module itself.
#[derive(Clone, Copy)]
struct Owner<'o> {
    def: usize,
    ancestors: &'o [usize],
}

impl FileContext<'_, '_> {
    /// The modules a module's symbol named `n`, at a name of `owner` starting at `start`
    /// whose text is `text`, refers to, by rules 2 to 6 ([`graph`]); empty for none.
    /// `follows` is the module the name follows across the separator, if it follows
    /// exactly one.
    #[allow(clippy::too_many_arguments)]
    fn module_of(
        &self,
        text: &[u8],
        start: usize,
        n: &str,
        defined: &[String],
        owner: Owner,
        follows: Option<DefId>,
        targets: &Targets,
    ) -> BTreeSet<DefId> {
        let bare = !after_separator(self.source, start, self.separator);
        if bare
            && let Some(named) = self
                .imports
                .binding(text, start, owner.def, owner.ancestors)
        {
            return targets.resolved(&named, n, defined, self.path);
        }
        if let Some(module) = follows
            && let Some(dir) = package_dir(targets.path(module), targets.candidates)
        {
            let package = targets.path(module);
            match targets.top_level_binding(package, text) {
                // The package's own import of the name decides (section 13 item 4). One
                // that gives no file ends this rule: the package's directory is not
                // asked for a name the package imports from elsewhere.
                Some(named) => {
                    let found = targets.resolved(&named, n, defined, package);
                    if !found.is_empty() {
                        return found;
                    }
                }
                None => {
                    let has = |p: &str| targets.module(p);
                    let (separator, candidates) = (targets.separator, targets.candidates);
                    // `n` as a path in the package's directory, else its last name
                    // there, only where the rest of `n` is where the package is (section
                    // 13 item 5; a name of one name is its own last name, asked first).
                    // This is what stops `email.utils` after a package that has a
                    // `utils.py` and binds `utils` other than by an import.
                    let found = file_in(dir, n, separator, candidates, has).or_else(|| {
                        let (rest, last) = n.rsplit_once(separator)?;
                        let rest = rest.replace(separator, "/");
                        let here = dir == rest || dir.ends_with(&format!("/{rest}"));
                        here.then(|| file_in(dir, last, separator, candidates, has))?
                    });
                    if let Some(found) = found {
                        return BTreeSet::from([found]);
                    }
                }
            }
        }
        if !defined.is_empty() {
            return targets.defined_modules(defined);
        }
        if bare && let Some(named) = self.imports.stars_named(n).next() {
            return targets.resolved(&named, n, defined, self.path);
        }
        BTreeSet::new()
    }
}

/// The module references of one file ([`module_references`]); `decided` holds the
/// module each name of a definition outside import statements was given, by range.
fn file_module_refs(
    file: &FileContext,
    decided: &BTreeMap<(usize, usize), Option<DefId>>,
    targets: &Targets,
) -> Vec<ModuleRef> {
    let mut refs = Vec::new();
    for at in file.at {
        let What::Module { name, defined, .. } = &at.what else {
            continue;
        };
        let key = (at.range.start, at.range.end);
        let taken = name_at(file.at, &at.range).is_some_and(|w| std::ptr::eq(w, &at.what));
        let module = match decided.get(&key) {
            Some(&module) if taken => module,
            _ => {
                let found = match file.imports.at(&at.range) {
                    Some(named) => targets.resolved(&named, name, defined, file.path),
                    None => targets.defined_modules(defined),
                };
                found.first().copied()
            }
        };
        refs.push(ModuleRef {
            path: file.path.to_string(),
            range: at.range.clone(),
            name: name.clone(),
            file: module.map(|m| targets.path(m).to_string()),
        });
    }
    refs
}

/// Whether the bytes of `source` just before `start` are `separator`.
pub(crate) fn after_separator(source: &[u8], start: usize, separator: &[u8]) -> bool {
    start
        .checked_sub(separator.len())
        .is_some_and(|from| &source[from..start] == separator)
}

/// What the names of one definition are, in source order, and the definitions it uses
/// only through recovered names, sorted.
/// `decided` receives the module each module's symbol was given by rules 2 to 6, by
/// range.
fn classify<'a>(
    leaf_names: &[Name],
    file: &FileContext<'_, 'a>,
    owner: Owner,
    targets: &Targets,
    exports: &mut Exports,
    decided: &mut BTreeMap<(usize, usize), Option<DefId>>,
) -> (DefNames, Vec<DefId>) {
    let mut state = DefClassifier {
        file,
        owner,
        targets,
        exports,
        decided,
        out: DefNames {
            written: Vec::new(),
            hidden: Vec::new(),
            hidden_at: Vec::new(),
            turned_away: Vec::new(),
            module_symbols: Vec::new(),
            bound: Vec::new(),
            names: 0,
            unresolved: 0,
            distrusted: 0,
            recovered: 0,
            recovered_bare: 0,
        },
        locals: BTreeMap::new(),
        through_recovered: BTreeSet::new(),
        through_others: BTreeSet::new(),
        previous: None,
    };
    for name in leaf_names {
        let text = &file.source[name.range.clone()];
        let follows = state.follows(name);
        let (mut u, mut turned_away, module_without_file) = state.name_use(name, text, follows);
        let recovered = state.recover(
            name,
            text,
            follows,
            &mut u,
            &mut turned_away,
            module_without_file,
        );
        state.record(name, u, turned_away, recovered);
    }
    state.finish()
}

/// What the classification of one definition's names holds while it goes.
struct DefClassifier<'x, 'a> {
    file: &'x FileContext<'x, 'a>,
    owner: Owner<'x>,
    targets: &'x Targets<'x>,
    exports: &'x mut Exports,
    /// Receives the module each module's symbol was given by rules 2 to 6, by range.
    decided: &'x mut BTreeMap<(usize, usize), Option<DefId>>,
    out: DefNames,
    /// The index's number of each local, and its number in this definition.
    locals: BTreeMap<u32, u32>,
    /// The definitions reached through recovered names, and through the others.
    through_recovered: BTreeSet<DefId>,
    through_others: BTreeSet<DefId>,
    /// The previous name: where it ends, and the module it is, if exactly one.
    previous: Option<(usize, Option<DefId>)>,
}

impl DefClassifier<'_, '_> {
    /// The module the name follows across the separator, if any name of this definition
    /// ends exactly there; `Some(None)` when that name is not one module.
    fn follows(&self, name: &Name) -> Option<Option<DefId>> {
        self.previous.and_then(|(end, module)| {
            let gap = self.file.source.get(end..name.range.start)?;
            (gap == self.file.separator).then_some(module)
        })
    }

    /// What the index says the name is; with the definitions turned away, when every one
    /// the index gave was, and whether the index says it is a module the six rules gave
    /// no file.
    fn name_use(
        &mut self,
        name: &Name,
        text: &[u8],
        follows: Option<Option<DefId>>,
    ) -> (Use, Vec<DefId>, bool) {
        let file = self.file;
        let targets = self.targets;
        let mut turned_away: Vec<DefId> = Vec::new();
        let mut module_without_file = false;
        let u = if name.binds {
            let bound = self.bound_to(name, text);
            self.out.bound.push((name.range.clone(), bound));
            Use::Binds
        } else {
            match name_at(file.at, &name.range) {
                None => Use::Unresolved,
                Some(What::Local(n)) => {
                    let next = self.locals.len() as u32 + 1;
                    Use::Local(*self.locals.entry(*n).or_insert(next))
                }
                Some(What::Outside(s)) => Use::Outside(s.clone()),
                Some(What::Defined(places)) => {
                    let (u, t) = targets.of_places(places, text, file.aliases);
                    turned_away = t;
                    u
                }
                Some(What::Module {
                    name: n,
                    defined,
                    outside,
                }) => {
                    self.out.module_symbols.push(name.range.clone());
                    let found = file.module_of(
                        text,
                        name.range.start,
                        n,
                        defined,
                        self.owner,
                        follows.flatten(),
                        targets,
                    );
                    self.decided
                        .insert((name.range.start, name.range.end), found.first().copied());
                    if found.is_empty() {
                        module_without_file = true;
                        Use::Outside(outside.clone())
                    } else {
                        targets.defs_use(found)
                    }
                }
            }
        };
        (u, turned_away, module_without_file)
    }

    /// What a name inside a node that binds names names ([`DefNames::bound`]), by what
    /// the index says at it. It records nothing: what the name is stays [`Use::Binds`].
    fn bound_to(&self, name: &Name, text: &[u8]) -> Vec<DefId> {
        let (file, targets) = (self.file, self.targets);
        if file
            .alias_leaves
            .contains(&(name.range.start, name.range.end))
        {
            return Vec::new();
        }
        match name_at(file.at, &name.range) {
            Some(What::Defined(places)) => {
                let (found, _) = targets.found(places, text, file.aliases);
                found.into_iter().collect()
            }
            // The file rule 1 gives at the name, as `module_references` has it.
            Some(What::Module {
                name: n, defined, ..
            }) => {
                let found = match file.imports.at(&name.range) {
                    Some(named) => targets.resolved(&named, n, defined, file.path),
                    None => targets.defined_modules(defined),
                };
                found.first().copied().into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// Looks the name up in a module's exports when the index got it wrong (design 6.2);
    /// whether it did.
    fn recover(
        &mut self,
        name: &Name,
        text: &[u8],
        follows: Option<Option<DefId>>,
        u: &mut Use,
        turned_away: &mut Vec<DefId>,
        module_without_file: bool,
    ) -> bool {
        let (file, targets) = (self.file, self.targets);
        let mut recovered = false;
        if *u == Use::Unresolved
            && let Some(Some(module)) = follows
        {
            let found = self.exports.lookup(module, text);
            if !found.is_empty() {
                *u = targets.defs_use(found.into_iter().collect());
                recovered = true;
                turned_away.clear();
                self.out.recovered += 1;
            }
        } else if !after_separator(file.source, name.range.start, file.separator)
            && !file.top.contains(text)
            && (targets.one_module(u).is_some() || module_without_file)
            && let Some(found) = self
                .exports
                .through_stars(file.module, text, |d| targets.is_module(d))
        {
            *u = targets.defs_use(found.into_iter().collect());
            recovered = true;
            self.out.recovered += 1;
            self.out.recovered_bare += 1;
        }
        recovered
    }

    /// Counts the name and files what it is under written or hidden.
    fn record(&mut self, name: &Name, u: Use, turned_away: Vec<DefId>, recovered: bool) {
        let out = &mut self.out;
        if !turned_away.is_empty() {
            out.distrusted += 1;
            out.turned_away.push((name.range.clone(), turned_away));
        }
        if let Use::Defs(ids) = &u {
            match recovered {
                true => self.through_recovered.extend(ids),
                false => self.through_others.extend(ids),
            }
        }
        self.previous = Some((name.range.end, self.targets.one_module(&u)));
        if u != Use::Binds {
            out.names += 1;
        }
        if u == Use::Unresolved {
            out.unresolved += 1;
        }
        if name.written {
            out.written.push((name.range.clone(), u));
        } else {
            out.hidden.push(u);
            out.hidden_at.push(name.range.clone());
        }
    }

    /// The names, and the definitions reached only through recovered names, sorted.
    fn finish(self) -> (DefNames, Vec<DefId>) {
        let only_recovered = self
            .through_recovered
            .difference(&self.through_others)
            .copied()
            .collect();
        (self.out, only_recovered)
    }
}

/// What the index says at exactly `range`: the first of the names there, if several.
pub(crate) fn name_at<'p>(at: &'p [NameAt], range: &Range<usize>) -> Option<&'p What> {
    let from = at.partition_point(|n| (n.range.start, n.range.end) < (range.start, range.end));
    at.get(from).filter(|n| n.range == *range).map(|n| &n.what)
}

/// Which definitions a place of the index is, and which members a reference to each
/// also refers to.
pub(crate) struct Targets<'a> {
    /// Each file among those given, by path: its first definition.
    first: &'a BTreeMap<&'a str, DefId>,
    /// Each definition's own-name range, by path, start and end.
    own: BTreeMap<(&'a str, usize, usize), Vec<DefId>>,
    /// Each container's direct members whose own name, without its ordinal, is in
    /// `implied_members`, in address order.
    implied: BTreeMap<DefId, Vec<DefId>>,
    /// Each definition's own name without its ordinal, by id.
    bare: Vec<&'a str>,
    defs: &'a [GraphDef],
    /// The path of each file among those given, by its module.
    paths: BTreeMap<DefId, &'a str>,
    /// What separates the parts of a module's name.
    pub(crate) separator: &'a str,
    /// The candidate files of a module, with `{name}` for its name as a path.
    pub(crate) candidates: &'a [String],
    /// What each file's import statements name, by path.
    imports: &'a BTreeMap<&'a str, &'a Imports<'a>>,
}

impl<'a> Targets<'a> {
    #[allow(clippy::too_many_arguments)]
    fn of(
        files: &[TreeFile<'a>],
        order: &[usize],
        first: &'a BTreeMap<&'a str, DefId>,
        defs: &'a [GraphDef],
        implied_members: &[String],
        separator: &'a str,
        candidates: &'a [String],
        imports: &'a BTreeMap<&'a str, &'a Imports<'a>>,
    ) -> Targets<'a> {
        let mut own: BTreeMap<(&'a str, usize, usize), Vec<DefId>> = BTreeMap::new();
        let mut implied: BTreeMap<DefId, Vec<DefId>> = BTreeMap::new();
        let mut bare = Vec::with_capacity(defs.len());
        for &f in order {
            let file = files[f];
            let base = first[file.path];
            let file_defs = &file.parsed.defs().defs;
            for i in 0..file_defs.len() {
                let id = base + i as DefId;
                bare.push(without_ordinal(own_name(file_defs, i)));
                for range in file.parsed.own_name_ranges(i).unwrap_or_default() {
                    own.entry((file.path, range.start, range.end))
                        .or_default()
                        .push(id);
                }
                if let Some(c) = container(file_defs, i)
                    && implied_members
                        .iter()
                        .any(|m| m.as_str() == without_ordinal(own_name(file_defs, i)))
                {
                    implied.entry(base + c as DefId).or_default().push(id);
                }
            }
        }
        for members in implied.values_mut() {
            members.sort_by(|&a, &b| defs[a as usize].address.cmp(&defs[b as usize].address));
        }
        Targets {
            first,
            own,
            implied,
            bare,
            defs,
            paths: first.iter().map(|(&path, &id)| (id, path)).collect(),
            separator,
            candidates,
            imports,
        }
    }

    /// What a leaf whose text is `text`, defined at `places`, is, and, when it is
    /// unresolved because every definition among the places was turned away, those
    /// definitions, sorted, each once; `aliases` are the import aliases of the leaf's
    /// file. A definition is listed once: an implied member that is itself among the
    /// places is listed where its address puts it.
    fn of_places(&self, places: &[Place], text: &[u8], aliases: &AliasPairs) -> (Use, Vec<DefId>) {
        let (found, turned_away) = self.found(places, text, aliases);
        if found.is_empty() {
            return match turned_away.is_empty() {
                false => (Use::Unresolved, turned_away.into_iter().collect()),
                true => (Use::Text, Vec::new()),
            };
        }
        (self.defs_use(found), Vec::new())
    }

    /// The definitions among `places` believed for a leaf whose text is `text`
    /// ([`Targets::trusted`]), and those turned away.
    pub(crate) fn found(
        &self,
        places: &[Place],
        text: &[u8],
        aliases: &AliasPairs,
    ) -> (BTreeSet<DefId>, BTreeSet<DefId>) {
        let mut found: BTreeSet<DefId> = BTreeSet::new();
        let mut turned_away: BTreeSet<DefId> = BTreeSet::new();
        for place in places {
            let ids: &[DefId] = self
                .own
                .get(&(place.path.as_str(), place.range.start, place.range.end))
                .map(Vec::as_slice)
                .unwrap_or_default();
            for &id in ids {
                if self.trusted(id, text, aliases) {
                    found.insert(id);
                } else {
                    turned_away.insert(id);
                }
            }
        }
        (found, turned_away)
    }

    /// The modules of the files of `defined` that are among the files given.
    pub(crate) fn defined_modules(&self, defined: &[String]) -> BTreeSet<DefId> {
        defined
            .iter()
            .filter_map(|path| self.module(path))
            .collect()
    }

    /// The modules `named`, a part of an import statement of the file `from`, refers to
    /// for a module's symbol named `n` that the index defines in `defined` (rule 1):
    /// the file the statement means, following the statement's module's own import of
    /// the name into its file, or, where the index's definition decides, the modules of
    /// `defined` among the files given; empty for none. Every caller of rule 1 asks
    /// here.
    pub(crate) fn resolved(
        &self,
        named: &Named,
        n: &str,
        defined: &[String],
        from: &str,
    ) -> BTreeSet<DefId> {
        let has = |path: &str| self.module(path);
        let bound_in = |file: &str, name: &str| self.top_level_binding(file, name.as_bytes());
        match resolve(
            named,
            n,
            !defined.is_empty(),
            from,
            self.separator,
            self.candidates,
            has,
            bound_in,
        ) {
            Resolved::AsDefined => self.defined_modules(defined),
            Resolved::File(module) => BTreeSet::from([module]),
            Resolved::None => BTreeSet::new(),
        }
    }

    /// What the last top-level import statement of the file at `path` that binds
    /// `text` names; none when the file is not among those given.
    fn top_level_binding(&self, path: &str, text: &[u8]) -> Option<Named<'a>> {
        self.imports.get(path)?.top_level_binding(text)
    }

    /// The path of the file whose module is `module`.
    fn path(&self, module: DefId) -> &'a str {
        self.paths[&module]
    }

    /// A reference to the definitions `found`, not empty: in address order, each
    /// container followed by its implied members, a definition listed once.
    fn defs_use(&self, found: BTreeSet<DefId>) -> Use {
        let mut found: Vec<DefId> = found.into_iter().collect();
        found.sort_by(|&a, &b| self.address(a).cmp(self.address(b)));
        let mut ids = Vec::new();
        for &d in &found {
            ids.push(d);
            let implied = self.implied.get(&d).into_iter().flatten();
            ids.extend(implied.filter(|m| !found.contains(m)));
        }
        Use::Defs(ids)
    }

    /// The module of the file at `path`, if it is among the files given.
    pub(crate) fn module(&self, path: &str) -> Option<DefId> {
        self.first.get(path).copied()
    }

    /// Whether definition `id` is a module.
    fn is_module(&self, id: DefId) -> bool {
        self.defs[id as usize].index == 0
    }

    /// The module `u` refers to, if it refers to exactly one definition and that is a
    /// module.
    fn one_module(&self, u: &Use) -> Option<DefId> {
        match u {
            Use::Defs(ids) if ids.len() == 1 && self.is_module(ids[0]) => Some(ids[0]),
            _ => None,
        }
    }

    /// Whether a leaf whose text is `text` is believed to refer to definition `id`: a
    /// module under any name, another definition by its own name without its ordinal,
    /// or by another name when the two are the two sides of one import alias of the
    /// leaf's file.
    fn trusted(&self, id: DefId, text: &[u8], aliases: &AliasPairs) -> bool {
        if self.is_module(id) {
            return true;
        }
        let name = self.bare[id as usize].as_bytes();
        name == text || aliases.contains(&(text.min(name), text.max(name)))
    }

    fn address(&self, id: DefId) -> &str {
        &self.defs[id as usize].address
    }
}

impl Graph {
    /// The definition at `address`.
    pub fn id(&self, address: &str) -> Option<DefId> {
        self.by_address.get(address).copied()
    }

    /// The names of every definition and how many of them are unresolved.
    pub fn totals(&self) -> (u64, u64) {
        self.names.iter().fold((0, 0), |(n, u), d| {
            (n + u64::from(d.names), u + u64::from(d.unresolved))
        })
    }
}

/// `name` without a trailing `#<digits>` ordinal: `__init__#2` is `__init__`.
pub(crate) fn without_ordinal(name: &str) -> &str {
    match name.rsplit_once('#') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    }
}
