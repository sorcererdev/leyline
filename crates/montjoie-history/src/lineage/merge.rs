//! The rules that apply only at a merge, each on its own. A merge is matched against
//! its first parent like any commit; these rules make an event at a merge say only what
//! no parent already says (design 6.2).
//!
//! - A changed file equal to another parent's takes that parent's state ([`inherited`]).
//! - A new definition equal in address and `shape` to one in another parent takes that
//!   parent's lineage, with no event ([`Versions::lineage_elsewhere`]).
//! - A new definition the match against the first parent leaves created takes the
//!   lineage another parent holds at its address, with `body_changed` when its `shape`
//!   differs ([`Versions::lineage_at_address`]).
//! - A continuing definition's address events are dropped when some parent holds its
//!   lineage at its address, and its content event when some parent holds its lineage
//!   with its `shape` ([`Holders`]).
//! - A lineage lives at one address in a commit: none of the three rules above gives a
//!   definition a lineage the merge already places elsewhere ([`Placed`]); the first
//!   parent's holder keeps it, then the earliest taker in (path, index) order.
//! - A continuing container's `reordered` is dropped when another parent holds its
//!   lineage with the members the two share in the merge's order, none of those the
//!   first parent's container keeps missing ([`Versions::holds_in_order`]).
//! - A `deleted` is dropped for a lineage that lives on in the merge, or whose deletion
//!   is recorded in another parent's history ([`deletion_explained`]).

use std::collections::{BTreeMap, BTreeSet};

use montjoie_lang::{Definition, FileDefs, Hash, Language, for_path};
use montjoie_store::{EventKind, FileState, LineageId, LineageStore, Store};

use crate::lineage::commit::{blob_within_limit, required_state};
use crate::lineage::lookup::{
    Graph, check_state, first_parent as graph_first_parent, is_ancestor, only_ancestors_of,
    state_at,
};
use crate::{BlobId, CommitId, Error, Repo};

/// The state of a changed file whose blob equals the one at the same path in another
/// parent: the first such parent's, in parent order.
pub(super) fn inherited<S: LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    others: &[CommitId],
    path: &str,
    blob: &BlobId,
) -> Result<Option<FileState>, Error> {
    for p in others {
        if blob_within_limit(repo, p, path)?.as_ref() == Some(blob) {
            return Ok(Some(required_state(store, graph, p, path, blob)?));
        }
    }
    Ok(None)
}

/// A file as one parent holds it: its definitions and their lineages.
struct Version {
    defs: FileDefs,
    lineages: Vec<LineageId>,
}

/// A version of a file, borrowed: its definitions and their lineages, index for index.
pub(super) type View<'v> = (&'v FileDefs, &'v [LineageId]);

/// Whether the version holds `lineage` in a definition that satisfies `test`.
fn holds((defs, lineages): View, lineage: LineageId, test: impl Fn(&Definition) -> bool) -> bool {
    defs.defs
        .iter()
        .zip(lineages)
        .any(|(d, l)| *l == lineage && test(d))
}

/// The versions of files in the parents other than the first, read once each.
pub(super) struct Versions<'a> {
    others: &'a [CommitId],
    read: BTreeMap<(usize, String), Option<Version>>,
}

impl<'a> Versions<'a> {
    pub fn new(others: &'a [CommitId]) -> Versions<'a> {
        Versions {
            others,
            read: BTreeMap::new(),
        }
    }

    /// Reads `path` in every other parent, if not read yet.
    fn load<S: Store + LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        path: &str,
        lang: &Language,
    ) -> Result<(), Error> {
        for (i, parent) in self.others.iter().enumerate() {
            let key = (i, path.to_string());
            if self.read.contains_key(&key) {
                continue;
            }
            let version = match blob_within_limit(repo, parent, path)? {
                None => None,
                Some(blob) => {
                    let defs = store.blob_defs(&blob.0.0, lang.name)?.ok_or_else(|| {
                        Error::HistoryNotIndexed(format!("{path} at {}", parent.0.to_hex()))
                    })?;
                    let state = required_state(store, graph, parent, path, &blob)?;
                    check_state(path, &state.lineages, &defs)?;
                    Some(Version {
                        defs,
                        lineages: state.lineages,
                    })
                }
            };
            self.read.insert(key, version);
        }
        Ok(())
    }

