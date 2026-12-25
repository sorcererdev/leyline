//! Which file an import statement's module is, and what a file's import statements
//! bind (module-file design, 6.3). Only statements, source bytes and strings: no tree
//! and no index.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_lang::domain::parsed::ImportStatement;

/// What a candidate file writes for the module's name as a path.
const NAME: &str = "{name}";

/// The candidate files of the module `path` (names joined by `separator`) at `level`
/// from the file `from`, in the order of `candidates`: design 6.3. `has` says whether
/// a path is a file of the tree and gives what the caller wants for it.
///
/// At level 0 the files are looked for from the base directory of `from` ([`base_dir`])
/// and, when none of the candidates is a file there, from the tree's root; no directory
/// between the two is asked. At a level of 1 or more, from the directory of `from` gone
/// up `level - 1` times, and a level that goes above the root gives nothing, with
/// nothing asked. An empty path at a level is the package of that directory; at level 0
/// it is nothing.
pub(crate) fn file_of<T>(
    level: usize,
    path: &str,
    from: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    if level == 0 {
        if path.is_empty() {
            return None;
        }
        let base = base_dir(from, candidates, &has);
        if !base.is_empty()
            && let Some(found) = file_in(base, path, separator, candidates, &has)
        {
            return Some(found);
        }
        return file_in("", path, separator, candidates, has);
    }
    let mut directory = directory_of(from);
    for _ in 1..level {
        if directory.is_empty() {
            return None;
        }
        directory = directory_of(directory);
    }
    file_in(directory, path, separator, candidates, has)
}

/// The candidate files of the module `path` (names joined by `separator`) in the
/// directory `dir` (relative to the tree's root, empty for the root), in the order of
/// `candidates`: what `has` gives for the first it gives anything for. An empty path is
/// the package of `dir`: the candidates that begin with `{name}/`, without that
/// beginning. Every path asked is relative to the root, its directories joined by `/`.
pub(crate) fn file_in<T>(
    dir: &str,
    path: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let in_directory = |file: &str| {
        if dir.is_empty() {
            has(file)
        } else {
            has(&format!("{dir}/{file}"))
        }
    };
    if path.is_empty() {
        let inside = format!("{NAME}/");
        return candidates
            .iter()
            .filter_map(|c| c.strip_prefix(&inside))
            .find_map(in_directory);
    }
    let as_path = path.replace(separator, "/");
    if as_path
        .split('/')
        .any(|n| n.is_empty() || n == "." || n == "..")
    {
        return None;
    }
    candidates
        .iter()
        .find_map(|c| in_directory(&c.replace(NAME, &as_path)))
}

/// The base directory of the file `from`: the nearest directory at or above the one
/// that holds it that is not a package, `""` for the tree's root. A directory is a
/// package when `has` gives anything for one of the candidates beginning with
/// `{name}/`, without that beginning, in it. Where the file's own top-level package or
/// module is found from.
pub(crate) fn base_dir<'p, T>(
    from: &'p str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> &'p str {
    let inside = format!("{NAME}/");
    let mut directory = directory_of(from);
    while !directory.is_empty()
        && candidates
            .iter()
            .filter_map(|c| c.strip_prefix(&inside))
            .any(|file| has(&format!("{directory}/{file}")).is_some())
    {
        directory = directory_of(directory);
    }
    directory
}

/// The directory that holds `path`: `""` for a file at the tree's root.
fn directory_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// The directory whose package `file` is, when `file` is what a candidate beginning
/// with `{name}/` gives (for `proj/kit/__init__.py`: `proj/kit`; `""` for the package
/// file at the tree's root). None for a module file.
pub(crate) fn package_dir<'p>(file: &'p str, candidates: &[String]) -> Option<&'p str> {
    let inside = format!("{NAME}/");
    candidates.iter().find_map(|c| {
        let in_package = c.strip_prefix(&inside)?;
        if file == in_package {
            return Some("");
        }
        file.strip_suffix(in_package)?
            .strip_suffix('/')
            .filter(|directory| !directory.is_empty())
    })
}

/// One way an import statement names a module: design 6.3, rule 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Named<'s> {
    /// The statement's module: its leaves joined by the separator, empty when the
    /// statement has only a level.
    Module { level: usize, path: String },
    /// An imported name of a statement that has a module or a level.
    Imported {
        level: usize,
        module: String,
        name: &'s str,
    },
    /// A name of a statement with neither: its whole dotted path. `aliased` when it is
    /// what a use of the statement's alias (`import a.b.c as d`, at `d`) names, as
    /// [`Imports::binding`] and [`Imports::top_level_binding`] give it; not inside the
    /// statement itself.
    Dotted { path: String, aliased: bool },
}

/// The import statements of one file, for the rules of design 6.3.
pub(crate) struct Imports<'s> {
    statements: &'s [ImportStatement],
    source: &'s [u8],
    separator: String,
    /// The statements' indices, by where they start.
    order: Vec<usize>,
    /// Each statement's module path, index for index with `statements`; None when one
    /// of its leaves is not text.
    modules: Vec<Option<String>>,
    /// For each text an imported name binds, its statement and imported name, by where
    /// the statement starts.
    bound: BTreeMap<&'s [u8], Vec<(usize, usize)>>,
    /// The top-level star imports, by where they start.
    stars: Vec<usize>,
}

