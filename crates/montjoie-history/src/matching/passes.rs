//! The passes that link by equal content: given pairs, kept, equal `tree`, equal
//! `shape`, equal `shape` after renames; and what a created definition was copied from.

use std::collections::BTreeMap;

use montjoie_lang::{Definition, Hash, Renames};

use super::MatchError;
use super::renames::for_definition;
use super::state::{At, Link, OrderKey, RenameKey, State, rename_key};

/// What a definition is indexed by: module or not, kind, and a hash.
type Key = (bool, String, Hash);

/// A candidate pair with what sorts it: containers first, then the candidate order.
type Candidate = (u32, OrderKey, At, At);

impl State<'_, '_> {
    fn key(&self, old: bool, at: At, hash: Hash) -> Key {
        let table = if old { &self.old } else { &self.new };
        (table.is_module(at), table.def(at).kind.clone(), hash)
    }

    /// The pairs given by the caller, in caller indices; invalid or repeated ones are
    /// skipped.
    #[allow(clippy::type_complexity)]
    pub fn pair_given(&mut self, paired: &[((usize, usize), (usize, usize))]) {
        for &((of, oi), (nf, ni)) in paired {
            let (Some(&of), Some(&nf)) = (self.old.canon.get(of), self.new.canon.get(nf)) else {
                continue;
            };
            if oi >= self.old.files[of].defs.len() || ni >= self.new.files[nf].defs.len() {
                continue;
            }
            let (o, n) = ((of, oi), (nf, ni));
            if self.free(o, n) {
                // Only the pair itself: what it holds is matched by the passes.
                self.link_one(o, n);
            }
        }
    }

