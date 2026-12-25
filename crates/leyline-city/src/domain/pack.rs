//! The packing: how big each thing is, and where it goes. Whole numbers only.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::domain::layout::{At, Def, Drawn, Placed, Thing};
use crate::domain::tree::{Node, Stand, directory};

/// The border and the gap of a block and of a lot.
const INNER: u32 = 1;
/// The border and the gap of a district; the root has no border.
const OUTER: u32 = 2;
/// The side of the largest square a building is drawn as.
const MOST: u32 = 12;

/// Rectangles placed in rows.
struct Packed {
    offsets: Vec<(u32, u32)>,
    width: u32,
    height: u32,
}

/// The smallest whole number whose square is at least `n`.
fn ceil_sqrt(n: u64) -> u32 {
    let root = n.isqrt();
    let root = if root * root < n { root + 1 } else { root };
    u32::try_from(root).unwrap_or(u32::MAX)
}

/// The side of a building with nothing drawn inside it: the smallest whole number of 1
/// or more with `16 × side × side ≥ size`, and at most 12.
fn side(size: u32) -> u32 {
    (1..MOST)
        .find(|side| 16 * u64::from(*side) * u64::from(*side) >= u64::from(size))
        .unwrap_or(MOST)
}

/// Places rectangles in the order given: left to right, `gap` apart, in rows no wider
/// than the target unless one rectangle alone is wider.
fn pack(sizes: &[(u32, u32)], gap: u32) -> Packed {
    let widest = sizes.iter().map(|size| size.0).max().unwrap_or(0);
    let area = sizes.iter().fold(0u64, |sum, &(w, h)| {
        let cell = (u64::from(w) + u64::from(gap)) * (u64::from(h) + u64::from(gap));
        sum.saturating_add(cell)
    });
    let target = widest.max(ceil_sqrt(area));
    let mut offsets = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut row, mut width) = (0u32, 0u32, 0u32, 0u32);
    let mut empty = true;
    for &(w, h) in sizes {
        if !empty && x.saturating_add(w) > target {
            y = y.saturating_add(row).saturating_add(gap);
            x = 0;
            row = 0;
        }
        offsets.push((x, y));
        empty = false;
        width = width.max(x.saturating_add(w));
        x = x.saturating_add(w).saturating_add(gap);
        row = row.max(h);
    }
    Packed {
        offsets,
        width,
        height: y.saturating_add(row),
    }
}

/// A rectangle of the size `size` plus a border of `border` on every side.
fn around(inner: (u32, u32), border: u32) -> (u32, u32) {
    let both = border.saturating_mul(2);
    (inner.0.saturating_add(both), inner.1.saturating_add(both))
}

/// The size of a module or a definition that holds nothing drawn.
fn alone(def: &Def) -> (u32, u32) {
    let side = side(def.size);
    if def.parent.is_none() {
        around((side, side), INNER)
    } else {
        (side, side)
    }
}

/// The sizes of the definitions of `B` when only they are placed: every one of them.
struct FirstPass<'a> {
    defs: HashMap<&'a str, &'a Def>,
    held: HashMap<&'a str, Vec<&'a Def>>,
    sizes: HashMap<&'a str, (u32, u32)>,
    active: HashSet<&'a str>,
}

impl<'a> FirstPass<'a> {
    fn new(b: &'a [Def]) -> Self {
        let mut defs = HashMap::new();
        let mut held: HashMap<&str, Vec<&Def>> = HashMap::new();
        for def in b {
            if defs.insert(def.address.as_str(), def).is_none()
                && let Some(parent) = &def.parent
            {
                held.entry(parent.as_str()).or_default().push(def);
            }
        }
        for list in held.values_mut() {
            list.sort_by(|p, q| p.own.cmp(&q.own).then_with(|| p.address.cmp(&q.address)));
        }
        FirstPass {
            defs,
            held,
            sizes: HashMap::new(),
            active: HashSet::new(),
        }
    }

    /// The size of the definition at `address` of `B`, if there is one.
    fn size(&mut self, address: &str) -> Option<(u32, u32)> {
        let def = *self.defs.get(address)?;
        let key = def.address.as_str();
        if let Some(size) = self.sizes.get(key) {
            return Some(*size);
        }
        // A definition that holds itself, through its holders, is a plain one.
        if !self.active.insert(key) {
            return Some(alone(def));
        }
        let members: Vec<&str> = self
            .held
            .get(key)
            .map(|list| list.iter().map(|d| d.address.as_str()).collect())
            .unwrap_or_default();
        let sizes: Vec<(u32, u32)> = members.iter().filter_map(|m| self.size(m)).collect();
        let size = if sizes.is_empty() {
            alone(def)
        } else {
            let packed = pack(&sizes, INNER);
            around((packed.width, packed.height), INNER)
        };
        self.active.remove(key);
        self.sizes.insert(key, size);
        Some(size)
    }
}

