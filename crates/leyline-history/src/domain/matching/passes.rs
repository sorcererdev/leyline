//! The passes that link by equal content: given pairs, kept, equal `tree`, equal
//! `shape`, equal `shape` after renames; and what a created definition was copied from.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_lang::domain::extract::Definition;
use sorcerer_leyline_lang::domain::hash::Hash;
use sorcerer_leyline_lang::domain::renames::Renames;

use super::GivenPair;
use super::classes::{self, Node};
use super::renames::{for_definition, sort_modules};
use super::state::{At, Link, State};
use crate::error::MatchError;

/// What a definition is indexed by: module or not, kind, and a hash.
type Key = (bool, String, Hash);

/// A bucket of step 5: plain, sentinel or named; the module name counts of old and new
/// (for modules joined by sentinel); the name (for named); and the key.
type Bucket = (u8, usize, usize, String, Key);
const PLAIN: u8 = 0;
const SENTINEL: u8 = 1;
const NAMED: u8 = 2;

/// A definition's own name, written so that no identifier can be it.
const NAME_SENTINEL: &str = "\u{1}self";

/// A module's `i`th module name, likewise.
fn module_sentinel(i: usize) -> String {
    format!("\u{1}module{i}")
}

/// What the old definitions of a round of step 5 ask of the new ones.
struct Kinds {
    /// Module name counts of the new modules, by (members, kind).
    new_counts: BTreeMap<(bool, String), BTreeSet<usize>>,
    /// Module name counts of the old definitions that refer to themselves and join by
    /// sentinel (0 for a definition that is no module), by (members, module, kind).
    self_kinds: BTreeMap<(bool, bool, String), BTreeSet<usize>>,
    /// The (members, kind) of the old definitions whose own name is renamed elsewhere,
    /// which the new ones of that kind are also bucketed by name for.
    named_kinds: BTreeSet<(bool, String)>,
}

impl State<'_, '_> {
    fn key(&self, old: bool, at: At, hash: Hash) -> Key {
        let table = if old { &self.old } else { &self.new };
        (table.is_module(at), table.def(at).kind.clone(), hash)
    }

    /// The pairs given by the caller, in caller indices, each linked with its guess;
    /// invalid or repeated ones are skipped.
    pub fn pair_given(&mut self, paired: &[GivenPair]) {
        for &GivenPair {
            old: (of, oi),
            new: (nf, ni),
            guess,
        } in paired
        {
            let (Some(&of), Some(&nf)) = (self.old.canon.get(of), self.new.canon.get(nf)) else {
                continue;
            };
            if oi >= self.old.files[of].defs.len() || ni >= self.new.files[nf].defs.len() {
                continue;
            }
            let (o, n) = ((of, oi), (nf, ni));
            if self.free(o, n) {
                // Only the pair itself: what it holds is matched by the passes.
                self.link_one(o, n, guess);
            }
        }
    }

    fn link_one(&mut self, o: At, n: At, guess: Option<f64>) {
        self.links_old[o.0][o.1] = Some(Link { other: n, guess });
        self.links_new[n.0][n.1] = Some(Link { other: o, guess });
    }

    /// Step 1: a definition whose path and name exist on both sides continues, whatever
    /// its kind and content.
    pub fn kept(&mut self) {
        let mut old_files: BTreeMap<&str, usize> = BTreeMap::new();
        for (f, file) in self.old.files.iter().enumerate().rev() {
            old_files.insert(file.path, f);
        }
        let mut pairs = Vec::new();
        for (nf, file) in self.new.files.iter().enumerate() {
            let Some(&of) = old_files.get(file.path) else {
                continue;
            };
            let mut names: BTreeMap<&str, usize> = BTreeMap::new();
            for (i, d) in self.old.files[of].defs.iter().enumerate().rev() {
                names.insert(d.name.as_str(), i);
            }
            for (ni, d) in file.defs.iter().enumerate() {
                if let Some(&oi) = names.get(d.name.as_str()) {
                    pairs.push(((of, oi), (nf, ni)));
                }
            }
        }
        for (o, n) in pairs {
            if self.free(o, n) {
                self.link_one(o, n, None);
            }
        }
    }

    /// Step 2: equal `tree`, containers first; a tiny one (with everything inside it)
    /// only with the same name or path.
    pub fn same_tree(&mut self) {
        self.same_content(|d| d.tree, true, true);
    }