    /// The versions of `path` in the other parents, in parent order; `load` first.
    fn of(&self, path: &str) -> impl Iterator<Item = &Version> {
        (0..self.others.len()).filter_map(move |i| {
            self.read
                .get(&(i, path.to_string()))
                .and_then(Option::as_ref)
        })
    }

    /// The lineage of the definition at `path`:`def.name` with `def.shape` in another
    /// parent, the first in parent order; `None` when `first` (the first parent's
    /// version of `path`) already has that address and `shape`, since the first parent
    /// comes first and the matcher keeps its address.
    ///
    /// When this takes another parent's lineage, the first parent's lineage the matcher
    /// linked here (if it differs) is released, and gets `deleted` at the merge unless
    /// the merge carries it elsewhere or another parent's history deleted it.
    ///
    /// Full names are unique within a file (`f`, `f#2`), so the first definition with
    /// the name is the only one.
    pub fn lineage_elsewhere<S: Store + LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        (path, lang): (&str, &Language),
        def: &Definition,
        first: Option<&FileDefs>,
    ) -> Result<Option<LineageId>, Error> {
        let same = |d: &Definition| d.name == def.name && d.shape == def.shape;
        if first.is_some_and(|f| f.defs.iter().any(same)) {
            return Ok(None);
        }
        self.load(repo, store, graph, path, lang)?;
        Ok(self
            .of(path)
            .find_map(|v| v.defs.defs.iter().position(same).map(|i| v.lineages[i])))
    }
}

impl Versions<'_> {
    /// For a definition the match against the first parent left created: the lineage
    /// another parent holds at the same address (path and full name), the first such
    /// parent in parent order, and whether that parent's `shape` there is the same. Same
    /// address is the same definition, at every parent: this is not a guess, and it
    /// applies whatever the definition's size. Full names are unique within a file, so
    /// the first definition with the name is the only one.
    ///
    /// A merge that sides with one parent is silent: a definition the first parent
    /// moved and the merge puts back where another parent holds it takes no address
    /// event, so its last address event can name where the first parent had it. Events
    /// are facts about what each branch did, as for a file equal to another parent's.
    pub fn lineage_at_address<S: Store + LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        (path, lang): (&str, &Language),
        def: &Definition,
    ) -> Result<Option<(LineageId, bool)>, Error> {
        self.load(repo, store, graph, path, lang)?;
        Ok(self.of(path).find_map(|v| {
            v.defs
                .defs
                .iter()
                .position(|d| d.name == def.name)
                .map(|i| (v.lineages[i], v.defs.defs[i].shape == def.shape))
        }))
    }
}

