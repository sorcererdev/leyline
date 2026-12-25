//! Who uses a definition, from the table of every name alone (design 6.2). Every place
//! that writes the target's name, or a name an import gives it, is in one of three
//! lists: the answer, resolved to the target; elsewhere, resolved to something else;
//! and the remainder, which the engine did not settle. What a definition uses is the
//! same three lists over the names it writes; whether one definition reaches another
//! follows what each name was resolved to.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::graph::DefId;
use super::places::{PlacedName, Places, Settled, TextId};

/// Why a place was not settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Unresolved,
    TurnedAway,
    NoDefinitionRead,
    OnNoName,
    FileNotCovered,
}

impl Why {
    /// The words an answer writes for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Unresolved => "unresolved",
            Why::TurnedAway => "turned away",
            Why::NoDefinitionRead => "no definition read",
            Why::OnNoName => "on no name",
            Why::FileNotCovered => "file not covered",
        }
    }
}

/// What a name is, as the lists sort it. Every name is exactly one of these, so a
/// `match` on it places every name in a list or says it binds.
enum Kind<'a> {
    /// Inside a node that binds names: in no list.
    Binds,
    /// Resolved to these definitions, never none.
    Defs(&'a [DefId]),
    /// Resolved to a local or to a symbol outside the repository: [`Elsewhere::Local`]
    /// or [`Elsewhere::Outside`].
    Other(Elsewhere),
    /// Not settled.
    Unsettled(Why),
}

impl Kind<'_> {
    fn of(what: &Settled) -> Kind<'_> {
        match what {
            Settled::Binds => Kind::Binds,
            // The graph never resolves a name to no definition; a table that says so
            // has settled nothing.
            Settled::Defs(ids) if ids.is_empty() => Kind::Unsettled(Why::Unresolved),
            Settled::Defs(ids) => Kind::Defs(ids),
            Settled::Local => Kind::Other(Elsewhere::Local),
            Settled::Outside { .. } => Kind::Other(Elsewhere::Outside),
            Settled::Unresolved => Kind::Unsettled(Why::Unresolved),
            Settled::TurnedAway(_) => Kind::Unsettled(Why::TurnedAway),
            Settled::NoDefinitionRead => Kind::Unsettled(Why::NoDefinitionRead),
            Settled::OnNoName => Kind::Unsettled(Why::OnNoName),
            Settled::FileNotCovered => Kind::Unsettled(Why::FileNotCovered),
        }
    }
}

/// A place the engine did not settle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsettled {
    /// An index into [`Places::names`].
    pub name: u32,
    pub why: Why,
}

/// What a place resolved to, when not to the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Elsewhere {
    /// Another definition: the first the place was resolved to.
    Def(DefId),
    Local,
    /// A symbol the repository does not define.
    Outside,
}

/// The three lists of a target, and the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lists {
    /// The definitions that write a name resolved to the target; sorted, each once. For
    /// [`uses`], the definitions the names of the target's whole ([`whole`]) are
    /// resolved to, none of the whole.
    pub answer: Vec<DefId>,
    /// For an implied member, the definitions that only write its container's name;
    /// sorted, none of `answer`. For [`uses`], the implied members named only together
    /// with their container.
    pub implied: Vec<DefId>,
    /// How many places were resolved to the target. For [`uses`], how many of its names
    /// put a definition in `answer` or `implied`.
    pub answer_places: u32,
    /// In the order of [`Places::names`].
    pub remainder: Vec<Unsettled>,
    /// How many places resolved to each other thing: largest first, then a definition
    /// by its address, then `Local`, then `Outside`.
    pub elsewhere: Vec<(Elsewhere, u32)>,
    /// How many of the files not read count, with the files read with a syntax error
    /// ([`PlacesFile::partial`](crate::PlacesFile::partial)) that count. For [`uses`],
    /// the files read with a syntax error that hold a definition whose names it reads.
    pub files_not_read: u32,
    /// A definition of the target is in a file the indexer was not shown.
    pub target_not_covered: bool,
    /// Nothing is left unsettled, no file that counts was left unread, and the target's
    /// own file is covered.
    pub complete: bool,
}

