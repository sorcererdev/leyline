//! Which things are drawn, and what holds what. No sizes and no places: those are `pack`'s.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::domain::layout::{Def, Drawn, Input};

/// What a thing stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stand {
    /// A module stands in the directory of its path.
    Dir(String),
    /// Anything else stands in another node, by its index in the list.
    In(usize),
}

/// One thing drawn.
pub(crate) struct Node<'a> {
    /// The definition it is drawn from: `B`'s for a present thing, `A`'s for the others.
    pub def: &'a Def,
    pub drawn: Drawn,
    pub now: Option<String>,
    pub change: Option<String>,
    pub stand: Stand,
}

/// Where a thing stands, before the nodes have their indexes.
enum Hold<'a> {
    Dir(String),
    Present(&'a str),
    Outline(usize),
}

/// A thing drawn as an outline, at its place at `A`.
struct Outline<'a> {
    def: &'a Def,
    drawn: Drawn,
    now: Option<String>,
    change: Option<String>,
    hold: Option<Hold<'a>>,
}

type Index<'a> = HashMap<&'a str, &'a Def>;

fn index(defs: &[Def]) -> Index<'_> {
    let mut map = HashMap::new();
    for def in defs {
        map.entry(def.address.as_str()).or_insert(def);
    }
    map
}

/// The addresses from `address` up to its module, or `None` when the definition is not
/// in the index or its holders do not end in a module.
fn chain<'a>(index: &Index<'a>, address: &str) -> Option<Vec<&'a str>> {
    let mut up = Vec::new();
    let mut at = *index.get(address)?;
    loop {
        up.push(at.address.as_str());
        if up.len() > index.len() {
            return None;
        }
        match &at.parent {
            None => return Some(up),
            Some(parent) => at = *index.get(parent.as_str())?,
        }
    }
}

/// The directory of a path; empty for a file at the root.
pub(crate) fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Whether a file is `within` or under it.
pub(crate) fn kept(within: Option<&str>, path: &str) -> bool {
    let Some(within) = within else { return true };
    let within = within.trim_end_matches('/');
    within.is_empty()
        || path == within
        || path
            .strip_prefix(within)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// What the items and the pairs of `carried` say about addresses.
struct Facts<'a> {
    a: Index<'a>,
    b: Index<'a>,
    removes: HashSet<&'a str>,
    adds: HashSet<&'a str>,
    sides: HashSet<&'a str>,
    carried: HashMap<&'a str, &'a str>,
}

impl<'a> Facts<'a> {
    fn new(input: &'a Input) -> Self {
        let mut removes = HashSet::new();
        let mut adds = HashSet::new();
        for item in &input.items {
            if item.change == "removed" {
                removes.insert(item.address.as_str());
            } else if item.change == "added" || arrives(item) {
                adds.insert(item.address.as_str());
            }
        }
        let mut sides = HashSet::new();
        let mut carried = HashMap::new();
        for (was, now) in &input.carried {
            sides.insert(was.as_str());
            sides.insert(now.as_str());
            carried.entry(was.as_str()).or_insert(now.as_str());
        }
        Facts {
            a: index(&input.a),
            b: index(&input.b),
            removes,
            adds,
            sides,
            carried,
        }
    }

    /// Rule 1: a definition of `A` that is still at its address at `B`.
    fn continued(&self, address: &str) -> bool {
        self.a.contains_key(address)
            && self.b.contains_key(address)
            && !self.removes.contains(address)
            && !self.adds.contains(address)
            && !self.sides.contains(address)
    }

    /// The address at `B` of a definition of `A`, if it has one.
    fn now(&self, address: &str) -> Option<String> {
        if self.continued(address) {
            Some(address.to_string())
        } else {
            self.carried.get(address).map(|now| (*now).to_string())
        }
    }
}

/// An item whose definition came from another address: it adds its address.
fn arrives(item: &crate::domain::layout::Item) -> bool {
    item.from
        .as_deref()
        .is_some_and(|from| from != item.address)
}

/// Rule 4: the definition at `A` went with its container, so it is not drawn as a place.
fn went_with_container(facts: &Facts, was: &Def, address: &str) -> bool {
    let (Some(holder), Some(now)) = (&was.parent, facts.b.get(address)) else {
        return false;
    };
    let Some(held_now) = &now.parent else {
        return false;
    };
    facts.now(holder).as_deref() == Some(held_now.as_str()) && was.own == now.own
}

/// Draws `address` of `B` present, with every definition that holds it.
fn keep<'a>(facts: &Facts<'a>, address: &str, present: &mut BTreeSet<&'a str>) {
    present.extend(chain(&facts.b, address).unwrap_or_default());
}

/// The things drawn, present ones first (by address) and then the outlines.
pub(crate) fn tree(input: &Input) -> Vec<Node<'_>> {
    let facts = Facts::new(input);
    let mut present = present_addresses(input, &facts);
    let (mut outlines, mut by_address) = outlines_asked(input, &facts);
    hold_outlines(&facts, &mut outlines, &mut by_address, &mut present);
    nodes_of(input, &facts, &present, outlines)
}

