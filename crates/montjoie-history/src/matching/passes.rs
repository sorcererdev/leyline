//! The passes that link by equal content: given pairs, kept, equal `tree`, equal
//! `shape`, equal `shape` after renames; and what a created definition was copied from.

use std::collections::BTreeMap;

use montjoie_lang::{Definition, Hash, Renames};

use super::MatchError;
use super::renames::for_definition;
use super::state::{At, Link, OrderKey, State};

/// What a definition is indexed by: module or not, kind, and a hash.
type Key = (bool, String, Hash);

/// Renames as a map key.
type RenameKey = (BTreeMap<String, String>, Vec<(String, String)>);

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
        self.same_content(|d| d.tree, true);
    }

    /// Step 3: equal `shape`; a tiny one only with the same name or path.
    pub fn same_shape(&mut self) {
        self.same_content(|d| d.shape, false);
    }

    fn same_content(&mut self, hash: fn(&Definition) -> Hash, whole: bool) {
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
                if self.tiny_allows(o, n, whole) {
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
    /// rename the pair itself shows, equals a new one's `shape`. Repeated while it finds
    /// a rename not known before; each round re-tests only the definitions the new
    /// renames can affect.
    pub fn same_shape_after_renames(&mut self) -> Result<(), MatchError> {
        let mut tested: BTreeMap<At, Renames> = BTreeMap::new();
        loop {
            let base = self.book.current();
            let came = self.came();
            let mut by_shape: BTreeMap<Key, Vec<At>> = BTreeMap::new();
            let mut by_kind: BTreeMap<(bool, String), Vec<At>> = BTreeMap::new();
            for &n in &came {
                let d = self.new.def(n);
                by_shape
                    .entry(self.key(false, n, d.shape))
                    .or_default()
                    .push(n);
                by_kind
                    .entry((self.new.is_module(n), d.kind.clone()))
                    .or_default()
                    .push(n);
            }
            let mut candidates: Vec<Candidate> = Vec::new();
            for o in self.gone() {
                let ids = self.old.identifiers(o)?.to_vec();
                let sep = self.old.separator(o.0);
                let relevant = for_definition(&base, &ids, sep);
                let itself = self.refers_to_itself(o, &ids);
                let unchanged = match tested.get(&o) {
                    Some(before) => same(before, &relevant),
                    // Without renames that apply, step 3 already compared its shape.
                    None => relevant.is_empty() && !itself,
                };
                tested.insert(o, relevant.clone());
                if unchanged {
                    continue;
                }
                if !itself {
                    let Some(h) = self.old.shape_under(o, &relevant)? else {
                        continue;
                    };
                    for &n in by_shape.get(&self.key(true, o, h)).into_iter().flatten() {
                        if self.tiny_allows(o, n, false) {
                            candidates.push((self.depth(o, n), self.order_key(o, n), o, n));
                        }
                    }
                    continue;
                }
                // The pair's own rename changes its text: one walk per distinct set of
                // renames that apply.
                let kind = (self.old.is_module(o), self.old.def(o).kind.clone());
                let mut walked: BTreeMap<RenameKey, Option<Hash>> = BTreeMap::new();
                for &n in by_kind.get(&kind).into_iter().flatten() {
                    if !self.tiny_allows(o, n, false) {
                        continue;
                    }
                    let r = for_definition(&self.with_pair(&base, o, n), &ids, sep);
                    let key = (r.names.clone(), r.modules.clone());
                    let h = match walked.get(&key) {
                        Some(h) => *h,
                        None => {
                            let h = self.old.shape_under(o, &r)?;
                            walked.insert(key, h);
                            h
                        }
                    };
                    if h == Some(self.new.def(n).shape) {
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
    /// the same kind and `shape` (a tiny one only of the same name or path), the first
    /// in candidate order.
    pub fn copies(&self) -> BTreeMap<At, At> {
        let mut surviving: BTreeMap<Key, Vec<At>> = BTreeMap::new();
        for o in self.old.all() {
            if self.old_link(o).is_some() {
                surviving
                    .entry(self.key(true, o, self.old.def(o).shape))
                    .or_default()
                    .push(o);
            }
        }
        let mut copies = BTreeMap::new();
        for n in self.came() {
            let best = surviving
                .get(&self.key(false, n, self.new.def(n).shape))
                .into_iter()
                .flatten()
                .filter(|&&o| self.tiny_allows(o, n, false))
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