    /// Step 3: equal `shape`; a tiny one only with the same name or path. Never a
    /// container with members: equal `shape` says nothing about its members.
    pub fn same_shape(&mut self) {
        self.same_content(|d| d.shape, false, false);
    }

    fn same_content(&mut self, hash: fn(&Definition) -> Hash, whole: bool, containers: bool) {
        let mut targets = Vec::new();
        for n in self.came() {
            if containers || !self.new.has_members(n) {
                let key = self.key(false, n, hash(self.new.def(n)));
                targets.push((self.new_node(n, whole), vec![key]));
            }
        }
        let mut sources = Vec::new();
        for o in self.gone() {
            if containers || !self.old.has_members(o) {
                let key = self.key(true, o, hash(self.old.def(o)));
                sources.push((self.old_node(o, whole), vec![key]));
            }
        }
        self.link_classes(&sources, &targets, &[], true, None);
    }

    /// Whether renaming the definition itself can change its text: its own name, or for
    /// a module a component of its module names, is among its identifiers.
    pub fn refers_to_itself(&self, o: At, ids: &[String]) -> bool {
        if self.old.is_module(o) {
            let Some(sep) = self.old.separator(o.0).filter(|s| !s.is_empty()) else {
                return false;
            };
            self.old
                .module_names(o.0)
                .iter()
                .any(|m| m.split(sep).any(|c| ids.iter().any(|i| i == c)))
        } else {
            ids.iter().any(|i| *i == self.old.info(o).bare)
        }
    }

    /// The identifiers a definition's text under renames depends on: its own, or for a
    /// container with members those of everything inside it.
    fn ids_of(&mut self, old: bool, at: At) -> Result<Vec<String>, MatchError> {
        let table = if old { &mut self.old } else { &mut self.new };
        if table.has_members(at) {
            table.subtree_identifiers(at)
        } else {
            Ok(table.identifiers(at)?.to_vec())
        }
    }

    /// Its text under `renames`: its `shape`, or for a container with members a hash of
    /// it all the way down.
    fn under(&mut self, old: bool, at: At, renames: &Renames) -> Result<Option<Hash>, MatchError> {
        let table = if old { &mut self.old } else { &mut self.new };
        if table.has_members(at) {
            table.deep(at, renames)
        } else {
            let ids = table.identifiers(at)?.to_vec();
            let r = for_definition(renames, &ids, table.separator(at.0));
            table.shape_under(at, &r)
        }
    }

    /// Whether step 5 joins `o`, which refers to itself, by sentinel: no rename that
    /// applies to it already renames its own name (another definition of that name was
    /// renamed). Otherwise the per-candidate walk kept that rename for a candidate of the
    /// same name, where the sentinel would override it, and overrode it for any other: so
    /// it is looked up plainly among candidates of its own name only (a module not at
    /// all). That can miss a renamed candidate, never link one the walk would not.
    pub fn by_sentinel(&self, o: At, relevant: &Renames) -> bool {
        if self.old.is_module(o) {
            let names = self.old.module_names(o.0);
            !relevant.modules.iter().any(|(old, _)| names.contains(old))
        } else {
            !relevant.names.contains_key(&self.old.info(o).bare)
        }
    }

    /// An old definition that refers to itself, under this commit's renames with its own
    /// name (for a module, its first `m` module names) written as a sentinel no
    /// identifier can be. It matches a new one whose text with its own name so written is
    /// the same: the join that replaces trying each new name in turn.
    pub fn old_sentinel(
        &mut self,
        o: At,
        base: &Renames,
        m: usize,
    ) -> Result<Option<Hash>, MatchError> {
        let mut r = base.clone();
        if self.old.is_module(o) {
            let names = self.old.module_names(o.0);
            let names = &names[..m.min(names.len())];
            r.modules.retain(|(old, _)| !names.contains(old));
            for (i, name) in names.iter().enumerate() {
                r.modules.push((name.clone(), module_sentinel(i)));
            }
            sort_modules(&mut r.modules);
        } else {
            r.names
                .insert(self.old.info(o).bare.clone(), NAME_SENTINEL.to_string());
        }
        self.under(true, o, &r)
    }

    /// A new definition with its own name (for a module, its first `m` module names)
    /// written as the sentinel.
    pub fn new_sentinel(&mut self, n: At, m: usize) -> Result<Option<Hash>, MatchError> {
        let mut r = Renames::default();
        if self.new.is_module(n) {
            let names = self.new.module_names(n.0);
            for (i, name) in names.iter().take(m).enumerate() {
                r.modules.push((name.clone(), module_sentinel(i)));
            }
            sort_modules(&mut r.modules);
        } else {
            r.names
                .insert(self.new.info(n).bare.clone(), NAME_SENTINEL.to_string());
        }
        self.under(false, n, &r)
    }

