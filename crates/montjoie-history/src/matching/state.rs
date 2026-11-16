//! The working state: each side's definitions in path order, what is linked to what,
//! the answers already asked of the parsed files, and the one rule that orders
//! candidates.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use montjoie_lang::{Definition, Hash, Language, OverBudget, ParsedFile, Renames, by_name};

use super::classes::{self, Node};
use super::renames::{RenameBook, for_definition};
use super::{MatchError, Side};
use crate::params::MIN_SIZE;

/// A definition: a file in path order, and an index into its definitions.
pub(super) type At = (usize, usize);

#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub other: At,
    pub guess: Option<f64>,
}

/// What matching needs of one definition beyond its [`Definition`].
pub(super) struct Info {
    /// Its name with its container's name and the joining `.` removed.
    pub own: String,
    /// `own` without a trailing `#n` ordinal: the name as an identifier.
    pub bare: String,
    /// Its container, when it has a valid one (an earlier definition of the file).
    pub parent: Option<usize>,
    pub depth: u32,
    /// The definitions directly inside it, in source order.
    pub children: Vec<usize>,
    /// `size` summed over it and everything inside it.
    pub whole_size: u64,
}

pub(super) struct FileOf<'s, 'a> {
    pub path: &'s str,
    pub parsed: &'s ParsedFile<'a>,
    pub defs: &'s [Definition],
    pub info: Vec<Info>,
    pub lang: Option<&'static Language>,
}

/// One side, its files sorted by path.
pub(super) struct Table<'s, 'a> {
    pub files: Vec<FileOf<'s, 'a>>,
    /// The caller's index of each file.
    pub caller: Vec<usize>,
    /// The position in `files` of each caller's file.
    pub canon: Vec<usize>,
    identifiers: Vec<Vec<Option<Vec<String>>>>,
    shingles: Vec<Vec<Option<Vec<u64>>>>,
}

impl<'s, 'a> Table<'s, 'a> {
    fn new(side: &'s Side<'a>) -> Table<'s, 'a> {
        let mut caller: Vec<usize> = (0..side.files.len()).collect();
        caller.sort_by(|&x, &y| side.files[x].path.cmp(&side.files[y].path).then(x.cmp(&y)));
        let mut canon = vec![0; caller.len()];
        for (c, &f) in caller.iter().enumerate() {
            canon[f] = c;
        }
        let files: Vec<FileOf> = caller
            .iter()
            .map(|&f| {
                let file = &side.files[f];
                let defs = file.parsed.defs().defs.as_slice();
                FileOf {
                    path: &file.path,
                    parsed: &file.parsed,
                    defs,
                    info: infos(defs),
                    lang: by_name(&file.parsed.defs().language),
                }
            })
            .collect();
        Table {
            identifiers: files.iter().map(|f| vec![None; f.defs.len()]).collect(),
            shingles: files.iter().map(|f| vec![None; f.defs.len()]).collect(),
            files,
            caller,
            canon,
        }
    }

    pub fn def(&self, at: At) -> &Definition {
        &self.files[at.0].defs[at.1]
    }

    pub fn info(&self, at: At) -> &Info {
        &self.files[at.0].info[at.1]
    }

    pub fn path(&self, at: At) -> &str {
        self.files[at.0].path
    }

    pub fn is_module(&self, at: At) -> bool {
        at.1 == 0
    }