/// Every definition whose address without ordinals is that of `id`, in order.
pub fn target(places: &Places, id: DefId) -> Vec<DefId> {
    let address = without_ordinals(&places.defs[id as usize].address);
    (0..places.defs.len() as DefId)
        .filter(|&d| without_ordinals(&places.defs[d as usize].address) == address)
        .collect()
}

/// `address` with every `#<digits>` removed: the address of a definition however many
/// times it is written.
pub fn without_ordinals(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    let mut rest = address;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            out.push('#');
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// A definition a wanted text names: the target, or the container of an implied
/// target.
struct Named {
    /// Its own name.
    own: TextId,
    /// The containers of its definitions when it is a member, that is when they are
    /// not modules; none when it is top-level or a module.
    hosts: Option<Vec<DefId>>,
    /// Its container is a module.
    top_level: bool,
}

impl Named {
    /// The definition whose parts are `defs`, not empty.
    fn of(places: &Places, defs: &[DefId]) -> Named {
        let containers: Vec<DefId> = defs
            .iter()
            .filter_map(|&d| places.defs[d as usize].container)
            .collect();
        let member = containers.iter().any(|&c| !is_module(places, c));
        Named {
            own: places.defs[defs[0] as usize].own,
            top_level: !containers.is_empty() && !member,
            hosts: member.then_some(containers),
        }
    }

    /// Whether the narrowing keeps `name`, whose text names this definition.
    fn keeps(&self, places: &Places, name: &PlacedName) -> bool {
        if let Some(hosts) = &self.hosts {
            return !name.bare || is_within(places, name.def, hosts);
        }
        if name.bare {
            return true;
        }
        let Some(front) = name.follows else {
            return true;
        };
        match &places.names[front as usize].what {
            Settled::Defs(ids) => ids.iter().any(|&d| is_module(places, d)),
            Settled::Outside { module } => *module,
            Settled::Local => false,
            _ => true,
        }
    }
}

fn is_module(places: &Places, d: DefId) -> bool {
    places.defs[d as usize].container.is_none()
}

/// Whether `def` is one of `hosts` or inside one.
fn is_within(places: &Places, def: DefId, hosts: &[DefId]) -> bool {
    let mut at = Some(def);
    while let Some(d) = at {
        if hosts.contains(&d) {
            return true;
        }
        at = places.defs[d as usize].container;
    }
    false
}

/// The containers of `target`'s definitions when it is an implied member, each once;
/// else none.
fn implied_containers(places: &Places, target: &[DefId]) -> Vec<DefId> {
    let implied = target
        .first()
        .is_some_and(|&d| places.defs[d as usize].implied);
    if !implied {
        return Vec::new();
    }
    let mut containers: Vec<DefId> = target
        .iter()
        .filter_map(|&d| places.defs[d as usize].container)
        .collect();
    containers.sort_unstable();
    containers.dedup();
    containers
}

/// The definitions the wanted texts name: the target, then its container when the
/// target is an implied member.
fn named(places: &Places, target: &[DefId]) -> Vec<Named> {
    if target.is_empty() {
        return Vec::new();
    }
    let mut named = vec![Named::of(places, target)];
    let containers = implied_containers(places, target);
    if !containers.is_empty() {
        named.push(Named::of(places, &containers));
    }
    named
}

/// The wanted texts, each with the index in `named` of the definition it names: their
/// own names, then, for a top-level one, every text joined to its name through the
/// alias pairs of any file, the pairs of all files taken together. Each is wanted in
/// every file.
fn wanted(named: &[Named], joined: &Joined) -> BTreeMap<TextId, usize> {
    let mut wanted = BTreeMap::new();
    for (i, n) in named.iter().enumerate() {
        wanted.entry(n.own).or_insert(i);
    }
    for (i, n) in named.iter().enumerate() {
        if !n.top_level {
            continue;
        }
        let mut seen = BTreeSet::from([n.own]);
        let mut next = vec![n.own];
        while let Some(text) = next.pop() {
            for &other in joined.get(&text).into_iter().flatten() {
                if seen.insert(other) {
                    wanted.entry(other).or_insert(i);
                    next.push(other);
                }
            }
        }
    }
    wanted
}

/// The texts each text is paired with by an alias of any file.
type Joined = BTreeMap<TextId, Vec<TextId>>;

fn joined(places: &Places) -> Joined {
    let mut joined: Joined = BTreeMap::new();
    for file in &places.files {
        for &(a, b) in &file.aliases {
            joined.entry(a).or_default().push(b);
            joined.entry(b).or_default().push(a);
        }
    }
    joined
}

/// The texts a place may write and be a candidate of `target` ([`candidates`]): the
/// target's own name, its container's when it is an implied member, and every text
/// joined to a top-level one's through the alias pairs of any file. Sorted, each once.
pub fn wanted_texts(places: &Places, target: &[DefId]) -> Vec<TextId> {
    Wanted::of(places, target, &joined(places))
        .texts
        .into_keys()
        .collect()
}

/// What makes a place a candidate of one target.
struct Wanted<'t> {
    target: &'t [DefId],
    named: Vec<Named>,
    /// Each wanted text, with the index in `named` of the definition it names.
    texts: BTreeMap<TextId, usize>,
}