    /// The per-candidate method the sentinel join replaced: `o` under the renames and
    /// the pair's own rename equals `n`. Kept to test the join against.
    #[cfg(test)]
    pub fn pair_by_walk(&mut self, o: At, n: At, base: &Renames) -> Result<bool, MatchError> {
        let r = self.with_pair(base, o, n);
        let h = self.under(true, o, &r)?;
        let target = self.under(false, n, &Renames::default())?;
        Ok(h.is_some() && h == target)
    }

    /// Step 5: an old definition whose `shape` under this commit's renames, and the
    /// rename the pair itself shows, equals a new one's `shape`. A container with members
    /// matches only one that is the same all the way down under those renames (see
    /// [`Table::deep`](super::state::Table::deep)). A definition that refers to itself is
    /// joined on its text with its own name written as a sentinel, one walk each side.
    /// Repeated while it finds a rename not known before; each round re-tests only the
    /// definitions the new renames can affect. Renames that depend on each other (two
    /// mutually recursive functions both renamed) are not found here: each needs the
    /// other's first.
    pub fn same_shape_after_renames(&mut self) -> Result<(), MatchError> {
        let mut tested: BTreeMap<At, Renames> = BTreeMap::new();
        let mut new_plain: BTreeMap<At, Option<Hash>> = BTreeMap::new();
        let mut new_sentinels: BTreeMap<(At, usize), Option<Hash>> = BTreeMap::new();
        loop {
            let base = self.book.current();
            let came = self.came();
            // First the old definitions to test, with their buckets.
            let mut kinds = Kinds {
                new_counts: self.new_module_counts(&came),
                self_kinds: BTreeMap::new(),
                named_kinds: BTreeSet::new(),
            };
            let sources = self.renamed_sources(&base, &mut tested, &mut kinds)?;
            if sources.is_empty() {
                return Ok(());
            }
            // Then the new definitions, in each bucket they can be in.
            let targets =
                self.renamed_targets(&came, &kinds, &mut new_plain, &mut new_sentinels)?;
            let made = self.link_classes(&sources, &targets, &[], true, None);
            if made.is_empty() || !self.record_renames(&made) {
                return Ok(());
            }
        }
    }

    /// Module name counts of the new modules, by (members, kind).
    fn new_module_counts(&self, came: &[At]) -> BTreeMap<(bool, String), BTreeSet<usize>> {
        let mut new_counts: BTreeMap<(bool, String), BTreeSet<usize>> = BTreeMap::new();
        for &n in came {
            if self.new.is_module(n) {
                let shell = self.new.has_members(n);
                new_counts
                    .entry((shell, self.new.def(n).kind.clone()))
                    .or_default()
                    .insert(self.new.module_names(n.0).len());
            }
        }
        new_counts
    }

    /// The old definitions step 5 tests this round, each with its buckets: those whose
    /// renames that apply changed since they were last tested.
    fn renamed_sources(
        &mut self,
        base: &Renames,
        tested: &mut BTreeMap<At, Renames>,
        kinds: &mut Kinds,
    ) -> Result<Vec<(Node, Vec<Bucket>)>, MatchError> {
        let mut sources: Vec<(Node, Vec<Bucket>)> = Vec::new();
        for o in self.gone() {
            let shell = self.old.has_members(o);
            let ids = self.ids_of(true, o)?;
            let sep = self.old.separator(o.0);
            let relevant = for_definition(base, &ids, sep);
            let itself = self.refers_to_itself(o, &ids);
            let sentinel = itself && self.by_sentinel(o, &relevant);
            let unchanged = match tested.get(&o) {
                Some(before) => same(before, &relevant),
                // Without renames that apply, step 3 already compared its shape; but
                // it never compares containers with members.
                None => !shell && relevant.is_empty() && !itself,
            };
            tested.insert(o, relevant.clone());
            if unchanged {
                continue;
            }
            let buckets = self.old_buckets(o, shell, itself, sentinel, base, kinds)?;
            if !buckets.is_empty() {
                sources.push((self.old_node(o, shell), buckets));
            }
        }
        Ok(sources)
    }