impl Versions<'_> {
    /// Whether another parent holds the lineage `container`, in its version of one of
    /// `places` (the path the container is at now and the path it came from), with the
    /// merge's order of its members: every lineage of `continuing` (the merge's
    /// members that continue from the first parent's container) is directly inside it
    /// there, and the members it shares with the merge (`members`, every member the
    /// merge has, in order) are in the same order. Then the order the merge has is
    /// that parent's, and a `reordered` at the merge would repeat what that parent's
    /// history says. A parent that lacks a continuing member, or has a shared member
    /// elsewhere in the order, does not explain the merge's order: the event stays.
    #[allow(clippy::too_many_arguments)]
    pub fn holds_in_order<S: Store + LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        container: LineageId,
        members: &[LineageId],
        continuing: &[LineageId],
        places: [(&str, &Language); 2],
    ) -> Result<bool, Error> {
        let ours: BTreeSet<LineageId> = members.iter().copied().collect();
        for (path, lang) in places {
            self.load(repo, store, graph, path, lang)?;
            for v in self.of(path) {
                let Some(at) = v.lineages.iter().position(|l| *l == container) else {
                    continue;
                };
                let theirs: Vec<LineageId> = (0..v.defs.defs.len())
                    .filter(|&i| montjoie_lang::container(&v.defs.defs, i) == Some(at))
                    .map(|i| v.lineages[i])
                    .collect();
                let held: BTreeSet<LineageId> = theirs.iter().copied().collect();
                if !continuing.iter().all(|l| held.contains(l)) {
                    continue;
                }
                let shared_there: Vec<&LineageId> =
                    theirs.iter().filter(|l| ours.contains(l)).collect();
                let shared_here: Vec<&LineageId> =
                    members.iter().filter(|l| held.contains(l)).collect();
                // An order takes two members.
                if shared_here.len() >= 2 && shared_there == shared_here {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

/// What the parents already say about one continuing definition at a merge: whether
/// some parent holds its lineage at its address, and whether some parent holds it with
/// its `shape`. Only the parents' versions of the path it is at now and of the path it
/// came from are looked at.
pub(super) struct Holders {
    at_address: bool,
    with_shape: bool,
}

impl Holders {
    /// `first` are the first parent's versions of the path the definition is at now (if
    /// it had one) and of the path it came from; `places` the same two paths with their
    /// language, for the other parents.
    #[allow(clippy::too_many_arguments)]
    pub fn find<S: Store + LineageStore>(
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        versions: &mut Versions,
        lineage: LineageId,
        def: &Definition,
        first: [Option<View>; 2],
        places: [(&str, &Language); 2],
    ) -> Result<Holders, Error> {
        let mut holders = Holders {
            at_address: false,
            with_shape: false,
        };
        let mut look = |v: View, here: bool| {
            if here && holds(v, lineage, |d| d.name == def.name) {
                holders.at_address = true;
            }
            if holds(v, lineage, |d| d.shape == def.shape) {
                holders.with_shape = true;
            }
        };
        for (n, v) in first.into_iter().enumerate() {
            if let Some(v) = v {
                look(v, n == 0);
            }
        }
        for (n, (path, lang)) in places.into_iter().enumerate() {
            versions.load(repo, store, graph, path, lang)?;
            for v in versions.of(path) {
                look((&v.defs, &v.lineages), n == 0);
            }
        }
        Ok(holders)
    }

    /// Whether an event of this kind still says something no parent says.
    pub fn keeps(&self, kind: EventKind) -> bool {
        match kind {
            EventKind::Moved | EventKind::MovedWithParent | EventKind::Renamed => !self.at_address,
            EventKind::BodyChanged
            | EventKind::IdentifiersChanged
            | EventKind::ReferencesUpdated
            | EventKind::MembersChanged => !self.with_shape,
            EventKind::Reordered | EventKind::Created | EventKind::Deleted => true,
        }
    }
}

/// Whether a `deleted` for `lineage` at a merge is already accounted for: the lineage
/// lives on in the merge (`alive`), or it has a `deleted` event at one of `others` (the
/// parents other than the one it is held in) or an ancestor of one.
///
/// Known shape: a lineage deleted on either side of a merge and kept by the merge lives
/// on, so its events can show `deleted` before later ones. Known gap: a lineage deleted
/// on a branch, kept by an earlier merge, then dropped by a later merge's resolution
/// gets no event at that later merge.
pub(super) fn deletion_explained<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    lineage: LineageId,
    alive: &BTreeSet<LineageId>,
    others: &[CommitId],
) -> Result<bool, Error> {
    if alive.contains(&lineage) {
        return Ok(true);
    }
    for e in store.events(lineage)? {
        if e.kind != EventKind::Deleted {
            continue;
        }
        for p in others {
            if is_ancestor(store, graph, &e.commit, &p.0)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Where this merge already places each lineage, for the one-address rule: the first
/// parent's holders first (the lineages its match continued, those a file taken whole
/// has where the first parent has them, and those in files the merge leaves equal to
/// the first parent's), then each lineage taken from another parent.
pub(super) struct Placed<'a> {
    first: &'a CommitId,
    /// Every path the merge changes against the first parent.
    changed: &'a BTreeSet<String>,
    at: BTreeMap<LineageId, (String, String, Hash)>,
}

impl<'a> Placed<'a> {
    pub fn new(first: &'a CommitId, changed: &'a BTreeSet<String>) -> Placed<'a> {
        Placed {
            first,
            changed,
            at: BTreeMap::new(),
        }
    }

    /// Removes `lineage` from what is placed, if it is placed at `path`:`name`: the
    /// definition there took another lineage.
    pub fn release(&mut self, lineage: LineageId, path: &str, name: &str) {
        if self
            .at
            .get(&lineage)
            .is_some_and(|(p, n, _)| p == path && n == name)
        {
            self.at.remove(&lineage);
        }
    }

    /// Records that `lineage` is at `path`:`name`, unless it is placed already.
    pub fn place(&mut self, lineage: LineageId, path: &str, name: &str, shape: Hash) {
        self.at
            .entry(lineage)
            .or_insert_with(|| (path.to_string(), name.to_string(), shape));
    }

    /// The `shape` of the definition that holds `lineage` at another address than
    /// `path`:`name` in this merge, if one does. Files the merge leaves equal to the
    /// first parent's are looked up only at the paths in the lineage's own events.
    pub fn elsewhere<S: Store + LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        lineage: LineageId,
        (path, name): (&str, &str),
    ) -> Result<Option<Hash>, Error> {
        if let Some((p, n, shape)) = self.at.get(&lineage) {
            return Ok((p != path || n != name).then_some(*shape));
        }
        let mut paths: BTreeSet<String> = BTreeSet::new();
        for e in store.events(lineage)? {
            paths.insert(e.path);
            if let Some((p, _)) = e.from {
                paths.insert(p);
            }
        }
        for p in paths {
            if self.changed.contains(&p) {
                continue;
            }
            let Some(lang) = for_path(&p) else {
                continue;
            };
            let Some(blob) = blob_within_limit(repo, self.first, &p)? else {
                continue;
            };
            let Some(state) = state_at(store, graph, &self.first.0, &p, &blob.0)? else {
                continue;
            };
            let Some(i) = state.lineages.iter().position(|l| *l == lineage) else {
                continue;
            };
            let defs = store.blob_defs(&blob.0.0, lang.name)?.ok_or_else(|| {
                Error::HistoryNotIndexed(format!("{p} at {}", self.first.0.to_hex()))
            })?;
            check_state(&p, &state.lineages, &defs)?;
            let d = &defs.defs[i];
            self.place(lineage, &p, &d.name, d.shape);
            return Ok(Some(d.shape));
        }
        Ok(None)
    }
}

/// A lineage another parent would give a definition of the merge's match.
#[derive(Clone)]
pub(super) enum Take {
    /// It takes the lineage; with an event when its `shape` differs from that parent's.
    Taken(LineageId, Option<EventKind>),
    /// The lineage is placed elsewhere in the merge, by a definition with this `shape`.
    Refused(LineageId, Hash),
}

/// Decides, for one definition of the merge's match, whether another parent's lineage
/// applies (`lineage_elsewhere`, then for a created one `lineage_at_address`) and
/// whether the one-address rule lets it take it.
#[allow(clippy::too_many_arguments)]
pub(super) fn take<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    versions: &mut Versions,
    placed: &mut Placed,
    (path, lang): (&str, &Language),
    def: &Definition,
    created: bool,
    first: Option<&FileDefs>,
) -> Result<Option<Take>, Error> {
    let candidate =
        match versions.lineage_elsewhere(repo, store, graph, (path, lang), def, first)? {
            Some(l) => Some((l, None)),
            None if created => versions
                .lineage_at_address(repo, store, graph, (path, lang), def)?
                .map(|(l, same)| (l, (!same).then_some(EventKind::BodyChanged))),
            None => None,
        };
    let Some(candidate) = candidate else {
        return Ok(None);
    };
    decide(repo, store, graph, placed, path, def, candidate).map(Some)
}

/// Whether the one-address rule lets the definition at `path` take the lineage: taken
/// (and placed) unless the merge places it elsewhere already.
pub(super) fn decide<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    placed: &mut Placed,
    path: &str,
    def: &Definition,
    (lineage, event): (LineageId, Option<EventKind>),
) -> Result<Take, Error> {
    if let Some(shape) = placed.elsewhere(repo, store, graph, lineage, (path, &def.name))? {
        return Ok(Take::Refused(lineage, shape));
    }
    placed.place(lineage, path, &def.name, def.shape);
    Ok(Take::Taken(lineage, event))
}

/// What the one-address rule needs of a file taken whole from another parent: its
/// definitions, and for each whether the first parent holds its lineage at the same
/// name in its own version of the path.
pub(super) struct Whole {
    defs: FileDefs,
    held_by_first: Vec<bool>,
}

/// Reads a file taken whole and places the entries the first parent holds at the same
/// address. The first parent's holder keeps a lineage, so these are placed with the
/// match's continued definitions, before any take is decided: no definition elsewhere
/// in the merge takes one of them from a third parent.
pub(super) fn place_held_by_first<S: Store + LineageStore>(
    store: &S,
    graph: &mut Graph,
    placed: &mut Placed,
    commit: &CommitId,
    file: &InheritedFile,
) -> Result<Whole, Error> {
    let path = file.state.path.as_str();
    let not_indexed =
        |c: &CommitId| Error::HistoryNotIndexed(format!("{path} at {}", c.0.to_hex()));
    let defs = store
        .blob_defs(&file.state.blob.0, file.lang.name)?
        .ok_or_else(|| not_indexed(commit))?;
    check_state(path, &file.state.lineages, &defs)?;
    // The first parent's version of this path: what it holds at each name here.
    let mut first_here: BTreeMap<String, LineageId> = BTreeMap::new();
    if let Some(blob) = &file.first_blob {
        let first_defs = store
            .blob_defs(&blob.0.0, file.lang.name)?
            .ok_or_else(|| not_indexed(placed.first))?;
        let state = required_state(store, graph, placed.first, path, blob)?;
        check_state(path, &state.lineages, &first_defs)?;
        for (d, l) in first_defs.defs.iter().zip(state.lineages) {
            first_here.insert(d.name.clone(), l);
        }
    }
    let mut held_by_first = Vec::with_capacity(defs.defs.len());
    for (d, l) in defs.defs.iter().zip(&file.state.lineages) {
        let held = first_here.get(&d.name) == Some(l);
        if held {
            placed.place(*l, path, &d.name, d.shape);
        }
        held_by_first.push(held);
    }
    Ok(Whole {
        defs,
        held_by_first,
    })
}

/// A file the merge takes whole from another parent, under the one-address rule: each
/// lineage the merge places elsewhere is replaced by one created at the merge, with
/// `copied_from` the lineage when the shapes are equal. Returns the state to write and
/// the `created` events as (name, lineage, copied_from).
#[allow(clippy::type_complexity)]
pub(super) fn inherited_once<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    placed: &mut Placed,
    commit: &CommitId,
    file: &InheritedFile,
    whole: &Whole,
) -> Result<(FileState, Vec<(String, LineageId, Option<LineageId>)>), Error> {
    let path = file.state.path.as_str();
    let mut state = file.state.clone();
    let mut created = Vec::new();
    for (i, d) in whole.defs.defs.iter().enumerate() {
        if whole.held_by_first[i] {
            continue;
        }
        let lineage = state.lineages[i];
        if let Some(shape) = placed.elsewhere(repo, store, graph, lineage, (path, &d.name))? {
            let fresh = LineageId::derive(&commit.0, path, &d.name);
            created.push((d.name.clone(), fresh, (shape == d.shape).then_some(lineage)));
            state.lineages[i] = fresh;
            continue;
        }
        placed.place(lineage, path, &d.name, d.shape);
    }
    Ok((state, created))
}