/// What lies inside a rectangle: its size, and each thing in it, offset from its inside.
struct Laid<T> {
    size: (u32, u32),
    inside: Vec<(T, u32, u32)>,
}

/// The sizes of every node, by the rules of the building and of the block.
struct Sizer<'a> {
    nodes: &'a [Node<'a>],
    kids: Vec<Vec<usize>>,
    first: FirstPass<'a>,
    laid: Vec<Option<Laid<usize>>>,
}

impl Sizer<'_> {
    fn lay(&mut self, i: usize) -> (u32, u32) {
        if let Some(laid) = &self.laid[i] {
            return laid.size;
        }
        let kids = self.kids[i].clone();
        let sizes: Vec<(u32, u32)> = kids.iter().map(|&k| self.lay(k)).collect();
        let node = &self.nodes[i];
        let packed = pack(&sizes, INNER);
        let mut size = if kids.is_empty() {
            alone(node.def)
        } else {
            around((packed.width, packed.height), INNER)
        };
        // An outline is at least as big as the definition at its `now`; exactly
        // that big when it holds nothing.
        let now = match (&node.drawn, &node.now) {
            (Drawn::Was | Drawn::Carried, Some(now)) => self.first.size(now),
            _ => None,
        };
        if let Some(now) = now {
            size = if kids.is_empty() {
                now
            } else {
                (size.0.max(now.0), size.1.max(now.1))
            };
        }
        let inside = kids
            .iter()
            .zip(&packed.offsets)
            .map(|(&k, &(x, y))| (k, x, y))
            .collect();
        self.laid[i] = Some(Laid { size, inside });
        size
    }
}

/// What stands in a district.
#[derive(Clone)]
enum Child {
    Dir(String),
    Block(usize),
}

/// The order of things in a block, a lot or a district: by name, a present one first.
fn order(nodes: &[Node], list: &mut [usize], name: impl Fn(&Def) -> &str) {
    list.sort_by(|&p, &q| {
        let (p, q) = (&nodes[p], &nodes[q]);
        name(p.def)
            .cmp(name(q.def))
            .then_with(|| (p.drawn != Drawn::Present).cmp(&(q.drawn != Drawn::Present)))
            .then_with(|| p.def.address.cmp(&q.def.address))
    });
}

fn file_name(def: &Def) -> &str {
    def.path.rsplit('/').next().unwrap_or("")
}

fn plus(base: u32, offset: u32, border: u32) -> u32 {
    base.saturating_add(offset).saturating_add(border)
}

/// Where every rectangle goes.
pub(crate) fn place<'a>(b: &'a [Def], nodes: &'a [Node<'a>]) -> Placed {
    let (kids, blocks) = group_nodes(nodes);
    let sizer = size_blocks(b, nodes, kids, &blocks);
    let districts = lay_districts(nodes, &blocks, &sizer);
    let (at, district_at) = absolute_places(nodes, &sizer, &districts);
    placed_things(nodes, &sizer.kids, &at, district_at)
}

/// What the nodes hold, and the nodes that stand in a directory.
type Groups = (Vec<Vec<usize>>, Vec<usize>);

/// The nodes each node holds and the blocks, each list in the order of its things.
fn group_nodes(nodes: &[Node]) -> Groups {
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut blocks: Vec<usize> = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        match &node.stand {
            Stand::In(holder) => kids[*holder].push(i),
            Stand::Dir(_) => blocks.push(i),
        }
    }
    for list in &mut kids {
        order(nodes, list, |def| def.own.as_str());
    }
    order(nodes, &mut blocks, file_name);
    (kids, blocks)
}

/// The sizes of every block and of what it holds, the blocks laid in their order.
fn size_blocks<'a>(
    b: &'a [Def],
    nodes: &'a [Node<'a>],
    kids: Vec<Vec<usize>>,
    blocks: &[usize],
) -> Sizer<'a> {
    let mut sizer = Sizer {
        nodes,
        kids,
        first: FirstPass::new(b),
        laid: (0..nodes.len()).map(|_| None).collect(),
    };
    for &block in blocks {
        sizer.lay(block);
    }
    sizer
}

