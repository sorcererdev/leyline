//! What a module exports (star re-exports design, 6.1): the definitions a name means in
//! a module, found from the bindings of the module's own top level, the last first.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use montjoie_lang::{ImportStatement, ParsedFile, container, own_name};

use crate::graph::{AliasPairs, DefId, Rules, Targets, name_at, without_ordinal};
use crate::positions::{NameAt, What, nearest_module_file};

/// The last binding of a name at a module's top level other than a star import.
enum Bound {
    /// Definitions that are direct members of the module.
    Defined,
    /// An import statement: what the index says the name is there, when the engine
    /// trusts it; empty when it does not, or when the index says nothing.
    Imported(BTreeSet<DefId>),
}

/// The top level of one module, as the lookup reads it.
struct Shell<'a> {
    /// For each name, its last binding other than a star import, and where that
    /// binding starts in the file.
    bound: BTreeMap<&'a [u8], (usize, Bound)>,
    /// The direct members of the module by own name without ordinal.
    members: BTreeMap<&'a [u8], BTreeSet<DefId>>,
    /// The star imports of the top level whose module is known, in source order: where
    /// each starts, and its module.
    stars: Vec<(usize, DefId)>,
    /// The texts of the names of the file's import statements other than star imports,
    /// wherever they are.
    imported: BTreeSet<&'a [u8]>,
}

/// One module whose lookup of a name is under way: the modules of the star imports it
/// still has to ask, the next first, and its answer if none of them has one.
struct Frame {
    module: DefId,
    stars: Vec<DefId>,
    next: usize,
    otherwise: Vec<DefId>,
}

/// What each module of the files given to `graph` exports, asked by module and name.
///
/// The walk over a chain of star imports keeps the modules being looked up on an
/// explicit stack, not the call stack, so a chain of any length is walked. A module
/// being looked up is skipped inside its own lookup, which ends a cycle of star imports.
/// So is a module the same lookup has already finished: it finished without an answer,
/// since any answer anywhere ends the lookup, and it has none to give later in that
/// lookup either. A dense ring of star imports then costs one visit a module, not one
/// for every path through the ring.
///
/// Answers are memoised per module and name, and a memoised answer is the one a fresh
/// lookup of that module gives. A module on a cycle of star imports (its strongly
/// connected component has more than one module) can answer differently inside another
/// module's lookup, as the modules that lookup has entered are skipped; its memoised
/// answer is therefore used only when it is the module asked, never inside another
/// lookup. Every other module answers alike wherever it is asked, since no module above
/// it on the stack can be reached from it, and a finished module it reaches had no
/// answer to give.
pub(crate) struct Exports<'a> {
    shells: BTreeMap<DefId, Shell<'a>>,
    /// The modules on a cycle of star imports.
    cyclic: BTreeSet<DefId>,
    memo: BTreeMap<(DefId, &'a [u8]), Vec<DefId>>,
}

/// One file's top level, as [`Exports::add`] reads it.
pub(crate) struct ModuleFile<'f, 'a> {
    /// The id of the file's module.
    pub module: DefId,
    /// The file's path.
    pub path: &'f str,
    pub parsed: &'a ParsedFile<'a>,
    /// What the index says by position in the file.
    pub at: &'f [NameAt],
    /// The file's import statements.
    pub statements: &'f [ImportStatement],
    /// The file's import aliases.
    pub aliases: &'f AliasPairs<'a>,
}