impl<'t> Wanted<'t> {
    /// `joined` is [`joined`] of `places`.
    fn of(places: &Places, target: &'t [DefId], joined: &Joined) -> Wanted<'t> {
        let named = named(places, target);
        Wanted {
            target,
            texts: wanted(&named, joined),
            named,
        }
    }

    /// Whether `name`, in a file that counts, might refer to the target: it does not
    /// bind, and the index gave it to the target but it was turned away, whatever its
    /// text and the narrowing; or its text is wanted and the narrowing keeps it.
    fn keeps(&self, places: &Places, name: &PlacedName) -> bool {
        match &name.what {
            Settled::Binds => false,
            Settled::TurnedAway(ids) if ids.iter().any(|d| self.target.contains(d)) => true,
            _ => self
                .texts
                .get(&name.text)
                .is_some_and(|&n| self.named[n].keeps(places, name)),
        }
    }
}

/// The places that might refer to `target`: the names of the files `inside` says count,
/// not binding, whose text is wanted and that the narrowing keeps, and those the index
/// gave to the target that were turned away. Indexes into [`Places::names`], in order.
pub fn candidates(places: &Places, target: &[DefId], inside: &dyn Fn(&str) -> bool) -> Vec<u32> {
    let wanted = Wanted::of(places, target, &joined(places));
    let mut out = Vec::new();
    // The file of the names last seen, and whether it counts.
    let mut file: Option<(u32, bool)> = None;
    for (i, name) in places.names.iter().enumerate() {
        let f = places.defs[name.def as usize].file;
        if file.is_none_or(|(at, _)| at != f) {
            file = Some((f, inside(&places.files[f as usize].path)));
        }
        if file.is_some_and(|(_, counts)| counts) && wanted.keeps(places, name) {
            out.push(i as u32);
        }
    }
    out
}

/// Who uses `target`, in the files `inside` says count.
pub fn users(places: &Places, target: &[DefId], inside: &dyn Fn(&str) -> bool) -> Lists {
    let holds_target = |ids: &[DefId]| ids.iter().any(|d| target.contains(d));
    let mut answer_places = 0;
    let mut remainder = Vec::new();
    let mut counts: BTreeMap<Elsewhere, u32> = BTreeMap::new();
    for n in candidates(places, target, inside) {
        let other = match Kind::of(&places.names[n as usize].what) {
            // A candidate never binds.
            Kind::Binds => continue,
            Kind::Defs(ids) if holds_target(ids) => {
                answer_places += 1;
                continue;
            }
            Kind::Defs(ids) => Elsewhere::Def(ids[0]),
            Kind::Other(other) => other,
            Kind::Unsettled(why) => {
                remainder.push(Unsettled { name: n, why });
                continue;
            }
        };
        *counts.entry(other).or_default() += 1;
    }
    let elsewhere = ranked(places, counts);

    // The answer is the engine's, under whatever text and whatever the narrowing: each
    // definition with a name resolved to the target, and whether one of those names
    // does not also hold the container of an implied target.
    let containers = implied_containers(places, target);
    let mut writers: BTreeMap<DefId, bool> = BTreeMap::new();
    for name in &places.names {
        let Settled::Defs(ids) = &name.what else {
            continue;
        };
        if !holds_target(ids) || !inside(&places.file_of(name).path) {
            continue;
        }
        let itself = !ids.iter().any(|d| containers.contains(d));
        *writers.entry(name.def).or_default() |= itself;
    }
    // A target in two parts names itself only to declare its second part; one in one
    // part that names itself is its own user.
    if target.len() > 1 {
        writers.retain(|d, _| !target.contains(d));
    }
    let (answer, implied): (Vec<_>, Vec<_>) = writers.into_iter().partition(|&(_, w)| w);
    let partial = places
        .files
        .iter()
        .filter(|f| f.partial && inside(&f.path))
        .count();
    let files_not_read =
        (places.unread.iter().filter(|path| inside(path)).count() + partial) as u32;
    let target_not_covered = not_covered(places, target);
    // A module's own name is the empty text: no place is spelled like it, so the places
    // that write its name are in no list.
    let module = target.first().is_some_and(|&d| is_module(places, d));
    Lists {
        answer: answer.into_iter().map(|(d, _)| d).collect(),
        implied: implied.into_iter().map(|(d, _)| d).collect(),
        answer_places,
        complete: remainder.is_empty() && files_not_read == 0 && !target_not_covered && !module,
        remainder,
        elsewhere,
        files_not_read,
        target_not_covered,
    }
}

/// `counts` largest first, then a definition by its address, then `Local`, then
/// `Outside`.
fn ranked(places: &Places, counts: BTreeMap<Elsewhere, u32>) -> Vec<(Elsewhere, u32)> {
    let mut elsewhere: Vec<(Elsewhere, u32)> = counts.into_iter().collect();
    let rank = |e: &Elsewhere| match *e {
        Elsewhere::Def(d) => (0, places.defs[d as usize].address.as_str(), d),
        Elsewhere::Local => (1, "", 0),
        Elsewhere::Outside => (2, "", 0),
    };
    elsewhere.sort_by(|(a, x), (b, y)| y.cmp(x).then_with(|| rank(a).cmp(&rank(b))));
    elsewhere
}

/// Whether a definition of `target` is in a file the indexer was not shown.
fn not_covered(places: &Places, target: &[DefId]) -> bool {
    target.iter().any(|&d| {
        let file = places.defs[d as usize].file as usize;
        places.files[file].not_covered.is_some()
    })
}

/// The whole of `target`: its definitions and every definition inside one of them (a
/// class with its members, a module with everything in it), in id order.
pub fn whole(places: &Places, target: &[DefId]) -> Vec<DefId> {
    (0..places.defs.len() as DefId)
        .filter(|&d| is_within(places, d, target))
        .collect()
}

/// Whether each definition of `places` is one of `ids`, by id.
fn marks(places: &Places, ids: &[DefId]) -> Vec<bool> {
    let mut marks = vec![false; places.defs.len()];
    for &d in ids {
        marks[d as usize] = true;
    }
    marks
}

/// What `target` uses: the same three lists over the names every definition of its
/// whole writes ([`whole`]). Nothing of the whole is listed. A module is listed like any
/// definition.
pub fn uses(places: &Places, target: &[DefId]) -> Lists {
    let whole = whole(places, target);
    let inside = marks(places, &whole);
    let mut answer_places = 0;
    let mut remainder = Vec::new();
    let mut counts: BTreeMap<Elsewhere, u32> = BTreeMap::new();
    // Each definition named, and whether a name gives it without its container.
    let mut named: BTreeMap<DefId, bool> = BTreeMap::new();
    for (n, name) in places.names.iter().enumerate() {
        if !inside[name.def as usize] {
            continue;
        }
        match Kind::of(&name.what) {
            Kind::Binds => {}
            Kind::Defs(ids) => {
                // A target never lists one of its own parts, nor anything inside it.
                let mut others = ids.iter().filter(|&&d| !inside[d as usize]).peekable();
                if others.peek().is_some() {
                    answer_places += 1;
                }
                for &d in others {
                    let def = &places.defs[d as usize];
                    let by_container =
                        def.implied && def.container.is_some_and(|c| ids.contains(&c));
                    *named.entry(d).or_default() |= !by_container;
                }
            }
            Kind::Other(other) => *counts.entry(other).or_default() += 1,
            Kind::Unsettled(why) => remainder.push(Unsettled {
                name: n as u32,
                why,
            }),
        }
    }
    let (answer, implied): (Vec<_>, Vec<_>) = named.into_iter().partition(|&(_, w)| w);
    let target_not_covered = not_covered(places, target);
    let files_not_read = partial_files(places, &whole);
    Lists {
        answer: answer.into_iter().map(|(d, _)| d).collect(),
        implied: implied.into_iter().map(|(d, _)| d).collect(),
        answer_places,
        complete: remainder.is_empty() && files_not_read == 0 && !target_not_covered,
        remainder,
        elsewhere: ranked(places, counts),
        files_not_read,
        target_not_covered,
    }
}

/// How many files read with a syntax error hold one of `defs`.
fn partial_files(places: &Places, defs: &[DefId]) -> u32 {
    let files: BTreeSet<u32> = defs
        .iter()
        .map(|&d| places.defs[d as usize].file)
        .filter(|&f| places.files[f as usize].partial)
        .collect();
    files.len() as u32
}

/// Whether one definition reaches another, through the definitions each names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// From a definition of the whole of `a` to one of the whole of `b` ([`whole`]), at
    /// least one edge; a shortest one.
    pub chain: Option<Vec<DefId>>,
    /// The definitions reached from the whole of `a`, those of the whole included; with
    /// a chain, those reached when it was found, its end included.
    pub reached: u32,
    /// Without a chain, the names of the definitions reached that were not settled;
    /// else 0.
    pub unsettled: u32,
    /// Of those, the ones that might refer to `b` or to a definition inside it, each
    /// taken as its own target ([`candidates`]), in the order of [`Places::names`].
    pub named: Vec<Unsettled>,
    /// Without a chain, the files read with a syntax error that hold a definition
    /// reached; else 0.
    pub files_not_read: u32,
    /// There is a chain, or no name on the way is unsettled and no file that holds a
    /// definition reached was read with a syntax error.
    pub complete: bool,
}