/// The size of every district, by path, and what stands in it, deepest directory first.
fn lay_districts(nodes: &[Node], blocks: &[usize], sizer: &Sizer) -> HashMap<String, Laid<Child>> {
    // The directories: every one on the path of a block, and the root.
    let mut dirs: BTreeSet<String> = BTreeSet::from([String::new()]);
    let mut files: HashMap<&str, Vec<Child>> = HashMap::new();
    for &block in blocks {
        let mut dir = directory(&nodes[block].def.path);
        files.entry(dir).or_default().push(Child::Block(block));
        while dirs.insert(dir.to_string()) {
            dir = directory(dir);
        }
    }
    let mut districts: HashMap<String, Laid<Child>> = HashMap::new();
    // Deepest first, so that every directory is laid out after those it holds.
    let mut deepest: Vec<&String> = dirs.iter().collect();
    deepest.sort_by_key(|dir| {
        std::cmp::Reverse(dir.matches('/').count() + usize::from(!dir.is_empty()))
    });
    for dir in deepest {
        let mut inside: Vec<Child> = dirs
            .iter()
            .filter(|other| !other.is_empty() && directory(other) == dir.as_str())
            .map(|other| Child::Dir(other.clone()))
            .collect();
        inside.extend(files.get(dir.as_str()).cloned().unwrap_or_default());
        let sizes: Vec<(u32, u32)> = inside
            .iter()
            .map(|child| match child {
                Child::Dir(name) => districts[name].size,
                Child::Block(i) => sizer.laid[*i].as_ref().map_or((0, 0), |l| l.size),
            })
            .collect();
        let packed = pack(&sizes, OUTER);
        let border = if dir.is_empty() { 0 } else { OUTER };
        let items = inside
            .into_iter()
            .zip(&packed.offsets)
            .map(|(child, &(x, y))| (child, x, y))
            .collect();
        districts.insert(
            dir.clone(),
            Laid {
                size: around((packed.width, packed.height), border),
                inside: items,
            },
        );
    }
    districts
}

/// Absolute places, from the root down: the rectangle of every node and of every district.
fn absolute_places(
    nodes: &[Node],
    sizer: &Sizer,
    districts: &HashMap<String, Laid<Child>>,
) -> (Vec<At>, BTreeMap<String, At>) {
    let mut at: Vec<At> = vec![[0; 4]; nodes.len()];
    let mut district_at: BTreeMap<String, At> = BTreeMap::new();
    let mut pending: Vec<(Child, u32, u32)> = vec![(Child::Dir(String::new()), 0, 0)];
    while let Some((child, x, y)) = pending.pop() {
        match child {
            Child::Dir(name) => {
                let laid = &districts[&name];
                district_at.insert(name.clone(), [x, y, laid.size.0, laid.size.1]);
                let border = if name.is_empty() { 0 } else { OUTER };
                for (inner, dx, dy) in &laid.inside {
                    pending.push((inner.clone(), plus(x, *dx, border), plus(y, *dy, border)));
                }
            }
            Child::Block(i) => {
                if let Some(laid) = &sizer.laid[i] {
                    at[i] = [x, y, laid.size.0, laid.size.1];
                    for &(k, dx, dy) in &laid.inside {
                        pending.push((Child::Block(k), plus(x, dx, INNER), plus(y, dy, INNER)));
                    }
                }
            }
        }
    }
    (at, district_at)
}

/// The things placed: modules and the rest, each by address with a present one first.
fn placed_things(
    nodes: &[Node],
    kids: &[Vec<usize>],
    at: &[At],
    district_at: BTreeMap<String, At>,
) -> Placed {
    let thing = |i: usize| {
        let node = &nodes[i];
        Thing {
            address: node.def.address.clone(),
            drawn: node.drawn,
            now: node.now.clone(),
            at: at[i],
            lot: node.def.parent.is_some() && !kids[i].is_empty(),
            change: node.change.clone(),
            kind: node.def.kind.clone(),
            shape: node.def.shape.clone(),
        }
    };
    let (mut modules, mut others): (Vec<usize>, Vec<usize>) =
        (0..nodes.len()).partition(|&i| nodes[i].def.parent.is_none());
    let key = |&i: &usize| {
        (
            nodes[i].def.address.clone(),
            nodes[i].drawn != Drawn::Present,
            i,
        )
    };
    modules.sort_by_key(key);
    others.sort_by_key(key);
    let size = district_at
        .get("")
        .map_or([0, 0], |root| [root[2], root[3]]);
    Placed {
        size,
        districts: district_at.into_iter().collect(),
        blocks: modules.into_iter().map(thing).collect(),
        buildings: others.into_iter().map(thing).collect(),
    }
}