    /// The buckets of old definition `o`, noting in `kinds` what it asks of the new ones.
    fn old_buckets(
        &mut self,
        o: At,
        shell: bool,
        itself: bool,
        sentinel: bool,
        base: &Renames,
        kinds: &mut Kinds,
    ) -> Result<Vec<Bucket>, MatchError> {
        let kind = self.old.def(o).kind.clone();
        let module = self.old.is_module(o);
        let mut buckets = Vec::new();
        if itself && !sentinel {
            // Its own name is renamed elsewhere: candidates of its name only.
            if !module && let Some(h) = self.under(true, o, base)? {
                let name = self.old.info(o).bare.clone();
                buckets.push((NAMED, 0, 0, name, self.key(true, o, h)));
                kinds.named_kinds.insert((shell, kind.clone()));
            }
        } else if !itself {
            let mut hs = vec![self.under(true, o, base)?];
            if shell {
                // A member is also equal when its plain shape is.
                hs.push(self.under(true, o, &Renames::default())?);
                hs.dedup();
            }
            for h in hs.into_iter().flatten() {
                buckets.push((PLAIN, 0, 0, String::new(), self.key(true, o, h)));
            }
        } else if module {
            let lo = self.old.module_names(o.0).len();
            let lens = kinds
                .new_counts
                .get(&(shell, kind.clone()))
                .cloned()
                .unwrap_or_default();
            let mut by_m: BTreeMap<usize, Option<Hash>> = BTreeMap::new();
            for ln in lens {
                let m = lo.min(ln);
                let h = match by_m.get(&m) {
                    Some(h) => *h,
                    None => {
                        let h = self.old_sentinel(o, base, m)?;
                        by_m.insert(m, h);
                        h
                    }
                };
                if let Some(h) = h {
                    buckets.push((SENTINEL, lo, ln, String::new(), self.key(true, o, h)));
                }
            }
            kinds
                .self_kinds
                .entry((shell, true, kind))
                .or_default()
                .insert(lo);
        } else {
            if let Some(h) = self.old_sentinel(o, base, 0)? {
                buckets.push((SENTINEL, 0, 0, String::new(), self.key(true, o, h)));
            }
            kinds
                .self_kinds
                .entry((shell, false, kind))
                .or_default()
                .insert(0);
        }
        Ok(buckets)
    }

    /// The new definitions, each in every bucket it can be in; a hash is worked out once
    /// across rounds, in `new_plain` and `new_sentinels`.
    fn renamed_targets(
        &mut self,
        came: &[At],
        kinds: &Kinds,
        new_plain: &mut BTreeMap<At, Option<Hash>>,
        new_sentinels: &mut BTreeMap<(At, usize), Option<Hash>>,
    ) -> Result<Vec<(Node, Vec<Bucket>)>, MatchError> {
        let mut targets: Vec<(Node, Vec<Bucket>)> = Vec::new();
        for &n in came {
            let shell = self.new.has_members(n);
            let module = self.new.is_module(n);
            let kind = self.new.def(n).kind.clone();
            let mut buckets = Vec::new();
            let plain = match new_plain.get(&n) {
                Some(h) => *h,
                None => {
                    let h = self.under(false, n, &Renames::default())?;
                    new_plain.insert(n, h);
                    h
                }
            };
            if let Some(h) = plain {
                buckets.push((PLAIN, 0, 0, String::new(), self.key(false, n, h)));
                if !module && kinds.named_kinds.contains(&(shell, kind.clone())) {
                    let name = self.new.info(n).bare.clone();
                    buckets.push((NAMED, 0, 0, name, self.key(false, n, h)));
                }
            }
            if let Some(los) = kinds.self_kinds.get(&(shell, module, kind)) {
                let ln = if module {
                    self.new.module_names(n.0).len()
                } else {
                    0
                };
                for &lo in los {
                    let m = lo.min(ln);
                    let h = match new_sentinels.get(&(n, m)) {
                        Some(h) => *h,
                        None => {
                            let h = self.new_sentinel(n, m)?;
                            new_sentinels.insert((n, m), h);
                            h
                        }
                    };
                    if let Some(h) = h {
                        buckets.push((SENTINEL, lo, ln, String::new(), self.key(false, n, h)));
                    }
                }
            }
            targets.push((self.new_node(n, shell), buckets));
        }
        Ok(targets)
    }