    /// Every definition, in order.
    pub fn all(&self) -> impl Iterator<Item = At> + '_ {
        self.files
            .iter()
            .enumerate()
            .flat_map(|(f, file)| (0..file.defs.len()).map(move |i| (f, i)))
    }

    /// Tiny: its `size`, or with `whole` its size with everything inside it, is below
    /// [`MIN_SIZE`].
    pub fn tiny(&self, at: At, whole: bool) -> bool {
        if whole {
            self.info(at).whole_size < u64::from(MIN_SIZE)
        } else {
            self.def(at).size < MIN_SIZE
        }
    }

    /// The name candidates compare: a module's is its path.
    pub fn name_key(&self, at: At) -> &str {
        if self.is_module(at) {
            self.path(at)
        } else {
            &self.info(at).bare
        }
    }

    fn budget(&self, at: At) -> MatchError {
        MatchError::OverBudget {
            path: self.path(at).to_string(),
        }
    }

    pub fn identifiers(&mut self, at: At) -> Result<&[String], MatchError> {
        if self.identifiers[at.0][at.1].is_none() {
            super::count(|w| w.walks += 1);
            let ids = self.files[at.0].parsed.identifiers(at.1);
            let ids = ids
                .map_err(|OverBudget| self.budget(at))?
                .unwrap_or_default();
            self.identifiers[at.0][at.1] = Some(ids);
        }
        Ok(self.identifiers[at.0][at.1].as_deref().unwrap_or_default())
    }

    pub fn shingles(&mut self, at: At) -> Result<&[u64], MatchError> {
        if self.shingles[at.0][at.1].is_none() {
            super::count(|w| w.walks += 1);
            let s = self.files[at.0].parsed.shingles(at.1);
            let s = s.map_err(|OverBudget| self.budget(at))?.unwrap_or_default();
            self.shingles[at.0][at.1] = Some(s);
        }
        Ok(self.shingles[at.0][at.1].as_deref().unwrap_or_default())
    }

    /// Its `shape` under `renames`.
    pub fn shape_under(&self, at: At, renames: &Renames) -> Result<Option<Hash>, MatchError> {
        if renames.is_empty() {
            return Ok(Some(self.def(at).shape));
        }
        let parsed = self.files[at.0].parsed;
        super::count(|w| {
            w.walks += 1;
            w.shape_walks += 1;
        });
        parsed
            .shape_under(at.1, renames)
            .map_err(|OverBudget| self.budget(at))
    }

    /// Its `shape` under `renames` with the holes of the direct members `without` left
    /// out, and every node that leaves empty. Not cached: the content event asks it at
    /// most three times per pair.
    pub fn shape_without(
        &self,
        at: At,
        without: &[usize],
        renames: &Renames,
    ) -> Result<Option<Hash>, MatchError> {
        let parsed = self.files[at.0].parsed;
        super::count(|w| {
            w.walks += 1;
            w.shape_walks += 1;
        });
        parsed
            .shape_without(at.1, without, renames)
            .map_err(|OverBudget| self.budget(at))
    }

    /// A container with members: some definition's container is it.
    pub fn has_members(&self, at: At) -> bool {
        !self.info(at).children.is_empty()
    }

    /// It and everything inside it, containers before their members.
    pub fn subtree(&self, at: At) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![at.1];
        while let Some(i) = stack.pop() {
            out.push(i);
            stack.extend(self.files[at.0].info[i].children.iter().rev());
        }
        out
    }

    /// The identifiers of it and everything inside it, sorted, each once.
    pub fn subtree_identifiers(&mut self, at: At) -> Result<Vec<String>, MatchError> {
        let mut all = Vec::new();
        for i in self.subtree(at) {
            all.extend_from_slice(self.identifiers((at.0, i))?);
        }
        all.sort();
        all.dedup();
        Ok(all)
    }

    /// A hash of it all the way down under `renames`: its `shape` under the renames that
    /// apply to it, then each direct member by own name, its kind and its own such hash.
    /// Two containers with equal hashes have equal text under the renames and the same
    /// members by relative name, each equal all the way down; member order aside.
    pub fn deep(&mut self, at: At, renames: &Renames) -> Result<Option<Hash>, MatchError> {
        let sep = self.separator(at.0);
        let order = self.subtree(at);
        let mut hashes: BTreeMap<usize, Hash> = BTreeMap::new();
        for &i in order.iter().rev() {
            let x = (at.0, i);
            let r = if renames.is_empty() {
                Renames::default()
            } else {
                let ids = self.identifiers(x)?.to_vec();
                for_definition(renames, &ids, sep)
            };
            let Some(own) = self.shape_under(x, &r)? else {
                return Ok(None);
            };
            let mut members: Vec<(&str, &str, Hash)> = Vec::new();
            for &c in &self.files[at.0].info[i].children {
                let Some(&h) = hashes.get(&c) else {
                    return Ok(None);
                };
                let info = &self.files[at.0].info[c];
                members.push((info.own.as_str(), self.files[at.0].defs[c].kind.as_str(), h));
            }
            members.sort();
            let mut h = blake3::Hasher::new();
            h.update(b"montjoie\0deep\0");
            h.update(&own.0);
            for (name, kind, hash) in members {
                h.update(name.as_bytes());
                h.update(&[0]);
                h.update(kind.as_bytes());
                h.update(&[0]);
                h.update(&hash.0);
            }
            hashes.insert(i, Hash(*h.finalize().as_bytes()));
        }
        Ok(hashes.get(&at.1).copied())
    }

    /// The module names of its file's path.
    pub fn module_names(&self, file: usize) -> Vec<String> {
        match self.files[file].lang {
            Some(lang) => montjoie_lang::module_names(lang, self.files[file].path),
            None => Vec::new(),
        }
    }

    /// The separator of its file's language's module names.
    pub fn separator(&self, file: usize) -> Option<&'static str> {
        let lang = self.files[file].lang?;
        lang.config
            .module_path
            .as_ref()
            .map(|m| m.separator.as_str())
    }
}