    fn link_one(&mut self, o: At, n: At) {
        self.links_old[o.0][o.1] = Some(Link {
            other: n,
            guess: None,
        });
        self.links_new[n.0][n.1] = Some(Link {
            other: o,
            guess: None,
        });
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
                self.link_one(o, n);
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
        let mut came: BTreeMap<Key, Vec<At>> = BTreeMap::new();
        for n in self.came() {
            came.entry(self.key(false, n, hash(self.new.def(n))))
                .or_default()
                .push(n);
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        for o in self.gone() {
            let Some(ns) = came.get(&self.key(true, o, hash(self.old.def(o)))) else {
                continue;
            };
            for &n in ns {
                let shell = self.old.has_members(o) || self.new.has_members(n);
                if (containers || !shell) && self.tiny_allows(o, n, whole) {
                    candidates.push((self.depth(o, n), self.order_key(o, n), o, n));
                }
            }
        }
        self.link_candidates(candidates);
    }

    fn link_candidates(&mut self, mut candidates: Vec<Candidate>) -> Vec<(At, At)> {
        candidates.sort();
        let pairs: Vec<(At, At, Option<f64>)> = candidates
            .into_iter()
            .map(|(_, _, o, n)| (o, n, None))
            .collect();
        self.link_greedily(&pairs)
    }

    /// Whether renaming the definition itself can change its text: its own name, or for
    /// a module a component of its module names, is among its identifiers.
    fn refers_to_itself(&self, o: At, ids: &[String]) -> bool {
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

    /// Step 5: an old definition whose `shape` under this commit's renames, and the
    /// rename the pair itself shows, equals a new one's `shape`. A container with members
    /// matches only one that is the same all the way down under those renames (see
    /// [`Table::deep`](super::state::Table::deep)). Repeated while it finds a rename not
    /// known before; each round re-tests only the definitions the new renames can affect.
    /// Renames that depend on each other (two mutually recursive functions both renamed)
    /// are not found here: each needs the other's first.
    pub fn same_shape_after_renames(&mut self) -> Result<(), MatchError> {
        let mut tested: BTreeMap<At, Renames> = BTreeMap::new();
        // Each new container with members, all the way down, as it is.
        let mut new_deep: BTreeMap<At, Hash> = BTreeMap::new();
        for n in self.came() {
            if self.new.has_members(n)
                && let Some(h) = self.new.deep(n, &Renames::default())?
            {
                new_deep.insert(n, h);
            }
        }
        loop {
            let base = self.book.current();
            let came = self.came();
            let mut by_shape: BTreeMap<Key, Vec<At>> = BTreeMap::new();
            let mut by_deep: BTreeMap<Key, Vec<At>> = BTreeMap::new();
            let mut by_kind: BTreeMap<(bool, bool, String), Vec<At>> = BTreeMap::new();
            for &n in &came {
                let d = self.new.def(n);
                let shell = self.new.has_members(n);
                match (shell, new_deep.get(&n)) {
                    (false, _) => by_shape
                        .entry(self.key(false, n, d.shape))
                        .or_default()
                        .push(n),
                    (true, Some(&h)) => by_deep.entry(self.key(false, n, h)).or_default().push(n),
                    (true, None) => continue,
                }
                by_kind
                    .entry((shell, self.new.is_module(n), d.kind.clone()))
                    .or_default()
                    .push(n);
            }
            let mut candidates: Vec<Candidate> = Vec::new();
            for o in self.gone() {
                let shell = self.old.has_members(o);
                let ids = if shell {
                    self.old.subtree_identifiers(o)?
                } else {
                    self.old.identifiers(o)?.to_vec()
                };
                let sep = self.old.separator(o.0);
                let relevant = for_definition(&base, &ids, sep);
                let itself = self.refers_to_itself(o, &ids);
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
                let index = if shell { &by_deep } else { &by_shape };
                // What o is under renames: its shape, or for a container all the way down.
                let under = |st: &mut Self, r: &Renames| -> Result<Option<Hash>, MatchError> {
                    if shell {
                        st.old.deep(o, r)
                    } else {
                        let r = for_definition(r, &ids, sep);
                        st.old.shape_under_memo(o, &r)
                    }
                };
                if !itself {
                    let mut hs = vec![under(self, &base)?];
                    if shell {
                        // A member is also equal when its plain shape is.
                        hs.push(under(self, &Renames::default())?);
                        hs.dedup();
                    }
                    for h in hs.into_iter().flatten() {
                        for &n in index.get(&self.key(true, o, h)).into_iter().flatten() {
                            if self.tiny_allows(o, n, shell) {
                                candidates.push((self.depth(o, n), self.order_key(o, n), o, n));
                            }
                        }
                    }
                    continue;
                }
                // The pair's own rename changes its text: one walk per distinct set of
                // renames that apply.
                let kind = (shell, self.old.is_module(o), self.old.def(o).kind.clone());
                let mut walked: BTreeMap<RenameKey, Option<Hash>> = BTreeMap::new();
                for &n in by_kind.get(&kind).into_iter().flatten() {
                    if !self.tiny_allows(o, n, shell) {
                        continue;
                    }
                    let r = self.with_pair(&base, o, n);
                    let key = rename_key(&for_definition(&r, &ids, sep));
                    let h = match walked.get(&key) {
                        Some(h) => *h,
                        None => {
                            let h = under(self, &r)?;
                            walked.insert(key, h);
                            h
                        }
                    };
                    let target = if shell {
                        new_deep.get(&n).copied()
                    } else {
                        Some(self.new.def(n).shape)
                    };
                    if h.is_some() && h == target {
                        candidates.push((self.depth(o, n), self.order_key(o, n), o, n));
                    }
                }
            }
            if candidates.is_empty() {
                return Ok(());
            }
            let made = self.link_candidates(candidates);
            if !self.record_renames(&made) {
                return Ok(());
            }
        }
    }

    /// Step 7: for each new definition nothing continues, an old one that survives with
    /// the same kind and `shape` (for a container with members, the same `tree`; a tiny
    /// one only of the same name or path), the first in candidate order.
    pub fn copies(&self) -> BTreeMap<At, At> {
        let content = |table: &super::state::Table, at: At| {
            let d = table.def(at);
            if table.has_members(at) {
                d.tree
            } else {
                d.shape
            }
        };
        let mut surviving: BTreeMap<(bool, Key), Vec<At>> = BTreeMap::new();
        for o in self.old.all() {
            if self.old_link(o).is_some() {
                let shell = self.old.has_members(o);
                surviving
                    .entry((shell, self.key(true, o, content(&self.old, o))))
                    .or_default()
                    .push(o);
            }
        }
        let mut copies = BTreeMap::new();
        for n in self.came() {
            let shell = self.new.has_members(n);
            let best = surviving
                .get(&(shell, self.key(false, n, content(&self.new, n))))
                .into_iter()
                .flatten()
                .filter(|&&o| self.tiny_allows(o, n, shell))
                .min_by_key(|&&o| self.order_key(o, n));
            if let Some(&o) = best {
                copies.insert(n, o);
            }
        }
        copies
    }
}

fn same(a: &Renames, b: &Renames) -> bool {
    a.names == b.names && a.modules == b.modules
}