impl<'a> Exports<'a> {
    pub(crate) fn new() -> Exports<'a> {
        Exports {
            shells: BTreeMap::new(),
            cyclic: BTreeSet::new(),
            memo: BTreeMap::new(),
        }
    }

    /// Adds the top level of one file; [`Exports::seal`] is called once every file is
    /// added, before the first lookup. `rules` gives the separator and the candidate
    /// files of a module.
    pub(crate) fn add(&mut self, file: ModuleFile<'_, 'a>, targets: &Targets, rules: &Rules) {
        let source = file.parsed.source();
        let defs = &file.parsed.defs().defs;
        let mut shell = Shell {
            bound: BTreeMap::new(),
            members: BTreeMap::new(),
            stars: Vec::new(),
            imported: BTreeSet::new(),
        };
        // Every binding, by where it starts, so that the last one of a name is kept.
        let mut bindings: Vec<(usize, &'a [u8], Bound)> = Vec::new();
        for (i, def) in defs.iter().enumerate().skip(1) {
            if container(defs, i) != Some(0) {
                continue;
            }
            let name = without_ordinal(own_name(defs, i)).as_bytes();
            shell
                .members
                .entry(name)
                .or_default()
                .insert(file.module + i as DefId);
            bindings.push((def.start_byte as usize, name, Bound::Defined));
        }
        for statement in file.statements {
            if statement.star {
                if statement.owner == 0
                    && let Some(m) = star_module(&file, statement, targets, rules)
                {
                    shell.stars.push((statement.range.start, m));
                }
                continue;
            }
            for leaf in &statement.names {
                let text = &source[leaf.clone()];
                shell.imported.insert(text);
                if statement.owner != 0 {
                    continue;
                }
                let found = match said_at(file.at, leaf, &statement.range) {
                    Some(What::Defined(places)) => targets.found(places, text, file.aliases).0,
                    _ => BTreeSet::new(),
                };
                bindings.push((statement.range.start, text, Bound::Imported(found)));
            }
        }
        bindings.sort_by_key(|&(start, _, _)| start);
        for (start, name, bound) in bindings {
            shell.bound.insert(name, (start, bound));
        }
        self.shells.insert(file.module, shell);
    }

    /// Finds the modules on a cycle of star imports, once every file is added.
    pub(crate) fn seal(&mut self) {
        self.cyclic = on_cycles(&self.shells);
    }

    /// `exports(module, text)`: the definitions `text` means in `module`, by id; empty
    /// when it means none, or when `module` is not the module of a file given.
    pub(crate) fn lookup(&mut self, module: DefId, text: &'a [u8]) -> Vec<DefId> {
        if let Some(answer) = self.memo.get(&(module, text)) {
            return answer.clone();
        }
        let mut stack = vec![self.frame(module, text)];
        // The modules this lookup has entered: those on the stack, and those it has
        // finished, without an answer. Neither is entered again.
        let mut entered: BTreeSet<DefId> = BTreeSet::from([module]);
        let mut returned: Option<Vec<DefId>> = None;
        loop {
            let top = stack.last_mut().expect("a module is being looked up");
            let mut answer = returned.take().filter(|r| !r.is_empty());
            let mut descend = None;
            while answer.is_none() && descend.is_none() {
                let Some(&n) = top.stars.get(top.next) else {
                    answer = Some(std::mem::take(&mut top.otherwise));
                    break;
                };
                top.next += 1;
                if entered.contains(&n) {
                    continue;
                }
                match self.memo.get(&(n, text)) {
                    Some(r) if !self.cyclic.contains(&n) => {
                        if !r.is_empty() {
                            answer = Some(r.clone());
                        }
                    }
                    _ => descend = Some(n),
                }
            }
            if let Some(n) = descend {
                entered.insert(n);
                let frame = self.frame(n, text);
                stack.push(frame);
                continue;
            }
            let answer = answer.unwrap_or_default();
            let done = stack.pop().expect("the top");
            if stack.is_empty() || !self.cyclic.contains(&done.module) {
                self.memo.insert((done.module, text), answer.clone());
            }
            if stack.is_empty() {
                return answer;
            }
            returned = Some(answer);
        }
    }

    /// The lookup of a bare name in the star imports of the top level of `module`'s
    /// file, the last first (design 6.2, 13 item 3): the first star import whose module
    /// exports anything under `text` decides, and the answer is its definitions other
    /// than modules, by id. None when the file's import statements other than star
    /// imports have a name written `text`, when the module has a direct member of that
    /// name, when no star import exports it, or when the one that decides exports only
    /// modules. `is_module` says which definitions are modules.
    pub(crate) fn through_stars(
        &mut self,
        module: DefId,
        text: &'a [u8],
        is_module: impl Fn(DefId) -> bool,
    ) -> Option<Vec<DefId>> {
        let shell = self.shells.get(&module)?;
        if shell.imported.contains(text) || shell.members.contains_key(text) {
            return None;
        }
        let stars: Vec<DefId> = shell.stars.iter().rev().map(|&(_, m)| m).collect();
        for star in stars {
            let exported = self.lookup(star, text);
            if exported.is_empty() {
                continue;
            }
            let found: Vec<DefId> = exported.into_iter().filter(|&d| !is_module(d)).collect();
            return (!found.is_empty()).then_some(found);
        }
        None
    }

    /// The lookup of `text` in `module` about to begin: the star imports after the
    /// name's last other binding, the last first, and that binding's answer.
    fn frame(&self, module: DefId, text: &[u8]) -> Frame {
        let Some(shell) = self.shells.get(&module) else {
            return Frame {
                module,
                stars: Vec::new(),
                next: 0,
                otherwise: Vec::new(),
            };
        };
        let (after, otherwise) = match shell.bound.get(text) {
            None => (None, Vec::new()),
            Some((start, Bound::Defined)) => (
                Some(*start),
                shell
                    .members
                    .get(text)
                    .map(|m| m.iter().copied().collect())
                    .unwrap_or_default(),
            ),
            Some((start, Bound::Imported(found))) => {
                (Some(*start), found.iter().copied().collect())
            }
        };
        let stars = shell
            .stars
            .iter()
            .rev()
            .take_while(|&&(start, _)| after.is_none_or(|a| start > a))
            .map(|&(_, m)| m)
            .collect();
        Frame {
            module,
            stars,
            next: 0,
            otherwise,
        }
    }
}