/// The [`Info`] of each definition.
fn infos(defs: &[Definition]) -> Vec<Info> {
    let mut info: Vec<Info> = Vec::with_capacity(defs.len());
    for (i, d) in defs.iter().enumerate() {
        let parent = d
            .parent
            .and_then(|p| usize::try_from(p).ok())
            .filter(|&p| p < i);
        let own = match parent {
            Some(p) if !defs[p].name.is_empty() => d
                .name
                .strip_prefix(defs[p].name.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                .filter(|rest| !rest.is_empty())
                .unwrap_or(&d.name),
            _ => &d.name,
        };
        let depth = match parent {
            Some(p) => info[p].depth.saturating_add(1),
            None if i == 0 => 0,
            None => 1,
        };
        info.push(Info {
            own: own.to_string(),
            bare: bare(own).to_string(),
            parent,
            depth,
            children: Vec::new(),
            whole_size: u64::from(d.size),
        });
        if let Some(p) = parent {
            info[p].children.push(i);
        }
    }
    // Children come after their containers: sum from the end.
    for i in (0..defs.len()).rev() {
        if let Some(p) = info[i].parent {
            info[p].whole_size = info[p].whole_size.saturating_add(info[i].whole_size);
        }
    }
    info
}

/// `name` without a trailing `#n` ordinal.
fn bare(name: &str) -> &str {
    match name.rfind('#') {
        Some(at)
            if at > 0
                && at + 1 < name.len()
                && name[at + 1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            &name[..at]
        }
        _ => name,
    }
}

/// The candidate-ordering key: smaller is preferred. The same name; then the same path;
/// then the longest common leading path; then the smaller old address, then new.
pub(super) type OrderKey = (bool, bool, Reverse<usize>, At, At);

pub(super) struct State<'s, 'a> {
    pub old: Table<'s, 'a>,
    pub new: Table<'s, 'a>,
    pub links_old: Vec<Vec<Option<Link>>>,
    pub links_new: Vec<Vec<Option<Link>>>,
    pub book: RenameBook,
}

impl<'s, 'a> State<'s, 'a> {
    pub fn new(old: &'s Side<'a>, new: &'s Side<'a>, given: Renames) -> State<'s, 'a> {
        let (old, new) = (Table::new(old), Table::new(new));
        let none = |t: &Table| -> Vec<Vec<Option<Link>>> {
            t.files.iter().map(|f| vec![None; f.defs.len()]).collect()
        };
        State {
            links_old: none(&old),
            links_new: none(&new),
            old,
            new,
            book: RenameBook::new(given),
        }
    }

    pub fn old_link(&self, at: At) -> Option<Link> {
        self.links_old[at.0][at.1]
    }

    pub fn new_link(&self, at: At) -> Option<Link> {
        self.links_new[at.0][at.1]
    }

    /// Both ends are unlinked.
    pub fn free(&self, o: At, n: At) -> bool {
        self.old_link(o).is_none() && self.new_link(n).is_none()
    }

    /// The definitions of each side nothing is linked to yet: *gone* and *came*.
    pub fn gone(&self) -> Vec<At> {
        self.old
            .all()
            .filter(|&at| self.old_link(at).is_none())
            .collect()
    }

    pub fn came(&self) -> Vec<At> {
        self.new
            .all()
            .filter(|&at| self.new_link(at).is_none())
            .collect()
    }

    /// The two may ever be paired: both modules or neither, and of the same kind.
    pub fn same_kind(&self, o: At, n: At) -> bool {
        self.old.is_module(o) == self.new.is_module(n)
            && self.old.def(o).kind == self.new.def(n).kind
    }

    pub fn same_name(&self, o: At, n: At) -> bool {
        self.old.name_key(o) == self.new.name_key(n)
    }

    pub fn same_path(&self, o: At, n: At) -> bool {
        self.old.path(o) == self.new.path(n)
    }

    /// A tiny definition pairs only with one of the same name or the same path.
    pub fn tiny_allows(&self, o: At, n: At, whole: bool) -> bool {
        classes::allowed(&self.old_node(o, whole), &self.new_node(n, whole))
    }

    /// What the candidate order and the tiny rule look at, on the old side; tiny is
    /// measured with everything inside when `whole`.
    pub fn old_node(&self, at: At, whole: bool) -> Node {
        node(&self.old, at, whole)
    }

    pub fn new_node(&self, at: At, whole: bool) -> Node {
        node(&self.new, at, whole)
    }

    /// The one rule that orders candidates, for every pass. `classes::link_by_class`
    /// (steps 2, 3 and 5, and pairs at the skeleton floor in step 6) re-encodes this
    /// order without listing pairs, and is held to it by the brute-force comparison
    /// tests in `classes.rs`.
    pub fn order_key(&self, o: At, n: At) -> OrderKey {
        let (a, b) = (self.old.path(o), self.new.path(n));
        let common = a
            .split('/')
            .zip(b.split('/'))
            .take_while(|(x, y)| x == y)
            .count();
        (
            !self.same_name(o, n),
            !self.same_path(o, n),
            Reverse(common),
            o,
            n,
        )
    }

    /// Links `o` to `n`, then each member of `o` to the member of `n` of the same own
    /// name and kind, when both are free, and so on down.
    pub fn link(&mut self, o: At, n: At, guess: Option<f64>) {
        let mut stack = vec![(o, n, false)];
        while let Some((o, n, carried)) = stack.pop() {
            if carried && !self.free(o, n) {
                continue;
            }
            self.links_old[o.0][o.1] = Some(Link { other: n, guess });
            self.links_new[n.0][n.1] = Some(Link { other: o, guess });
            let theirs: BTreeMap<&str, usize> = self
                .new
                .info(n)
                .children
                .iter()
                .map(|&c| (self.new.files[n.0].info[c].own.as_str(), c))
                .rev()
                .collect();
            let mut members = Vec::new();
            for &c in &self.old.info(o).children {
                let own = self.old.files[o.0].info[c].own.as_str();
                if let Some(&d) = theirs.get(own) {
                    let (oc, nc) = ((o.0, c), (n.0, d));
                    if self.free(oc, nc) && self.same_kind(oc, nc) {
                        members.push((oc, nc, true));
                    }
                }
            }
            // Popped in source order.
            stack.extend(members.into_iter().rev());
        }
    }

    /// Links, in candidate order and without listing pairs, each old definition of
    /// `sources` to a new one of `targets` sharing a bucket (or a pair of `extras`), when
    /// both are free and the tiny rule allows; see [`classes::link_by_class`].
    pub fn link_classes<B: Ord + Clone>(
        &mut self,
        sources: &[(Node, Vec<B>)],
        targets: &[(Node, Vec<B>)],
        extras: &[(usize, usize)],
        by_depth: bool,
        guess: Option<f64>,
    ) -> Vec<(At, At)> {
        let mut work = 0;
        let mut linking = Linking {
            st: self,
            guess,
            made: Vec::new(),
        };
        classes::link_by_class(sources, targets, extras, by_depth, &mut linking, &mut work);
        super::count(|w| w.probes += work);
        linking.made
    }
}

struct Linking<'x, 's, 'a> {
    st: &'x mut State<'s, 'a>,
    guess: Option<f64>,
    made: Vec<(At, At)>,
}

impl classes::Linker for Linking<'_, '_, '_> {
    fn old_free(&self, at: At) -> bool {
        self.st.old_link(at).is_none()
    }

    fn new_free(&self, at: At) -> bool {
        self.st.new_link(at).is_none()
    }

    fn link(&mut self, o: At, n: At) {
        self.st.link(o, n, self.guess);
        self.made.push((o, n));
    }
}

/// A definition as the candidate order and the tiny rule see it: a module by its path.
fn node(table: &Table, at: At, whole: bool) -> Node {
    let (bare, full) = if table.is_module(at) {
        (table.path(at).to_string(), table.path(at).to_string())
    } else {
        (table.info(at).bare.clone(), table.def(at).name.clone())
    };
    Node {
        at,
        depth: table.info(at).depth,
        bare,
        full,
        path: table.path(at).to_string(),
        tiny: table.tiny(at, whole),
    }
}