impl<'s> Imports<'s> {
    pub(crate) fn of(
        statements: &'s [ImportStatement],
        source: &'s [u8],
        separator: &str,
    ) -> Imports<'s> {
        let mut order: Vec<usize> = (0..statements.len()).collect();
        order.sort_by_key(|&i| (statements[i].range.start, statements[i].range.end, i));
        let mut imports = Imports {
            statements,
            source,
            separator: separator.to_string(),
            order,
            modules: Vec::with_capacity(statements.len()),
            bound: BTreeMap::new(),
            stars: Vec::new(),
        };
        imports.modules = statements
            .iter()
            .map(|s| imports.joined(&s.module))
            .collect();
        for &i in &imports.order {
            let statement = &statements[i];
            if statement.star {
                if statement.owner == 0 {
                    imports.stars.push(i);
                }
                continue;
            }
            let named_by_module = !statement.module.is_empty() || statement.level > 0;
            for (j, imported) in statement.imported.iter().enumerate() {
                let leaf = match &imported.alias {
                    Some(alias) => Some(alias),
                    None if named_by_module => imported.path.last(),
                    None => imported.path.first(),
                };
                if let Some(leaf) = leaf.and_then(|r| source.get(r.clone())) {
                    imports.bound.entry(leaf).or_default().push((i, j));
                }
            }
        }
        imports
    }

    /// Rule 1: what the statement names at `range`, a name of the index inside an
    /// import statement (a leaf, a dotted path, a clause with its alias, or a module
    /// with its levels). None when `range` is in no statement or on no part of one.
    pub(crate) fn at(&self, range: &Range<usize>) -> Option<Named<'s>> {
        let before = self
            .order
            .partition_point(|&i| self.statements[i].range.start <= range.start);
        let i = self.order[before.checked_sub(1)?];
        let statement = &self.statements[i];
        if range.end > statement.range.end {
            return None;
        }
        if let (Some(first), Some(last)) = (statement.module.first(), statement.module.last()) {
            let levels = self.source.get(range.start..first.start);
            if range.end == last.end && levels.is_some_and(|l| !l.iter().any(|&b| is_name_byte(b)))
            {
                return Some(Named::Module {
                    level: statement.level,
                    path: self.modules[i].clone()?,
                });
            }
        }
        let j = statement.imported.iter().position(|imported| {
            let path = match (imported.path.first(), imported.path.last()) {
                (Some(first), Some(last)) => first.start..last.end,
                _ => return false,
            };
            *range == imported.range
                || *range == path
                || imported.path.contains(range)
                || imported.alias.as_ref() == Some(range)
        })?;
        self.named(i, j, false)
    }

    /// Rule 2: what binds `text` for a name starting at `start` whose definition is
    /// `owner`, `ancestors` being the definitions that contain it, nearest first, the
    /// module (0) last.
    pub(crate) fn binding(
        &self,
        text: &[u8],
        start: usize,
        owner: usize,
        ancestors: &[usize],
    ) -> Option<Named<'s>> {
        let bound = self.bound.get(text)?;
        let own = bound.iter().rev().find(|&&(i, _)| {
            let statement = &self.statements[i];
            statement.range.start < start
                && (statement.owner == owner || ancestors.contains(&statement.owner))
        });
        let &(i, j) = own.or(bound.first())?;
        self.named(i, j, true)
    }

    /// What the last top-level import statement binding `text` names (rule 1's third
    /// case, rule 3): a statement inside a definition is not one, nor is a star import.
    pub(crate) fn top_level_binding(&self, text: &[u8]) -> Option<Named<'s>> {
        let bound = self.bound.get(text)?;
        let &(i, j) = bound
            .iter()
            .rev()
            .find(|&&(i, _)| self.statements[i].owner == 0)?;
        self.named(i, j, true)
    }

    /// The top-level star imports whose module path is `name`, the last first; rule 5
    /// takes the first of them.
    pub(crate) fn stars_named(&self, name: &str) -> impl Iterator<Item = Named<'s>> + '_ {
        // The iterator outlives `name`, so it holds its own copy.
        let name = name.to_string();
        self.stars.iter().rev().filter_map(move |&i| {
            if self.modules[i].as_deref() != Some(name.as_str()) {
                return None;
            }
            Some(Named::Module {
                level: self.statements[i].level,
                path: name.clone(),
            })
        })
    }

    /// What the imported name `j` of the statement `i` names; `bound` when it is what
    /// binds a use of the name, not a part of the statement.
    fn named(&self, i: usize, j: usize, bound: bool) -> Option<Named<'s>> {
        let statement = &self.statements[i];
        let imported = &statement.imported[j];
        let path = &imported.path;
        if statement.module.is_empty() && statement.level == 0 {
            return Some(Named::Dotted {
                path: self.joined(path)?,
                aliased: bound && imported.alias.is_some(),
            });
        }
        // One name in practice; were there several, the bytes from the first to the last.
        let name = self.text(&(path.first()?.start..path.last()?.end))?;
        Some(Named::Imported {
            level: statement.level,
            module: self.modules[i].clone()?,
            name,
        })
    }

    /// The texts of `leaves` joined by the separator.
    fn joined(&self, leaves: &[Range<usize>]) -> Option<String> {
        let mut joined = String::new();
        for (k, leaf) in leaves.iter().enumerate() {
            if k > 0 {
                joined.push_str(&self.separator);
            }
            joined.push_str(self.text(leaf)?);
        }
        Some(joined)
    }

    fn text(&self, range: &Range<usize>) -> Option<&'s str> {
        std::str::from_utf8(self.source.get(range.clone())?).ok()
    }
}

/// A byte that can be part of a name: what the levels before a module never hold.
fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii()
}

/// What rule 1 gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolved<T> {
    /// The index's own definition of the module decides, as rule 4 gives it.
    AsDefined,
    File(T),
    None,
}

/// How many times rule 1 follows a module's own import of a name (design 6.3, rule 1's
/// third case): a name still bound by an import after that many has no file.
const FOLLOWED: usize = 8;

/// What one import statement gives by rule 1: an answer, or, in the third case, the
/// file of the statement's module and the imported name, whose meaning that file's own
/// import of the name decides.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step<T> {
    Resolved(Resolved<T>),
    Bound { file: String, name: String },
}

/// The file `named` is, for a module the index names `n`; `defined` says whether the
/// index defines that module anywhere: design 6.3 rule 1, each of its three cases.
/// `bound_in` gives, for a file and a name's text, what the last top-level import
/// statement of that file that binds the text names ([`Imports::top_level_binding`]).
///
/// At level 0 a module the index defines is `AsDefined`, and neither the base
/// directory nor the root is asked; at a level of 1 or more `defined` is not asked. An
/// imported name for which `n` is neither the module path followed by the name nor the
/// module path was bound in the statement's module by an import of its own (section 13
/// items 1 and 4): the answer is this rule applied to that import from the module's
/// file, with the same `n` and `defined`, and so on, at most [`FOLLOWED`] times, a file
/// and name met twice giving no file. Where the module's file has no such import, `n`,
/// as a path, in that file's directory; never that module's file.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve<'b, T>(
    named: &Named,
    n: &str,
    defined: bool,
    from: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
    bound_in: impl Fn(&str, &str) -> Option<Named<'b>>,
) -> Resolved<T> {
    let mut step = resolve_one(named, n, defined, from, separator, candidates, &has);
    let mut met: BTreeSet<(String, String)> = BTreeSet::new();
    loop {
        let (file, name) = match step {
            Step::Resolved(resolved) => return resolved,
            Step::Bound { file, name } => (file, name),
        };
        if met.len() == FOLLOWED || !met.insert((file.clone(), name.clone())) {
            return Resolved::None;
        }
        step = match bound_in(&file, &name) {
            Some(next) => resolve_one(&next, n, defined, &file, separator, candidates, &has),
            None => Step::Resolved(
                file_in(directory_of(&file), n, separator, candidates, &has)
                    .map_or(Resolved::None, Resolved::File),
            ),
        };
    }
}

