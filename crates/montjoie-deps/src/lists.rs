//! Who uses a definition, from the table of every name alone (design 6.2). Every place
//! that writes the target's name, or a name its file gives it, is in one of three
//! lists: the answer, resolved to the target; elsewhere, resolved to something else;
//! and the remainder, which the engine did not settle.

use std::collections::BTreeMap;

use crate::graph::DefId;
use crate::places::{PlacedName, Places, Settled, TextId};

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

    /// Why a name that is `what` was not settled; none when it was, or when it binds.
    fn of(what: &Settled) -> Option<Why> {
        match what {
            Settled::Binds | Settled::Local | Settled::Outside { .. } => None,
            // The graph never resolves a name to no definition; a table that says so
            // has settled nothing.
            Settled::Defs(ids) if ids.is_empty() => Some(Why::Unresolved),
            Settled::Defs(_) => None,
            Settled::Unresolved => Some(Why::Unresolved),
            Settled::TurnedAway => Some(Why::TurnedAway),
            Settled::NoDefinitionRead => Some(Why::NoDefinitionRead),
            Settled::OnNoName => Some(Why::OnNoName),
            Settled::FileNotCovered => Some(Why::FileNotCovered),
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
    /// The definitions that write a name resolved to the target; sorted, each once.
    pub answer: Vec<DefId>,
    /// For an implied member, the definitions that only write its container's name;
    /// sorted, none of `answer`.
    pub implied: Vec<DefId>,
    /// How many places were resolved to the target.
    pub answer_places: u32,
    /// In the order of [`Places::names`].
    pub remainder: Vec<Unsettled>,
    /// How many places resolved to each other thing: largest first, then a definition
    /// by its address, then `Local`, then `Outside`.
    pub elsewhere: Vec<(Elsewhere, u32)>,
    /// How many of the files not read count.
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

/// `address` with every `#<digits>` removed.
fn without_ordinals(address: &str) -> String {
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

/// The wanted texts of the file `file`, each with the index in `named` of the
/// definition it names: their own names, then, for a top-level one, the other text of
/// every alias pair of the file that holds its name.
fn wanted(places: &Places, named: &[Named], file: usize) -> BTreeMap<TextId, usize> {
    let mut wanted = BTreeMap::new();
    for (i, n) in named.iter().enumerate() {
        wanted.entry(n.own).or_insert(i);
    }
    for (i, n) in named.iter().enumerate() {
        if !n.top_level {
            continue;
        }
        for &(a, b) in &places.files[file].aliases {
            let other = match n.own {
                own if own == a => b,
                own if own == b => a,
                _ => continue,
            };
            wanted.entry(other).or_insert(i);
        }
    }
    wanted
}

/// The places that might refer to `target`: the names of the files `inside` says count,
/// not binding, whose text is wanted in their file, that the narrowing keeps. Indexes
/// into [`Places::names`], in order.
pub fn candidates(places: &Places, target: &[DefId], inside: &dyn Fn(&str) -> bool) -> Vec<u32> {
    let named = named(places, target);
    let mut out = Vec::new();
    // The file of the names last seen, and its wanted texts when it counts.
    let mut file: Option<(u32, Option<BTreeMap<TextId, usize>>)> = None;
    for (i, name) in places.names.iter().enumerate() {
        let f = places.defs[name.def as usize].file;
        if file.as_ref().is_none_or(|(at, _)| *at != f) {
            let counts = inside(&places.files[f as usize].path);
            file = Some((f, counts.then(|| wanted(places, &named, f as usize))));
        }
        let Some((_, Some(texts))) = &file else {
            continue;
        };
        if name.what == Settled::Binds {
            continue;
        }
        let Some(&n) = texts.get(&name.text) else {
            continue;
        };
        if named[n].keeps(places, name) {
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
        let other = match &places.names[n as usize].what {
            Settled::Defs(ids) if holds_target(ids) => {
                answer_places += 1;
                continue;
            }
            Settled::Defs(ids) if !ids.is_empty() => Elsewhere::Def(ids[0]),
            Settled::Local => Elsewhere::Local,
            Settled::Outside { .. } => Elsewhere::Outside,
            what => {
                if let Some(why) = Why::of(what) {
                    remainder.push(Unsettled { name: n, why });
                }
                continue;
            }
        };
        *counts.entry(other).or_default() += 1;
    }
    let mut elsewhere: Vec<(Elsewhere, u32)> = counts.into_iter().collect();
    let rank = |e: &Elsewhere| match *e {
        Elsewhere::Def(d) => (0, places.defs[d as usize].address.as_str(), d),
        Elsewhere::Local => (1, "", 0),
        Elsewhere::Outside => (2, "", 0),
    };
    elsewhere.sort_by(|(a, x), (b, y)| y.cmp(x).then_with(|| rank(a).cmp(&rank(b))));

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
    let files_not_read = places.unread.iter().filter(|path| inside(path)).count() as u32;
    let target_not_covered = target.iter().any(|&d| {
        let file = places.defs[d as usize].file as usize;
        places.files[file].not_covered.is_some()
    });
    Lists {
        answer: answer.into_iter().map(|(d, _)| d).collect(),
        implied: implied.into_iter().map(|(d, _)| d).collect(),
        answer_places,
        complete: remainder.is_empty() && files_not_read == 0 && !target_not_covered,
        remainder,
        elsewhere,
        files_not_read,
        target_not_covered,
    }
}