/// Whether `a` reaches `b`, each standing for its whole ([`whole`]). An edge goes from a
/// definition to every definition a name of it is resolved to, except between the parts
/// of a definition written more than once: as in [`users`], a part that names another
/// part declares it and does not use it. Containment is no edge. The search is
/// breadth-first from the definitions of the whole of `a`, neighbours in id order, and
/// stops at the first of the whole of `b` reached by an edge.
pub fn reach(places: &Places, a: &[DefId], b: &[DefId]) -> Reach {
    let ends = whole(places, b);
    let is_end = marks(places, &ends);
    let Search {
        seen,
        reached,
        chain,
    } = search(places, a, &is_end);
    if let Some(chain) = chain {
        return Reach {
            chain: Some(chain),
            reached,
            unsettled: 0,
            named: Vec::new(),
            files_not_read: 0,
            complete: true,
        };
    }
    let on_the_way = |n: usize| seen[places.names[n].def as usize];
    let why = |n: usize| match Kind::of(&places.names[n].what) {
        Kind::Unsettled(why) => Some(why),
        Kind::Binds | Kind::Defs(_) | Kind::Other(_) => None,
    };
    let unsettled = (0..places.names.len())
        .filter(|&n| on_the_way(n) && why(n).is_some())
        .count() as u32;
    // `b`, then each definition inside it as its own target, each once. Every part of
    // a definition inside `b` is inside `b` too, so the targets are those of `ends`.
    let mut inner: BTreeMap<String, Vec<DefId>> = BTreeMap::new();
    for &d in ends.iter().filter(|d| !b.contains(d)) {
        let address = without_ordinals(&places.defs[d as usize].address);
        inner.entry(address).or_default().push(d);
    }
    let joined = joined(places);
    let wanted: Vec<Wanted> = std::iter::once(b)
        .chain(inner.values().map(Vec::as_slice))
        .map(|t| Wanted::of(places, t, &joined))
        .collect();
    let named = (0..places.names.len())
        .filter(|&n| on_the_way(n))
        .filter_map(|n| why(n).map(|why| (n, why)))
        .filter(|&(n, _)| wanted.iter().any(|w| w.keeps(places, &places.names[n])))
        .map(|(n, why)| Unsettled {
            name: n as u32,
            why,
        })
        .collect();
    let seen: Vec<DefId> = (0..places.defs.len() as DefId)
        .filter(|&d| seen[d as usize])
        .collect();
    let files_not_read = partial_files(places, &seen);
    Reach {
        chain: None,
        reached,
        unsettled,
        named,
        files_not_read,
        complete: unsettled == 0 && files_not_read == 0,
    }
}