/// Rule 1 for the one statement `named` of the file `from`: [`resolve`] without
/// following the statement's module's own import.
fn resolve_one<T>(
    named: &Named,
    n: &str,
    defined: bool,
    from: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> Step<T> {
    let file = |level: usize, path: &str| file_of(level, path, from, separator, candidates, &has);
    let found = |file: Option<T>| Step::Resolved(file.map_or(Resolved::None, Resolved::File));
    match named {
        Named::Module { level, path } => {
            if *level == 0 && defined {
                return Step::Resolved(Resolved::AsDefined);
            }
            found(file(*level, path))
        }
        Named::Imported {
            level,
            module,
            name,
        } => {
            if *level == 0 && defined {
                return Step::Resolved(Resolved::AsDefined);
            }
            let sub = if module.is_empty() {
                name.to_string()
            } else {
                format!("{module}{separator}{name}")
            };
            if n == sub {
                found(file(*level, &sub))
            } else if n == module {
                found(file(*level, module))
            } else {
                // The statement's module bound the name by an import of its own, and the
                // index repeats that import's name (section 13 items 1 and 4).
                let module_file = file_of(*level, module, from, separator, candidates, |p| {
                    has(p).map(|_| p.to_string())
                });
                match module_file {
                    Some(file) => Step::Bound {
                        file,
                        name: name.to_string(),
                    },
                    None => Step::Resolved(Resolved::None),
                }
            }
        }
        Named::Dotted {
            path,
            aliased: true,
        } => {
            // An alias names the whole dotted path, whatever the index writes at it: at a
            // use reached through a module's own import, the symbol of the file holding
            // that import (section 13 item 6).
            found(file(0, path))
        }
        Named::Dotted {
            path,
            aliased: false,
        } => {
            if defined {
                return Step::Resolved(Resolved::AsDefined);
            }
            let names = n.split(separator).count();
            let end = path
                .match_indices(separator)
                .nth(names - 1)
                .map_or(path.len(), |(at, _)| at);
            found(file(0, &path[..end]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_lang::Imported;
    use std::cell::RefCell;

    /// The data file's candidates, in the language's order.
    fn candidates() -> Vec<String> {
        [
            "{name}/__init__.py",
            "{name}.py",
            "{name}/__init__.pyi",
            "{name}.pyi",
        ]
        .map(String::from)
        .to_vec()
    }

    /// What `file_of` gives from `from`, the tree's files being `files`.
    fn file(level: usize, path: &str, from: &str, files: &[&str]) -> Option<String> {
        file_of(level, path, from, ".", &candidates(), |p| {
            files.contains(&p).then(|| p.to_string())
        })
    }

    fn is_identifier_byte(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_'
    }

    /// The range of the first occurrence of `word` in `source` at or after `from`, not
    /// inside a longer word.
    fn word(source: &str, word: &str, from: usize) -> Range<usize> {
        let bytes = source.as_bytes();
        let mut at = from;
        loop {
            let start = at + source[at..].find(word).expect("the word is in the source");
            let end = start + word.len();
            let edge = |b: u8| !is_identifier_byte(b);
            let before =
                edge(word.as_bytes()[0]) || start == 0 || !is_identifier_byte(bytes[start - 1]);
            let after = edge(word.as_bytes()[word.len() - 1])
                || end == bytes.len()
                || !is_identifier_byte(bytes[end]);
            if before && after {
                return start..end;
            }
            at = start + 1;
        }
    }

    /// One imported name, by the texts of its path's leaves and of its alias.
    type Clause<'a> = (&'a [&'a str], Option<&'a str>);

    /// The statement whose text is `text` in `source`, found by the texts of its parts:
    /// its module's leaves, then each imported name, each part after the one before.
    fn statement(
        source: &str,
        text: &str,
        owner: usize,
        level: usize,
        module: &[&str],
        imported: &[Clause],
    ) -> ImportStatement {
        let start = source.find(text).expect("the statement is in the source");
        let mut cursor = start;
        let mut names = Vec::new();
        let mut next = |w: &str, names: &mut Vec<Range<usize>>| {
            let r = word(source, w, cursor);
            cursor = r.end;
            names.push(r.clone());
            r
        };
        let module = module.iter().map(|w| next(w, &mut names)).collect();
        let imported = imported
            .iter()
            .map(|(path, alias)| {
                let path: Vec<_> = path.iter().map(|w| next(w, &mut names)).collect();
                let alias = alias.map(|w| next(w, &mut names));
                let end = alias.as_ref().unwrap_or(path.last().unwrap()).end;
                Imported {
                    range: path[0].start..end,
                    path,
                    alias,
                }
            })
            .collect();
        ImportStatement {
            range: start..start + text.len(),
            owner,
            star: text.ends_with('*'),
            names,
            level,
            module,
            imported,
        }
    }

    fn module(level: usize, path: &str) -> Named<'static> {
        Named::Module {
            level,
            path: path.to_string(),
        }
    }

    fn imported<'s>(level: usize, module: &str, name: &'s str) -> Named<'s> {
        Named::Imported {
            level,
            module: module.to_string(),
            name,
        }
    }

    fn dotted(path: &str) -> Named<'static> {
        Named::Dotted {
            path: path.to_string(),
            aliased: false,
        }
    }

    /// What binds a use of the alias of `import <path> as ...`.
    fn aliased(path: &str) -> Named<'static> {
        Named::Dotted {
            path: path.to_string(),
            aliased: true,
        }
    }

    /// The range of `text` in `source`, the first not inside a longer word from where
    /// `after` is.
    fn span(source: &str, text: &str, after: &str) -> Range<usize> {
        word(source, text, source.find(after).unwrap())
    }

    // file_of

    #[test]
    fn each_level_from_a_file_three_directories_deep() {
        let files = ["a/b/c/x.py", "a/b/x.py", "a/x.py", "x.py"];
        let from = "a/b/c/m.py";
        assert_eq!(file(1, "x", from, &files).as_deref(), Some("a/b/c/x.py"));
        assert_eq!(file(2, "x", from, &files).as_deref(), Some("a/b/x.py"));
        assert_eq!(file(3, "x", from, &files).as_deref(), Some("a/x.py"));
        assert_eq!(file(4, "x", from, &files).as_deref(), Some("x.py"));
        assert_eq!(file(5, "x", from, &files), None);
    }

    #[test]
    fn an_empty_path_at_a_level_is_the_package_itself() {
        let files = ["a/b/__init__.py", "a/__init__.pyi", "a/b/c.py"];
        assert_eq!(
            file(1, "", "a/b/c.py", &files).as_deref(),
            Some("a/b/__init__.py")
        );
        assert_eq!(
            file(2, "", "a/b/c.py", &files).as_deref(),
            Some("a/__init__.pyi")
        );
        assert_eq!(file(3, "", "a/b/c.py", &files), None);
        assert_eq!(file(0, "", "a/b/c.py", &["__init__.py"]), None);
    }

    #[test]
    fn a_path_of_several_names_is_a_path_of_directories() {
        let files = ["a/__init__.py", "a/kit/tool/__init__.py", "kit/tool.py"];
        assert_eq!(
            file(1, "kit.tool", "a/m.py", &files).as_deref(),
            Some("a/kit/tool/__init__.py")
        );
        assert_eq!(
            file(0, "kit.tool", "a/m.py", &files).as_deref(),
            Some("kit/tool.py")
        );
    }

    #[test]
    fn level_zero_inside_packages_is_from_the_root() {
        let files = [
            "a/__init__.py",
            "a/b/__init__.py",
            "a/b/c/__init__.py",
            "a/b/c/d/__init__.py",
            "a/b/x.py",
            "x.py",
        ];
        for from in ["m.py", "a/m.py", "a/b/m.py", "a/b/c/d/m.py"] {
            assert_eq!(file(0, "x", from, &files).as_deref(), Some("x.py"));
        }
        assert_eq!(file(0, "y", "a/b/m.py", &files), None);
    }

    /// The base directory of `from`, the tree's files being `files`.
    fn base(from: &str, files: &[&str]) -> String {
        base_dir(from, &candidates(), |p| files.contains(&p).then_some(())).to_string()
    }

    #[test]
    fn the_base_directory_of_a_file() {
        // Three packages deep, below a directory that is none.
        let deep = [
            "top/a/__init__.py",
            "top/a/b/__init__.pyi",
            "top/a/b/c/__init__.py",
        ];
        assert_eq!(base("top/a/b/c/m.py", &deep), "top");
        // In a directory that is no package: that directory.
        assert_eq!(base("tools/run.py", &["tools/helper.py"]), "tools");
        // Packages up to the root: the root.
        assert_eq!(base("a/b/m.py", &["a/__init__.py", "a/b/__init__.py"]), "");
        // A file at the root.
        assert_eq!(base("m.py", &["__init__.py"]), "");
    }

    #[test]
    fn level_zero_is_from_the_base_then_the_root() {
        let packages = ["app/a/__init__.py", "app/a/x/__init__.py"];
        let from = "app/a/x/m.py";
        let with = |more: &[&'static str]| -> Vec<&'static str> {
            packages.iter().chain(more).copied().collect()
        };
        // Found at the base, not at the root.
        let files = with(&["app/y.py"]);
        assert_eq!(file(0, "y", from, &files).as_deref(), Some("app/y.py"));
        // Found only at the root, from a file whose base is deeper.
        let files = with(&["y.py"]);
        assert_eq!(file(0, "y", from, &files).as_deref(), Some("y.py"));
        // At both: the base's wins.
        let files = with(&["app/y.py", "y.py"]);
        assert_eq!(file(0, "y", from, &files).as_deref(), Some("app/y.py"));
        // A sibling inside a package is not found.
        let files = with(&["app/a/x/y.py", "app/a/y.py"]);
        assert_eq!(file(0, "y", from, &files), None);
        // A directory between the base and the root is not asked.
        let files = ["deep/app/a/__init__.py", "deep/y.py"];
        assert_eq!(file(0, "y", "deep/app/a/m.py", &files), None);
    }

    #[test]
    fn a_level_above_the_root_is_no_file() {
        for level in [4, 9] {
            let asked = RefCell::new(Vec::new());
            let found = file_of(level, "x", "a/b/c.py", ".", &candidates(), |p| {
                asked.borrow_mut().push(p.to_string());
                Some(())
            });
            assert_eq!(found, None);
            assert!(asked.borrow().is_empty(), "asked {:?}", asked.borrow());
        }
        let found = file(3, "x", "a/b/c.py", &["x.py"]);
        assert_eq!(found.as_deref(), Some("x.py"));
    }

    #[test]
    fn the_edges_of_the_root() {
        // Up to the root itself: its package file.
        let root_package = ["__init__.py", "a/__init__.py"];
        assert_eq!(
            file(3, "", "a/b/c.py", &root_package).as_deref(),
            Some("__init__.py")
        );
        // One level from a file at the root is the root.
        assert_eq!(file(1, "x", "m.py", &["x.py"]).as_deref(), Some("x.py"));
        assert_eq!(
            file(1, "", "m.py", &["__init__.py"]).as_deref(),
            Some("__init__.py")
        );
        // Two levels from a file at the root are above it.
        assert_eq!(file(2, "x", "m.py", &["x.py", "__init__.py"]), None);
        assert_eq!(file(2, "", "m.py", &["x.py", "__init__.py"]), None);
    }

    #[test]
    fn every_path_asked_is_inside_the_tree() {
        let asked = RefCell::new(Vec::new());
        for level in 0..6 {
            for path in ["", "x", "k.x"] {
                file_of(level, path, "a/b/c.py", ".", &candidates(), |p| {
                    asked.borrow_mut().push(p.to_string());
                    None::<()>
                });
            }
        }
        for p in asked.borrow().iter() {
            assert!(!p.starts_with('/'), "{p}");
            assert!(!p.split('/').any(|s| s == ".." || s.is_empty()), "{p}");
        }
    }

    #[test]
    fn the_first_candidate_that_is_a_file_wins() {
        let both = ["k/__init__.py", "k.py", "k/__init__.pyi", "k.pyi"];
        assert_eq!(
            file(0, "k", "m.py", &both).as_deref(),
            Some("k/__init__.py")
        );
        let module_and_stubs = ["k.py", "k/__init__.pyi", "k.pyi"];
        assert_eq!(
            file(0, "k", "m.py", &module_and_stubs).as_deref(),
            Some("k.py")
        );
        let stubs = ["k/__init__.pyi", "k.pyi"];
        assert_eq!(
            file(0, "k", "m.py", &stubs).as_deref(),
            Some("k/__init__.pyi")
        );
    }

    #[test]
    fn the_candidates_of_a_path_in_a_directory() {
        let files = ["kit/tool.py", "p/kit/tool/__init__.py", "p/__init__.pyi"];
        let has = |p: &str| files.contains(&p).then(|| p.to_string());
        let c = candidates();
        assert_eq!(
            file_in("", "kit.tool", ".", &c, has).as_deref(),
            Some("kit/tool.py")
        );
        assert_eq!(
            file_in("p", "kit.tool", ".", &c, has).as_deref(),
            Some("p/kit/tool/__init__.py")
        );
        assert_eq!(
            file_in("p", "", ".", &c, has).as_deref(),
            Some("p/__init__.pyi")
        );
        assert_eq!(file_in("p/kit", "gone", ".", &c, has), None);
    }

    // package_dir

    #[test]
    fn the_package_directory_of_a_file() {
        let c = candidates();
        assert_eq!(package_dir("proj/kit/__init__.py", &c), Some("proj/kit"));
        assert_eq!(package_dir("kit/__init__.pyi", &c), Some("kit"));
        assert_eq!(package_dir("__init__.py", &c), Some(""));
        assert_eq!(package_dir("proj/kit.py", &c), None);
        assert_eq!(package_dir("proj/kit/tool.pyi", &c), None);
        assert_eq!(package_dir("proj/x__init__.py", &c), None);
    }

    // Imports::at

    const LIST: &str = "import os\n\
                        import a.b.c\n\
                        import a.b as c\n\
                        from a.b import f, g as h\n\
                        from . import x\n\
                        from .kit import tool\n\
                        from ..base import alpha\n\
                        from ... import y as z\n\
                        from .a import *\n";

    fn list() -> Vec<ImportStatement> {
        let s = LIST;
        vec![
            statement(s, "import os", 0, 0, &[], &[(&["os"], None)]),
            statement(s, "import a.b.c", 0, 0, &[], &[(&["a", "b", "c"], None)]),
            statement(s, "import a.b as c", 0, 0, &[], &[(&["a", "b"], Some("c"))]),
            statement(
                s,
                "from a.b import f, g as h",
                0,
                0,
                &["a", "b"],
                &[(&["f"], None), (&["g"], Some("h"))],
            ),
            statement(s, "from . import x", 0, 1, &[], &[(&["x"], None)]),
            statement(
                s,
                "from .kit import tool",
                0,
                1,
                &["kit"],
                &[(&["tool"], None)],
            ),
            statement(
                s,
                "from ..base import alpha",
                0,
                2,
                &["base"],
                &[(&["alpha"], None)],
            ),
            statement(
                s,
                "from ... import y as z",
                0,
                3,
                &[],
                &[(&["y"], Some("z"))],
            ),
            statement(s, "from .a import *", 0, 1, &["a"], &[]),
        ]
    }

    #[test]
    fn what_each_part_of_each_statement_names() {
        let statements = list();
        let imports = Imports::of(&statements, LIST.as_bytes(), ".");
        let at = |text: &str, after: &str| imports.at(&span(LIST, text, after));

        assert_eq!(at("os", "import os"), Some(dotted("os")));

        assert_eq!(at("a.b.c", "import a.b.c"), Some(dotted("a.b.c")));
        assert_eq!(at("a", "import a.b.c"), Some(dotted("a.b.c")));
        assert_eq!(at("c", "import a.b.c"), Some(dotted("a.b.c")));

        assert_eq!(at("a.b as c", "import a.b as"), Some(dotted("a.b")));
        assert_eq!(at("a.b", "import a.b as"), Some(dotted("a.b")));
        assert_eq!(at("c", "import a.b as"), Some(dotted("a.b")));

        let from_ab = "from a.b import";
        assert_eq!(at("a.b", from_ab), Some(module(0, "a.b")));
        assert_eq!(at("f", from_ab), Some(imported(0, "a.b", "f")));
        assert_eq!(at("g as h", from_ab), Some(imported(0, "a.b", "g")));
        assert_eq!(at("g", from_ab), Some(imported(0, "a.b", "g")));
        assert_eq!(at("h", from_ab), Some(imported(0, "a.b", "g")));

        assert_eq!(at("x", "from . import"), Some(imported(1, "", "x")));
        assert_eq!(at(".", "from . import"), None);

        assert_eq!(at(".kit", "from .kit"), Some(module(1, "kit")));
        assert_eq!(at("kit", "from .kit"), Some(module(1, "kit")));
        assert_eq!(at("tool", "from .kit"), Some(imported(1, "kit", "tool")));

        assert_eq!(at("..base", "from ..base"), Some(module(2, "base")));
        assert_eq!(at("base", "from ..base"), Some(module(2, "base")));
        assert_eq!(
            at("alpha", "from ..base"),
            Some(imported(2, "base", "alpha"))
        );
        assert_eq!(at("..", "from ..base"), None);
        assert_eq!(at("from ..base", "from ..base"), None);

        assert_eq!(at("y as z", "from ..."), Some(imported(3, "", "y")));
        assert_eq!(at("y", "from ..."), Some(imported(3, "", "y")));
        assert_eq!(at("z", "from ..."), Some(imported(3, "", "y")));
        assert_eq!(at("...", "from ..."), None);

        assert_eq!(at(".a", "from .a import *"), Some(module(1, "a")));
        assert_eq!(at("a", "from .a import *"), Some(module(1, "a")));
        assert_eq!(at("*", "from .a import *"), None);
    }

    #[test]
    fn a_dotted_path_is_named_whole() {
        let source = "import proj.kit.tool\n";
        let statements = [statement(
            source,
            "import proj.kit.tool",
            0,
            0,
            &[],
            &[(&["proj", "kit", "tool"], None)],
        )];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let range = span(source, "proj.kit.tool", "import");
        assert_eq!(imports.at(&range), Some(dotted("proj.kit.tool")));
    }

    #[test]
    fn a_range_outside_every_statement_is_nothing() {
        let source = "from .kit import tool\nkit = tool\n";
        let statements = [statement(
            source,
            "from .kit import tool",
            0,
            1,
            &["kit"],
            &[(&["tool"], None)],
        )];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        assert_eq!(imports.at(&span(source, "kit", "\nkit")), None);
        assert_eq!(imports.at(&span(source, "tool", "= tool")), None);
        assert_eq!(imports.at(&(0..source.len())), None);
    }

    // Imports::binding

    #[test]
    fn what_each_imported_name_binds() {
        let statements = list();
        let imports = Imports::of(&statements, LIST.as_bytes(), ".");
        let end = LIST.len();
        let bind = |text: &str| imports.binding(text.as_bytes(), end, 0, &[]);

        assert_eq!(bind("os"), Some(dotted("os")));
        assert_eq!(bind("tool"), Some(imported(1, "kit", "tool")));
        assert_eq!(bind("alpha"), Some(imported(2, "base", "alpha")));
        assert_eq!(bind("f"), Some(imported(0, "a.b", "f")));
        assert_eq!(bind("x"), Some(imported(1, "", "x")));
        // An alias binds the alias, and not the name.
        assert_eq!(bind("h"), Some(imported(0, "a.b", "g")));
        assert_eq!(bind("g"), None);
        assert_eq!(bind("z"), Some(imported(3, "", "y")));
        assert_eq!(bind("y"), None);
        // `import a.b.c` binds `a`; `import a.b as c` binds `c` only.
        assert_eq!(bind("a"), Some(dotted("a.b.c")));
        assert_eq!(bind("c"), Some(aliased("a.b")));
        assert_eq!(bind("b"), None);
        // A statement's module binds nothing, and neither does a star import.
        assert_eq!(bind("kit"), None);
        assert_eq!(bind("base"), None);
    }

    #[test]
    fn a_star_import_binds_nothing() {
        let source = "from .a import *\n";
        let statements = [statement(source, "from .a import *", 0, 1, &["a"], &[])];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        assert_eq!(imports.binding(b"a", source.len(), 0, &[]), None);
        assert_eq!(imports.binding(b"*", source.len(), 0, &[]), None);
    }

    #[test]
    fn one_name_bound_in_two_functions() {
        let source = "def one():\n    from .one import tool\n    tool()\n\
                      def two():\n    from .two import tool\n    tool()\n";
        let statements = [
            statement(
                source,
                "from .one import tool",
                1,
                1,
                &["one"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .two import tool",
                2,
                1,
                &["two"],
                &[(&["tool"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let first = span(source, "tool()", "def one").start;
        let second = span(source, "tool()", "def two").start;
        assert_eq!(
            imports.binding(b"tool", first, 1, &[0]),
            Some(imported(1, "one", "tool"))
        );
        assert_eq!(
            imports.binding(b"tool", second, 2, &[0]),
            Some(imported(1, "two", "tool"))
        );
    }

    #[test]
    fn a_name_bound_by_the_enclosing_function() {
        let source = "def outer():\n    from .kit import tool\n\n    def inner():\n        tool\n";
        let statements = [statement(
            source,
            "from .kit import tool",
            1,
            1,
            &["kit"],
            &[(&["tool"], None)],
        )];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let start = span(source, "tool", "def inner").start;
        assert_eq!(
            imports.binding(b"tool", start, 2, &[1, 0]),
            Some(imported(1, "kit", "tool"))
        );
    }

    #[test]
    fn two_bindings_in_one_function_before_the_use() {
        let source = "def f():\n    from .one import tool\n    from .two import tool\n    tool\n";
        let statements = [
            statement(
                source,
                "from .one import tool",
                1,
                1,
                &["one"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .two import tool",
                1,
                1,
                &["two"],
                &[(&["tool"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let start = source.len() - "tool\n".len();
        assert_eq!(
            imports.binding(b"tool", start, 1, &[0]),
            Some(imported(1, "two", "tool"))
        );
    }

    #[test]
    fn a_name_bound_twice_at_the_top_level() {
        let source = "try:\n    from .fast import loads\n    loads\n\
                      except ImportError:\n    from .slow import loads\nloads\n";
        let statements = [
            statement(
                source,
                "from .fast import loads",
                0,
                1,
                &["fast"],
                &[(&["loads"], None)],
            ),
            statement(
                source,
                "from .slow import loads",
                0,
                1,
                &["slow"],
                &[(&["loads"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let between = source.find("    loads\n").unwrap() + 4;
        let after = source.len() - "loads\n".len();
        assert_eq!(
            imports.binding(b"loads", between, 0, &[]),
            Some(imported(1, "fast", "loads"))
        );
        assert_eq!(
            imports.binding(b"loads", after, 0, &[]),
            Some(imported(1, "slow", "loads"))
        );
        // From a function's body the top-level statements count too.
        assert_eq!(
            imports.binding(b"loads", after, 3, &[1, 0]),
            Some(imported(1, "slow", "loads"))
        );
    }

    #[test]
    fn a_use_before_every_binding_gets_the_first() {
        let source = "def f():\n    tool\nfrom .one import tool\n\
                      def g():\n    from .two import tool\n";
        let statements = [
            statement(
                source,
                "from .one import tool",
                0,
                1,
                &["one"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .two import tool",
                2,
                1,
                &["two"],
                &[(&["tool"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let early = span(source, "tool", "def f").start;
        assert_eq!(
            imports.binding(b"tool", early, 1, &[0]),
            Some(imported(1, "one", "tool"))
        );
        // A statement of another function is not one of the name's own.
        let late = source.len();
        assert_eq!(
            imports.binding(b"tool", late, 0, &[]),
            Some(imported(1, "one", "tool"))
        );
    }

    #[test]
    fn statements_given_out_of_order_bind_as_in_the_source() {
        let source = "from .one import tool\nfrom .two import tool\ntool\n";
        let statements = [
            statement(
                source,
                "from .two import tool",
                0,
                1,
                &["two"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .one import tool",
                0,
                1,
                &["one"],
                &[(&["tool"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        assert_eq!(
            imports.binding(b"tool", source.len() - 5, 0, &[]),
            Some(imported(1, "two", "tool"))
        );
        assert_eq!(
            imports.binding(b"tool", 0, 0, &[]),
            Some(imported(1, "one", "tool"))
        );
    }

    // Imports::stars_named

    #[test]
    fn the_star_imports_of_a_module_name_the_last_first() {
        let source = "from .base import *\n\
                      def f():\n    from .other import *\n\
                      from ..base import *\n\
                      def g():\n    from ...base import *\n";
        let statements = [
            statement(source, "from .base import *", 0, 1, &["base"], &[]),
            statement(source, "from .other import *", 1, 1, &["other"], &[]),
            statement(source, "from ..base import *", 0, 2, &["base"], &[]),
            statement(source, "from ...base import *", 2, 3, &["base"], &[]),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        let stars: Vec<_> = imports.stars_named("base").collect();
        // Rule 5 takes the first: the last in the file.
        assert_eq!(stars, vec![module(2, "base"), module(1, "base")]);
        assert_eq!(imports.stars_named("other").count(), 0);
        assert_eq!(imports.stars_named("missing").count(), 0);
    }

    // resolve

    /// What `resolve` gives, the tree's files being `files`, none of which binds a name
    /// by an import.
    fn resolved(
        named: &Named,
        n: &str,
        defined: bool,
        from: &str,
        files: &[&str],
    ) -> Resolved<String> {
        resolved_bound(named, n, defined, from, files, &[])
    }

    /// The same, `bound` giving, for a file and a name, what that file's last top-level
    /// import of the name names.
    fn resolved_bound(
        named: &Named,
        n: &str,
        defined: bool,
        from: &str,
        files: &[&str],
        bound: &[(&str, &str, Named<'static>)],
    ) -> Resolved<String> {
        resolve(
            named,
            n,
            defined,
            from,
            ".",
            &candidates(),
            |p| files.contains(&p).then(|| p.to_string()),
            |file, name| {
                bound
                    .iter()
                    .find(|(f, t, _)| *f == file && *t == name)
                    .map(|(_, _, named)| named.clone())
            },
        )
    }

    fn found(path: &str) -> Resolved<String> {
        Resolved::File(path.to_string())
    }

    #[test]
    fn a_module_at_a_level_ignores_the_definition() {
        let files = ["proj/base.py", "base.py"];
        for defined in [false, true] {
            assert_eq!(
                resolved(&module(1, "base"), "base", defined, "proj/m.py", &files),
                found("proj/base.py")
            );
            assert_eq!(
                resolved(&module(1, "gone"), "gone", defined, "proj/m.py", &files),
                Resolved::None
            );
        }
    }

    #[test]
    fn an_absolute_module_is_as_defined_else_the_roots() {
        let files = ["proj/__init__.py", "proj/base.py", "base.py"];
        let named = module(0, "base");
        assert_eq!(
            resolved(&named, "base", true, "proj/m.py", &files),
            Resolved::AsDefined
        );
        assert_eq!(
            resolved(&named, "base", false, "proj/m.py", &files),
            found("base.py")
        );
        assert_eq!(
            resolved(&module(0, "gone"), "gone", false, "proj/m.py", &files),
            Resolved::None
        );
    }

    #[test]
    fn an_imported_name_is_the_sub_module_or_the_module() {
        let from = "proj/m.py";
        let named = imported(1, "kit", "tool");
        let both = ["proj/kit/__init__.py", "proj/kit/tool.py"];
        let module_only = ["proj/kit/__init__.py"];
        // `n` is the module path followed by the name: the sub-module.
        assert_eq!(
            resolved(&named, "kit.tool", false, from, &both),
            found("proj/kit/tool.py")
        );
        assert_eq!(
            resolved(&named, "kit.tool", false, from, &module_only),
            Resolved::None
        );
        // `n` is the module path: the module.
        assert_eq!(
            resolved(&named, "kit", false, from, &both),
            found("proj/kit/__init__.py")
        );
        // At a level the definition is not asked.
        assert_eq!(
            resolved(&named, "kit", true, from, &both),
            found("proj/kit/__init__.py")
        );
    }

    #[test]
    fn a_name_neither_is_a_path_from_the_directory_of_the_module() {
        // `p/__init__.py` holds `from .kit import tool`; the index writes `kit.tool` at
        // `tool` wherever `tool` is imported from `p`.
        let files = [
            "p/__init__.py",
            "p/kit/__init__.py",
            "p/kit/tool.py",
            "p/tool.py",
        ];
        let n = "kit.tool";
        let absolute = imported(0, "p", "tool");
        assert_eq!(
            resolved(&absolute, n, false, "u.py", &files),
            found("p/kit/tool.py")
        );
        let sibling = imported(1, "", "tool");
        assert_eq!(
            resolved(&sibling, n, false, "p/sib.py", &files),
            found("p/kit/tool.py")
        );
        let below = imported(2, "", "tool");
        assert_eq!(
            resolved(&below, n, false, "p/sub/deep.py", &files),
            found("p/kit/tool.py")
        );
        assert_eq!(
            resolved(&absolute, n, true, "u.py", &files),
            Resolved::AsDefined
        );
        assert_eq!(
            resolved(&sibling, n, true, "p/sib.py", &files),
            found("p/kit/tool.py")
        );
    }

    #[test]
    fn a_name_neither_with_no_file_there_is_no_file() {
        // Not the package's file, and not the `p/tool.py` beside it.
        let files = ["p/__init__.py", "p/kit/__init__.py", "p/tool.py"];
        let n = "kit.tool";
        assert_eq!(
            resolved(&imported(0, "p", "tool"), n, false, "u.py", &files),
            Resolved::None
        );
        assert_eq!(
            resolved(&imported(1, "", "tool"), n, false, "p/sib.py", &files),
            Resolved::None
        );
        // No file for the statement's module: no file either.
        assert_eq!(
            resolved(&imported(0, "gone", "tool"), n, false, "u.py", &files),
            Resolved::None
        );
    }

    #[test]
    fn a_name_neither_after_a_module_file_is_beside_it() {
        // `from .m import tool` in `q/user.py`, the tree having `q/m.py`.
        let files = ["q/m.py", "q/kit/tool.py", "q/m/kit/tool.py"];
        assert_eq!(
            resolved(
                &imported(1, "m", "tool"),
                "kit.tool",
                false,
                "q/user.py",
                &files
            ),
            found("q/kit/tool.py")
        );
    }

    #[test]
    fn an_imported_name_of_a_level_alone() {
        let from = "proj/sub/m.py";
        let files = ["proj/__init__.py", "proj/base.py"];
        let named = imported(2, "", "base");
        assert_eq!(
            resolved(&named, "base", false, from, &files),
            found("proj/base.py")
        );
        // `n` is the name, so the sub-module, which has no file.
        let gone = imported(2, "", "gone");
        assert_eq!(resolved(&gone, "gone", false, from, &files), Resolved::None);
    }

    #[test]
    fn an_absolute_imported_name_is_as_defined_first() {
        let files = ["kit/__init__.py", "kit/tool.py"];
        let named = imported(0, "kit", "tool");
        assert_eq!(
            resolved(&named, "kit.tool", true, "proj/m.py", &files),
            Resolved::AsDefined
        );
        assert_eq!(
            resolved(&named, "kit.tool", false, "proj/m.py", &files),
            found("kit/tool.py")
        );
        assert_eq!(
            resolved(&named, "kit", false, "proj/m.py", &files),
            found("kit/__init__.py")
        );
    }

    #[test]
    fn a_name_of_its_module_is_not_a_module_inside_it() {
        // `from .version import version`, the index naming the module `version`.
        let files = ["proj/version.py", "proj/version/version.py"];
        let named = imported(1, "version", "version");
        assert_eq!(
            resolved(&named, "version", false, "proj/m.py", &files),
            found("proj/version.py")
        );
    }

    #[test]
    fn a_dotted_path_is_cut_to_the_names_of_n() {
        let files = ["a/__init__.py", "a/b/__init__.py", "a/b/c.py"];
        let named = dotted("a.b.c");
        assert_eq!(
            resolved(&named, "a.b", false, "proj/m.py", &files),
            found("a/b/__init__.py")
        );
        assert_eq!(
            resolved(&named, "a", false, "proj/m.py", &files),
            found("a/__init__.py")
        );
        assert_eq!(
            resolved(&named, "a.b.c", false, "proj/m.py", &files),
            found("a/b/c.py")
        );
        assert_eq!(
            resolved(&named, "a.b", true, "proj/m.py", &files),
            Resolved::AsDefined
        );
    }

    #[test]
    fn an_alias_of_a_dotted_path_is_the_whole_path() {
        let files = ["a/__init__.py", "a/b/__init__.py", "a/b/c.py", "proj/m.py"];
        let named = aliased("a.b.c");
        // Whatever `n` is, and whether or not the index defines it.
        for n in ["a", "a.b", "proj.m", "unrelated"] {
            for defined in [false, true] {
                assert_eq!(
                    resolved(&named, n, defined, "proj/m.py", &files),
                    found("a/b/c.py"),
                    "{n} {defined}"
                );
            }
        }
        assert_eq!(
            resolved(&aliased("a.gone"), "a", true, "proj/m.py", &files),
            Resolved::None
        );
        // Reached by following a package's own import of the name.
        let bound = [("p/__init__.py", "d", aliased("a.b.c"))];
        let files = [
            "p/__init__.py",
            "a/__init__.py",
            "a/b/__init__.py",
            "a/b/c.py",
        ];
        assert_eq!(
            resolved_bound(&imported(1, "", "d"), "p", true, "p/u.py", &files, &bound),
            found("a/b/c.py")
        );
    }

    #[test]
    fn a_dotted_path_shorter_than_n_is_taken_whole() {
        let files = ["a/__init__.py", "a/b/__init__.py", "a/b/c.py"];
        assert_eq!(
            resolved(&dotted("a.b"), "a.b.c.d", false, "proj/m.py", &files),
            found("a/b/__init__.py")
        );
    }

    // resolve, following a module's own import

    #[test]
    fn a_name_neither_follows_the_import_of_the_module_that_binds_it() {
        // `one/__init__.py` holds `from one import utils`; `one/a.py` `from . import utils`.
        let files = ["one/__init__.py", "one/utils.py", "one/one/utils.py"];
        let bound = [("one/__init__.py", "utils", imported(0, "one", "utils"))];
        let named = imported(1, "", "utils");
        assert_eq!(
            resolved_bound(&named, "one.utils", true, "one/a.py", &files, &bound),
            Resolved::AsDefined
        );
        assert_eq!(
            resolved_bound(&named, "one.utils", false, "one/a.py", &files, &bound),
            found("one/utils.py")
        );
        // Not bound by an import there: `n` as a path in the module's directory.
        assert_eq!(
            resolved(&named, "one.utils", false, "one/a.py", &files),
            found("one/one/utils.py")
        );
    }

    #[test]
    fn an_import_followed_that_gives_no_file_is_no_file() {
        // `pkg/__init__.py` holds `from email import utils`, beside a `pkg/utils.py`.
        let files = ["pkg/__init__.py", "pkg/utils.py", "pkg/email/utils.py"];
        let bound = [("pkg/__init__.py", "utils", imported(0, "email", "utils"))];
        assert_eq!(
            resolved_bound(
                &imported(0, "pkg", "utils"),
                "email.utils",
                false,
                "user.py",
                &files,
                &bound
            ),
            Resolved::None
        );
    }

    /// Packages `p0` to `p<count>`, each but the last binding `tool` by `from p<k+1>
    /// import tool`, the last by `from .kit import tool`; what `from p0 import tool`
    /// gives for `kit.tool`.
    fn through_packages(count: usize) -> Resolved<String> {
        let inits: Vec<String> = (0..=count).map(|k| format!("p{k}/__init__.py")).collect();
        let modules: Vec<String> = (1..=count).map(|k| format!("p{k}")).collect();
        let mut bound: Vec<(&str, &str, Named<'static>)> = (0..count)
            .map(|k| (inits[k].as_str(), "tool", imported(0, &modules[k], "tool")))
            .collect();
        bound.push((inits[count].as_str(), "tool", imported(1, "kit", "tool")));
        let last = format!("p{count}/kit/tool.py");
        let mut files: Vec<&str> = inits.iter().map(String::as_str).collect();
        files.push(&last);
        let named = imported(0, "p0", "tool");
        resolved_bound(&named, "kit.tool", false, "u.py", &files, &bound)
    }

    #[test]
    fn a_name_is_followed_through_eight_imports_and_no_more() {
        assert_eq!(through_packages(1), found("p1/kit/tool.py"));
        // Eight imports followed, of `p0` to `p7`: the eighth answers.
        assert_eq!(through_packages(7), found("p7/kit/tool.py"));
        // A ninth is not followed.
        assert_eq!(through_packages(8), Resolved::None);
    }

    #[test]
    fn a_cycle_of_imports_followed_is_no_file() {
        let files = [
            "a/__init__.py",
            "b/__init__.py",
            "a/kit/tool.py",
            "b/kit/tool.py",
        ];
        let bound = [
            ("a/__init__.py", "tool", imported(0, "b", "tool")),
            ("b/__init__.py", "tool", imported(0, "a", "tool")),
        ];
        let named = imported(0, "a", "tool");
        assert_eq!(
            resolved_bound(&named, "kit.tool", false, "u.py", &files, &bound),
            Resolved::None
        );
    }

    // Imports::top_level_binding

    #[test]
    fn the_last_top_level_import_of_a_name() {
        let source = "from .one import tool\n\
                      def f():\n    from .two import tool\n\
                      from .three import tool as tool\n\
                      def g():\n    from .four import other\n";
        let statements = [
            statement(
                source,
                "from .one import tool",
                0,
                1,
                &["one"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .two import tool",
                1,
                1,
                &["two"],
                &[(&["tool"], None)],
            ),
            statement(
                source,
                "from .three import tool as tool",
                0,
                1,
                &["three"],
                &[(&["tool"], Some("tool"))],
            ),
            statement(
                source,
                "from .four import other",
                2,
                1,
                &["four"],
                &[(&["other"], None)],
            ),
        ];
        let imports = Imports::of(&statements, source.as_bytes(), ".");
        assert_eq!(
            imports.top_level_binding(b"tool"),
            Some(imported(1, "three", "tool"))
        );
        // Bound only inside a definition: no top-level import binds it.
        assert_eq!(imports.top_level_binding(b"other"), None);
        assert_eq!(imports.top_level_binding(b"gone"), None);
    }
}