/// A changed file whose blob equals another parent's: that parent's state, the file's
/// language, and the first parent's blob at the path, if it had the file.
pub(super) struct InheritedFile {
    pub state: FileState,
    pub lang: &'static Language,
    pub first_blob: Option<BlobId>,
}

/// The first parent's lineages in files the merge leaves equal to it: is `lineage` one
/// of them? Each such file's state is read once.
pub(super) struct Unchanged<'a> {
    first: &'a CommitId,
    changed: &'a BTreeSet<String>,
    states: BTreeMap<String, Option<Vec<LineageId>>>,
}

impl<'a> Unchanged<'a> {
    pub fn new(first: &'a CommitId, changed: &'a BTreeSet<String>) -> Unchanged<'a> {
        Unchanged {
            first,
            changed,
            states: BTreeMap::new(),
        }
    }

    fn state<S: LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        path: &str,
    ) -> Result<Option<&Vec<LineageId>>, Error> {
        if !self.states.contains_key(path) {
            let state = match blob_within_limit(repo, self.first, path)? {
                Some(blob) if for_path(path).is_some() => {
                    state_at(store, graph, &self.first.0, path, &blob.0)?.map(|s| s.lineages)
                }
                _ => None,
            };
            self.states.insert(path.to_string(), state);
        }
        Ok(self.states[path].as_ref())
    }

    /// Whether the merge carries `lineage` in a file it leaves equal to the first
    /// parent's: at `hint` (a path it was seen at) or at a path of one of its events.
    pub fn carries<S: LineageStore>(
        &mut self,
        repo: &Repo,
        store: &S,
        graph: &mut Graph,
        lineage: LineageId,
        hint: &str,
    ) -> Result<bool, Error> {
        let mut paths: BTreeSet<String> = BTreeSet::from([hint.to_string()]);
        for e in store.events(lineage)? {
            paths.insert(e.path);
            if let Some((p, _)) = e.from {
                paths.insert(p);
            }
        }
        for p in paths {
            if self.changed.contains(&p) {
                continue;
            }
            if self
                .state(repo, store, graph, &p)?
                .is_some_and(|ls| ls.contains(&lineage))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// A lineage a parent holds, at its address there, that the merge might not carry; with
/// the index of the parent among the merge's parents.
pub(super) struct Held {
    pub parent: usize,
    pub path: String,
    pub name: String,
    pub lineage: LineageId,
}

/// The lineages each parent other than the first holds in the files its side changed
/// since it left the first parent's history: those are the only places where it can
/// hold a lineage the first parent does not, even where both have the same blob. In
/// parent, path, index order.
pub(super) fn other_sides<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    parents: &[CommitId],
    readable: impl Fn(&str) -> Option<&'static Language>,
) -> Result<Vec<Held>, Error> {
    let first = &parents[0];
    let mut out = Vec::new();
    for (k, parent) in parents.iter().enumerate().skip(1) {
        let mut paths: BTreeSet<String> = BTreeSet::new();
        for c in only_ancestors_of(store, graph, &parent.0, &first.0)? {
            let from = graph_first_parent(store, graph, &c)?;
            for change in repo.changed_paths(from.as_ref(), &CommitId(c))? {
                paths.insert(change.path);
            }
        }
        for path in paths {
            let Some(lang) = readable(&path) else {
                continue;
            };
            let Some(blob) = blob_within_limit(repo, parent, &path)? else {
                continue;
            };
            let defs = store.blob_defs(&blob.0.0, lang.name)?.ok_or_else(|| {
                Error::HistoryNotIndexed(format!("{path} at {}", parent.0.to_hex()))
            })?;
            let state = required_state(store, graph, parent, &path, &blob)?;
            check_state(&path, &state.lineages, &defs)?;
            for (d, l) in defs.defs.iter().zip(state.lineages) {
                out.push(Held {
                    parent: k,
                    path: path.clone(),
                    name: d.name.clone(),
                    lineage: l,
                });
            }
        }
    }
    Ok(out)
}