/// What the index says at the leaf `leaf` of the import statement at `statement`: the
/// name of `at` at exactly its range, else the one with the smallest range that holds
/// it and lies inside the statement (an alias clause), the first of those if several.
fn said_at<'p>(
    at: &'p [NameAt],
    leaf: &Range<usize>,
    statement: &Range<usize>,
) -> Option<&'p What> {
    if let Some(what) = name_at(at, leaf) {
        return Some(what);
    }
    inside(at, statement)
        .filter(|n| n.range.start <= leaf.start && leaf.end <= n.range.end)
        .min_by_key(|n| n.range.len())
        .map(|n| &n.what)
}

/// The module of the star import `statement` of `file`, a module of a file among those
/// given (design 13 item 1): the one module the names of the index inside the statement
/// refer to; none when they refer to several. When they name no module at all (nothing
/// there, or only definitions of the tree), the module the statement spells
/// ([`spelled_module`]). A module the index names that the engine cannot use (outside
/// the repository, or of a file not among those given) is still a module named: the
/// statement is not spelled then, and has no module, nor does it when the index
/// gives a definition with no place at all.
fn star_module(
    file: &ModuleFile,
    statement: &ImportStatement,
    targets: &Targets,
    rules: &Rules,
) -> Option<DefId> {
    let mut modules = BTreeSet::new();
    let mut named = false;
    for name in inside(file.at, &statement.range) {
        match &name.what {
            What::Defined(places) => {
                named |= places.is_empty() || places.iter().any(|p| p.range == (0..0));
                modules.extend(
                    places
                        .iter()
                        .filter(|p| p.range == (0..0))
                        .filter_map(|p| targets.module(&p.path)),
                );
            }
            What::Outside(_) => named = true,
            What::Local(_) => {}
        }
    }
    match modules.len() {
        0 if !named => spelled_module(file, &statement.names, targets, rules),
        1 => modules.pop_first(),
        _ => None,
    }
}