/// Rule 2: the addresses drawn present, the definitions of `B` in the file kept and the
/// items, each with every definition that holds it.
fn present_addresses<'a>(input: &'a Input, facts: &Facts<'a>) -> BTreeSet<&'a str> {
    let mut present: BTreeSet<&str> = BTreeSet::new();
    // Rule 2.
    for def in &input.b {
        if kept(input.within.as_deref(), &def.path) {
            keep(facts, &def.address, &mut present);
        }
    }
    for item in &input.items {
        keep(facts, &item.address, &mut present);
    }
    present
}

/// The outlines, and where each is in the list by the address it stands for.
type Outlines<'a> = (Vec<Outline<'a>>, HashMap<&'a str, usize>);

/// Rules 3 and 4: the outlines the items ask for, the removed ones first and then those
/// of the definitions that arrived from another address.
fn outlines_asked<'a>(input: &'a Input, facts: &Facts<'a>) -> Outlines<'a> {
    let mut outlines: Vec<Outline> = Vec::new();
    let mut by_address: HashMap<&str, usize> = HashMap::new();
    for item in input.items.iter().filter(|item| item.change == "removed") {
        let address = item.address.as_str();
        if let Some(def) = facts.a.get(address)
            && chain(&facts.a, address).is_some()
            && !by_address.contains_key(address)
        {
            by_address.insert(address, outlines.len());
            outlines.push(Outline {
                def,
                drawn: Drawn::Removed,
                now: None,
                change: Some(item.change.clone()),
                hold: None,
            });
        }
    }
    for item in input.items.iter().filter(|item| arrives(item)) {
        let Some(from) = item.from.as_deref() else {
            continue;
        };
        if let Some(def) = facts.a.get(from)
            && chain(&facts.a, from).is_some()
            && !by_address.contains_key(from)
            && !went_with_container(facts, def, &item.address)
        {
            by_address.insert(from, outlines.len());
            outlines.push(Outline {
                def,
                drawn: Drawn::Was,
                now: Some(item.address.clone()),
                change: None,
                hold: None,
            });
        }
    }
    (outlines, by_address)
}

/// Rule 5: what each outline stands in; a holder that is neither continued nor an
/// outline becomes a `Carried` outline, and is asked in its turn.
fn hold_outlines<'a>(
    facts: &Facts<'a>,
    outlines: &mut Vec<Outline<'a>>,
    by_address: &mut HashMap<&'a str, usize>,
    present: &mut BTreeSet<&'a str>,
) {
    let mut next = 0;
    while next < outlines.len() {
        let def = outlines[next].def;
        let hold = match def.parent.as_deref() {
            None => Hold::Dir(directory(&def.path).to_string()),
            Some(holder) if facts.continued(holder) && chain(&facts.b, holder).is_some() => {
                keep(facts, holder, present);
                Hold::Present(holder)
            }
            Some(holder) => match by_address.get(holder) {
                Some(&at) => Hold::Outline(at),
                None => {
                    // Every outline has a chain of holders at `A` up to its module, so
                    // the holder is there; the directory is only a total fallback.
                    let Some(held) = facts.a.get(holder) else {
                        outlines[next].hold = Some(Hold::Dir(directory(&def.path).to_string()));
                        next += 1;
                        continue;
                    };
                    by_address.insert(holder, outlines.len());
                    outlines.push(Outline {
                        def: held,
                        drawn: Drawn::Carried,
                        now: facts.now(holder),
                        change: None,
                        hold: None,
                    });
                    Hold::Outline(outlines.len() - 1)
                }
            },
        };
        outlines[next].hold = Some(hold);
        next += 1;
    }
}

/// The nodes: the present ones by address, then the outlines in their order.
fn nodes_of<'a>(
    input: &'a Input,
    facts: &Facts<'a>,
    present: &BTreeSet<&'a str>,
    outlines: Vec<Outline<'a>>,
) -> Vec<Node<'a>> {
    let ids: HashMap<&str, usize> = present
        .iter()
        .enumerate()
        .map(|(id, address)| (*address, id))
        .collect();
    // Rule 7: the first item at each address that is not a removal.
    let mut changes: HashMap<&str, &str> = HashMap::new();
    for item in input.items.iter().filter(|item| item.change != "removed") {
        changes
            .entry(item.address.as_str())
            .or_insert(item.change.as_str());
    }
    let mut nodes = Vec::new();
    for address in present {
        let def = facts.b[address];
        let stand = match def.parent.as_deref() {
            None => Stand::Dir(directory(&def.path).to_string()),
            Some(parent) => Stand::In(ids[parent]),
        };
        let change = changes.get(address).map(|change| change.to_string());
        nodes.push(Node {
            def,
            drawn: Drawn::Present,
            now: None,
            change,
            stand,
        });
    }
    let base = nodes.len();
    for outline in outlines {
        let stand = match outline.hold {
            Some(Hold::Dir(dir)) => Stand::Dir(dir),
            Some(Hold::Present(address)) => Stand::In(ids[address]),
            Some(Hold::Outline(at)) => Stand::In(base + at),
            None => Stand::Dir(directory(&outline.def.path).to_string()),
        };
        nodes.push(Node {
            def: outline.def,
            drawn: outline.drawn,
            now: outline.now,
            change: outline.change,
            stand,
        });
    }
    nodes
}