    /// Step 7: for each new definition nothing continues, an old one that survives with
    /// the same kind and `shape` (for a container with members, the same `tree`; a tiny
    /// one, measured with everything inside it, only of the same name or path), the
    /// first in candidate order.
    ///
    /// The sources that survive are indexed once and each created definition asks the
    /// index, as the linking passes do ([`classes::link_by_class`]), with the two
    /// sides' roles exchanged: a created definition takes the first source of its best
    /// class, and a source is never used up, so every created definition gets the one
    /// that scanning all of them would give it.
    pub fn copies(&self) -> BTreeMap<At, At> {
        let content = |table: &super::state::Table, at: At| {
            let d = table.def(at);
            if table.has_members(at) {
                d.tree
            } else {
                d.shape
            }
        };
        let mut survivors = Vec::new();
        for o in self.old.all() {
            if self.old_link(o).is_some() {
                let shell = self.old.has_members(o);
                let key = (shell, self.key(true, o, content(&self.old, o)));
                survivors.push((self.old_node(o, true), vec![key]));
            }
        }
        let mut created = Vec::new();
        for n in self.came() {
            let shell = self.new.has_members(n);
            let key = (shell, self.key(false, n, content(&self.new, n)));
            created.push((self.new_node(n, true), vec![key]));
        }
        let mut copying = Copying::default();
        let mut work = 0;
        classes::link_by_class(&created, &survivors, &[], false, &mut copying, &mut work);
        super::count(|w| w.probes += work);
        copying.source
    }
}

/// Finding copies' sources with [`classes::link_by_class`]: the created definitions
/// are its first side, each done once it has a source; the survivors are its second,
/// and stay free however many copies name them.
#[derive(Default)]
struct Copying {
    /// Each created definition's source.
    source: BTreeMap<At, At>,
}

impl classes::Linker for Copying {
    fn old_free(&self, created: At) -> bool {
        !self.source.contains_key(&created)
    }

    fn new_free(&self, _survivor: At) -> bool {
        true
    }

    fn link(&mut self, created: At, survivor: At) {
        self.source.insert(created, survivor);
    }
}