/// The module the name leaves `leaves` of an import statement of `file` spell: their
/// texts joined by the separator, each leaf following the previous across exactly the
/// separator, and its file found by the first half of the module-file rule
/// ([`nearest_module_file`]) among the files given. None when there is no leaf, when
/// two leaves are apart by anything else, or when no such file is given.
fn spelled_module(
    file: &ModuleFile,
    leaves: &[Range<usize>],
    targets: &Targets,
    rules: &Rules,
) -> Option<DefId> {
    let source = file.parsed.source();
    let separator = rules.separator.as_bytes();
    let (first, rest) = leaves.split_first()?;
    let mut name = source.get(first.clone())?.to_vec();
    let mut end = first.end;
    for leaf in rest {
        if source.get(end..leaf.start)? != separator {
            return None;
        }
        name.extend_from_slice(separator);
        name.extend_from_slice(source.get(leaf.clone())?);
        end = leaf.end;
    }
    let name = std::str::from_utf8(&name).ok()?;
    nearest_module_file(name, file.path, rules.separator, rules.module_files, |f| {
        targets.module(f)
    })
}

/// The names of `at` (sorted by start, then end) whose ranges lie inside `range`.
fn inside<'p>(at: &'p [NameAt], range: &Range<usize>) -> impl Iterator<Item = &'p NameAt> {
    let from = at.partition_point(|n| n.range.start < range.start);
    at[from..]
        .iter()
        .take_while(move |n| n.range.start < range.end)
        .filter(move |n| n.range.end <= range.end)
}

/// The modules whose strongly connected component, under the star imports of their top
/// levels, has more than one module. Tarjan's algorithm, with an explicit stack.
fn on_cycles(shells: &BTreeMap<DefId, Shell>) -> BTreeSet<DefId> {
    let edges: BTreeMap<DefId, Vec<DefId>> = shells
        .iter()
        .map(|(&m, s)| {
            let to: BTreeSet<DefId> = s
                .stars
                .iter()
                .map(|&(_, n)| n)
                .filter(|n| shells.contains_key(n))
                .collect();
            (m, to.into_iter().collect())
        })
        .collect();
    let mut index: BTreeMap<DefId, (usize, usize)> = BTreeMap::new();
    let mut on_component_stack: BTreeSet<DefId> = BTreeSet::new();
    let mut component_stack: Vec<DefId> = Vec::new();
    let mut cyclic = BTreeSet::new();
    let mut counter = 0;
    for &root in edges.keys() {
        if index.contains_key(&root) {
            continue;
        }
        // Each entry: a module and how many of its edges are followed.
        let mut work: Vec<(DefId, usize)> = vec![(root, 0)];
        index.insert(root, (counter, counter));
        counter += 1;
        component_stack.push(root);
        on_component_stack.insert(root);
        while let Some(&mut (m, ref mut next)) = work.last_mut() {
            if let Some(&n) = edges[&m].get(*next) {
                *next += 1;
                match index.get(&n) {
                    None => {
                        index.insert(n, (counter, counter));
                        counter += 1;
                        component_stack.push(n);
                        on_component_stack.insert(n);
                        work.push((n, 0));
                    }
                    Some(&(n_index, _)) if on_component_stack.contains(&n) => {
                        let low = &mut index.get_mut(&m).expect("indexed").1;
                        *low = (*low).min(n_index);
                    }
                    Some(_) => {}
                }
                continue;
            }
            work.pop();
            let (m_index, m_low) = index[&m];
            if let Some(&(parent, _)) = work.last() {
                let low = &mut index.get_mut(&parent).expect("indexed").1;
                *low = (*low).min(m_low);
            }
            if m_index == m_low {
                let mut component = Vec::new();
                while let Some(n) = component_stack.pop() {
                    on_component_stack.remove(&n);
                    component.push(n);
                    if n == m {
                        break;
                    }
                }
                if component.len() > 1 {
                    cyclic.extend(component);
                }
            }
        }
    }
    cyclic
}