/// The definitions reached from the whole of `a` ([`whole`]), as [`reach`] searches with
/// no end: every one, in id order.
pub fn reached(places: &Places, a: &[DefId]) -> Vec<DefId> {
    let seen = search(places, a, &vec![false; places.defs.len()]).seen;
    (0..places.defs.len() as DefId)
        .filter(|&d| seen[d as usize])
        .collect()
}

/// What [`search`] found.
struct Search {
    /// Whether each definition was reached.
    seen: Vec<bool>,
    /// How many were reached: every one without a chain; with one, those reached when
    /// it was found, its end included.
    reached: u32,
    /// A shortest chain to a definition marked in `is_end`, when one is reached by an
    /// edge.
    chain: Option<Vec<DefId>>,
}

/// The search of [`reach`] from the whole of `a`: breadth-first, neighbours in id order,
/// stopping at the first definition marked in `is_end` reached by an edge. An edge goes
/// from a definition to every definition a name of it is resolved to, except between
/// the parts of a definition written more than once.
fn search(places: &Places, a: &[DefId], is_end: &[bool]) -> Search {
    // Each definition's address without ordinals, as a number, and how many definitions
    // have each.
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    let mut parts: Vec<u32> = Vec::new();
    let address: Vec<usize> = places
        .defs
        .iter()
        .map(|def| {
            let next = numbers.len();
            let n = *numbers
                .entry(without_ordinals(&def.address))
                .or_insert(next);
            if n == parts.len() {
                parts.push(0);
            }
            parts[n] += 1;
            n
        })
        .collect();
    let mut edges: Vec<Vec<DefId>> = vec![Vec::new(); places.defs.len()];
    for name in &places.names {
        if let Settled::Defs(ids) = &name.what {
            let from = address[name.def as usize];
            let taken = |d: DefId| address[d as usize] != from || parts[from] == 1;
            edges[name.def as usize].extend(ids.iter().copied().filter(|&d| taken(d)));
        }
    }
    for to in &mut edges {
        to.sort_unstable();
        to.dedup();
    }
    // Whether each definition was reached, and the one it was reached from, none for
    // `a`'s own.
    let mut seen = vec![false; places.defs.len()];
    let mut from: Vec<Option<DefId>> = vec![None; places.defs.len()];
    let mut queue = VecDeque::new();
    for d in whole(places, a) {
        if !seen[d as usize] {
            seen[d as usize] = true;
            queue.push_back(d);
        }
    }
    let mut reached = queue.len() as u32;
    while let Some(d) = queue.pop_front() {
        for &e in &edges[d as usize] {
            if is_end[e as usize] {
                let mut chain = vec![e, d];
                while let Some(back) = from[chain[chain.len() - 1] as usize] {
                    chain.push(back);
                }
                chain.reverse();
                reached += u32::from(!seen[e as usize]);
                return Search {
                    seen,
                    reached,
                    chain: Some(chain),
                };
            }
            if !seen[e as usize] {
                seen[e as usize] = true;
                from[e as usize] = Some(d);
                reached += 1;
                queue.push_back(e);
            }
        }
    }
    Search {
        seen,
        reached,
        chain: None,
    }
}