fn same(a: &Renames, b: &Renames) -> bool {
    a.names == b.names && a.modules == b.modules
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_lang::adapters::testing::grammars;
    use sorcerer_leyline_lang::{Budget, Grammars, Renames, for_path, parse_file};

    use crate::domain::matching::classes::tests::Rng;
    use crate::domain::matching::renames::for_definition;
    use crate::domain::matching::state::{At, State};
    use crate::domain::matching::{Side, SideFile};

    fn side(files: &[(String, Vec<u8>)]) -> Side<'_> {
        Side {
            files: files
                .iter()
                .map(|(path, source)| SideFile {
                    path: path.clone(),
                    parsed: parse_file(
                        grammars().ready(for_path(path).unwrap()).unwrap(),
                        source,
                        Budget::unlimited(),
                    )
                    .unwrap(),
                    lineages: Vec::new(),
                })
                .collect(),
        }
    }

    /// Functions named from a small pool whose bodies call names of the pool, their own
    /// included: recursive, self-delegating, and calling names other pairs rename to.
    fn functions(rng: &mut Rng, path: &str) -> (String, Vec<u8>) {
        let pool = ["f", "g", "h", "k"];
        let mut names: Vec<&str> = Vec::new();
        let mut src = String::new();
        for _ in 0..3 {
            let name = pool[rng.below(pool.len())];
            if names.contains(&name) {
                continue;
            }
            names.push(name);
            let (x, y) = (pool[rng.below(pool.len())], pool[rng.below(pool.len())]);
            src.push_str(&format!(
                "def {name}(n):\n    return {x}(n) + {y}(n - 1) * 2\n\n"
            ));
        }
        (path.to_string(), src.into_bytes())
    }

    /// Modules importing modules of their own package, themselves included.
    fn module(rng: &mut Rng, path: &str) -> (String, Vec<u8>) {
        let mods = ["pkg.a", "pkg.b", "pkg.sub.c", "d", "a", "b"];
        let (x, y) = (mods[rng.below(mods.len())], mods[rng.below(mods.len())]);
        (
            path.to_string(),
            format!("import {x}\nfrom {y} import thing\nthing.run({x}.value)\n").into_bytes(),
        )
    }

    #[test]
    fn the_sentinel_join_is_the_walk_per_candidate_without_collapses() {
        let mut rng = Rng(11);
        let paths = ["pkg/a.py", "pkg/b.py", "pkg/sub/c.py", "d.py"];
        let (mut agreed, mut stricter, mut chained) = (0, 0, 0);
        for round in 0..600 {
            let (po, pn) = (paths[rng.below(4)], paths[rng.below(4)]);
            let old_files = vec![functions(&mut rng, "x.py"), module(&mut rng, po)];
            let new_files = vec![functions(&mut rng, "y.py"), module(&mut rng, pn)];
            if old_files[1].0 == new_files[1].0 {
                continue;
            }
            let pool = ["f", "g", "h", "k"];
            let mut base = Renames::default();
            for _ in 0..rng.below(3) {
                let (a, b) = (pool[rng.below(4)], pool[rng.below(4)]);
                if a != b {
                    base.names.insert(a.to_string(), b.to_string());
                }
            }
            let (old, new) = (side(&old_files), side(&new_files));
            let mut st = State::new(&old, &new, base.clone());
            let gone: Vec<At> = st.gone();
            let came: Vec<At> = st.came();
            for &o in &gone {
                for &n in &came {
                    if !st.same_kind(o, n) {
                        continue;
                    }
                    let walk = st.pair_by_walk(o, n, &base).unwrap();
                    let module = st.old.is_module(o);
                    let m = if module {
                        st.old
                            .module_names(o.0)
                            .len()
                            .min(st.new.module_names(n.0).len())
                    } else {
                        0
                    };
                    let ids = st.old.identifiers(o).unwrap().to_vec();
                    let relevant = for_definition(&base, &ids, st.old.separator(o.0));
                    // As step 5 joins them.
                    let plain = |st: &mut State| {
                        let a = st.under(true, o, &base).unwrap();
                        a.is_some() && a == st.under(false, n, &Renames::default()).unwrap()
                    };
                    let join = if !st.refers_to_itself(o, &ids) {
                        plain(&mut st)
                    } else if st.by_sentinel(o, &relevant) {
                        let a = st.old_sentinel(o, &base, m).unwrap();
                        a.is_some() && a == st.new_sentinel(n, m).unwrap()
                    } else {
                        !module && st.old.info(o).bare == st.new.info(n).bare && plain(&mut st)
                    };
                    // The join never links what the walk would not, but for one case: the
                    // walk dropped the pair's own rename because the new name occurs in
                    // the old text, though a rename of this commit renames that occurrence
                    // away (a chain: g -> h while h -> k). No two names become one there.
                    let chain = !module && {
                        let (ob, nb) = (&st.old.info(o).bare, &st.new.info(n).bare);
                        ob != nb && ids.contains(nb) && relevant.names.contains_key(nb)
                    };
                    assert!(
                        !join || walk || chain,
                        "round {round}: {o:?} {n:?} joined, walk did not"
                    );
                    if join && !walk {
                        chained += 1;
                    }
                    // Where they differ, the walk let two names become one.
                    let collapse = if module {
                        let sep = st.old.separator(o.0).unwrap_or(".");
                        let ours = st.old.module_names(o.0);
                        st.new
                            .module_names(n.0)
                            .iter()
                            .enumerate()
                            .any(|(i, name)| {
                                ours.get(i) != Some(name)
                                    && name.split(sep).any(|c| ids.iter().any(|x| x == c))
                            })
                    } else {
                        let (ob, nb) = (&st.old.info(o).bare, &st.new.info(n).bare);
                        (ob != nb && ids.contains(nb)) || base.iter_collapse(ob, nb, &ids)
                    };
                    if walk && !join {
                        // Or its own name is renamed elsewhere, where the join looks only
                        // among candidates of its own name.
                        let renamed_elsewhere =
                            st.refers_to_itself(o, &ids) && !st.by_sentinel(o, &relevant);
                        assert!(
                            collapse || renamed_elsewhere,
                            "round {round}: {o:?} {n:?}: walk linked, join did not"
                        );
                        stricter += 1;
                    }
                    if walk && join {
                        agreed += 1;
                    }
                }
            }
        }
        assert!(
            agreed > 50 && stricter > 0,
            "agreed {agreed}, stricter {stricter}, chained {chained}"
        );
    }

    trait Collapse {
        fn iter_collapse(&self, own: &str, target: &str, ids: &[String]) -> bool;
    }

    impl Collapse for Renames {
        /// Another name the definition uses is renamed to the pair's new name.
        fn iter_collapse(&self, own: &str, target: &str, ids: &[String]) -> bool {
            self.names
                .iter()
                .any(|(a, b)| a != own && b == target && ids.contains(a))
        }
    }
}
