//! Generated merge histories: many small random histories, each indexed in several
//! orders and checked at every commit for the four invariants of lineages:
//!
//! 1. one address: no lineage is on two definitions at one commit;
//! 2. no loss: a lineage a parent holds is held at the commit or has a `deleted` among
//!    its events seen from the commit;
//! 3. no false death: a lineage `deleted` at a commit is not held at that commit;
//! 4. order independence: `lineages_at` and `events_at` answer the same for every commit
//!    however the tips were indexed.
//!
//! And at every merge, for every container it holds, that the merge's own order is
//! recorded (`common::merge_orders_are_recorded`): a `reordered` is there when the
//! members' order differs from some parent's and no parent has it whole. Some merges
//! put a file together by hand from every parent that has it, in an order no strategy
//! of git would give, so that this is asked of merges of two, three and four parents.
//!
//! And, between pairs of commits of each history (every tip against the first commit,
//! and a few pairs the seed picks), the two properties of the semantic diff
//! (`common::diff_is_complete`): a definition whose address or own name differs between
//! the two ends is in some list, and an entry whose pairing rests on a guess carries a
//! score.
//!
//! A history is data (each commit's parents and whole tree), written with
//! `git fast-import`. The generator is seeded: the same seeds give the same histories
//! on every run. A failing history is shrunk and printed as a script, to become a named
//! test in `lineage.rs`; an error the engine returns is such a failure, printed with
//! its seed. `GENERATED_SEEDS=from..to` sweeps other seeds.
//!
//! The sweep of the normal suite is sized by work (the first seeds whose histories
//! hold [`QUICK_COMMITS`] commits) and runs in this process, so how long it takes does
//! not depend on how many cores the machine has. The larger sweep is ignored; it starts
//! from seed 0, so it covers those histories too, and runs as one process per core.
//!
//! What the generator never produces, so that no sweep says anything about it:
//! two definitions of one name in a file (`f` and `f#2`); a method that moves from
//! one class to another, or is renamed (a class's methods are fixed by its body);
//! files in subdirectories; a language other than Python; a merge that names the same
//! parent twice; and a definition that refers to another in any way but a call by
//! name that nothing checks (`Body::Calls`; the plain rename leaves such calls as
//! they are, the rename with users renames them). The members whose order a merge changes are the
//! definitions of a file (its module is their container), never a class's methods.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::process::{Command, Stdio};

use sorcerer_leyline_history::{CommitId, Options, Repo, events_at};
use sorcerer_leyline_store::{Event, EventKind, LineageId, LineageStore, SqliteStore};
use sorcerer_leyline_testkit::{Snapshot, TestRepo};

use common::{
    Holder, Seen, diff_is_complete, indexed, merge_orders_are_recorded, no_false_death, no_loss,
    observe, one_address,
};

/// xorshift64*, seeded through splitmix64 so that neighbouring seeds differ.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

const PATHS: [&str; 5] = ["a.py", "b.py", "c.py", "d.py", "e.py"];
const NAMES: [&str; 7] = ["f", "g", "h", "k", "m", "p", "z"];

/// The code of a definition: a kind (its structure) and a variant (one literal in it).
/// Two variants of a kind are an edit of one another; two kinds are different code.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Body {
    /// One `return`: too small for the matcher to follow by content.
    Tiny(u8),
    /// Three lines.
    Three(u8, u8),
    /// A loop.
    Loop(u8, u8),
    /// A class with methods, so that some definitions have members.
    Class(u8, u8),
    /// A body of eight or nine lines, of which a rewrite into the other kind keeps about
    /// two fifths (a score of about 0.4): above the last pass's floor, but too little
    /// alike for the similarity pass.
    Long(u8, u8),
    /// A function that calls the function of another name (one of [`NAMES`], defined
    /// or not), so that a rename can be followed by its users.
    Calls(&'static str, u8),
}

impl Body {
    fn random(rng: &mut Rng) -> Body {
        let variant = 1 + rng.below(4) as u8;
        match rng.below(20) {
            0..3 => Body::Tiny(variant),
            3..6 => Body::Three(rng.below(3) as u8, variant),
            6..8 => Body::Loop(rng.below(2) as u8, variant),
            8..10 => Body::Class(rng.below(2) as u8, variant),
            10..14 => Body::Long(rng.below(2) as u8, variant),
            _ => Body::Calls(rng.pick(&NAMES), variant),
        }
    }

    /// What makes two bodies different code: the structure, not the literal in it.
    fn structure(self) -> (u8, u8) {
        match self {
            Body::Tiny(_) => (0, 0),
            Body::Three(kind, _) => (1, kind),
            Body::Loop(kind, _) => (2, kind),
            Body::Class(kind, _) => (3, kind),
            Body::Long(kind, _) => (5, kind),
            Body::Calls(..) => (4, 0),
        }
    }

    /// A body of another structure, that calls nothing: a rewrite.
    fn rewritten(self, rng: &mut Rng) -> Body {
        // Mostly a long body becomes the other long one, which is a rewrite
        // that keeps something: scored, and under the similarity threshold.
        if let Body::Long(kind, v) = self
            && rng.chance(80)
        {
            return Body::Long(1 - kind, v);
        }
        loop {
            let new = Body::random(rng);
            if new.structure() != self.structure() && !matches!(new, Body::Calls(..)) {
                return new;
            }
        }
    }

    /// Another body: mostly another variant of the same kind, sometimes anything else.
    fn edited(self, rng: &mut Rng) -> Body {
        loop {
            let variant = 1 + rng.below(4) as u8;
            let new = if rng.chance(35) {
                Body::random(rng)
            } else {
                match self {
                    Body::Tiny(_) => Body::Tiny(variant),
                    Body::Three(kind, _) => Body::Three(kind, variant),
                    Body::Loop(kind, _) => Body::Loop(kind, variant),
                    Body::Class(kind, _) => Body::Class(kind, variant),
                    Body::Long(kind, _) => Body::Long(kind, variant),
                    Body::Calls(name, _) => Body::Calls(name, variant),
                }
            };
            if new != self {
                return new;
            }
        }
    }

    /// The definition called `name` with this body.
    fn source(self, name: &str) -> String {
        let function = |body: String| format!("def {name}():\n{body}");
        match self {
            Body::Tiny(v) => function(format!("    return {v}\n")),
            Body::Three(0, v) => function(format!("    x = {v}\n    y = x * 7\n    return y\n")),
            Body::Three(1, v) => function(format!(
                "    items = [{v}]\n    items.append(items[0])\n    return len(items)\n"
            )),
            Body::Three(_, v) => function(format!(
                "    text = str({v})\n    twice = text + text\n    return twice.upper()\n"
            )),
            Body::Loop(0, v) => function(format!(
                "    total = 0\n    for i in range({v}):\n        total += i * 2\n    return total\n"
            )),
            Body::Loop(_, v) => function(format!(
                "    seen = set()\n    while len(seen) < {v}:\n        seen.add(len(seen))\n    return sorted(seen)\n"
            )),
            Body::Long(0, v) => format!(
                "def {name}(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(\"select * from \" + table)\n    rows = cursor.fetchall()\n    cursor.close()\n    if limit:\n        rows = rows[:{v}]\n    return rows\n"
            ),
            Body::Long(_, v) => format!(
                "def {name}(conn, table, limit):\n    cursor = conn.cursor()\n    cursor.execute(table)\n    rows = []\n    for line in cursor:\n        if line:\n            rows.append(line.split(\",\"))\n    if limit:\n        rows = rows[:{v}]\n    return rows\n"
            ),
            Body::Class(0, v) => format!(
                "class {name}:\n    def run(self):\n        return {v}\n\n    def stop(self):\n        return 0\n"
            ),
            Body::Class(_, v) => format!(
                "class {name}:\n    def check(self, n):\n        over = n > {v}\n        return over\n"
            ),
            Body::Calls(callee, v) => {
                function(format!("    extra = {v}\n    return {callee}() + extra\n"))
            }
        }
    }
}

/// A top-level definition: a function, or a class with its methods.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Func {
    name: &'static str,
    body: Body,
}

/// A file's definitions in source order; names are unique within a file.
type File = Vec<Func>;
type Tree = BTreeMap<&'static str, File>;

fn source(file: &File) -> String {
    let defs: Vec<String> = file.iter().map(|f| f.body.source(f.name)).collect();
    defs.join("\n\n")
}

#[derive(Clone)]
struct Commit {
    parents: Vec<usize>,
    tree: Tree,
    /// What the generator did, for the printed script.
    what: String,
}

#[derive(Clone)]
struct History {
    commits: Vec<Commit>,
    /// The branch heads, in branch order: every commit is one of them or an ancestor.
    tips: Vec<usize>,
}

/// Each commit's ancestors, itself included.
fn ancestors(commits: &[Commit]) -> Vec<BTreeSet<usize>> {
    let mut all: Vec<BTreeSet<usize>> = Vec::with_capacity(commits.len());
    for (n, c) in commits.iter().enumerate() {
        let mut mine = BTreeSet::from([n]);
        for p in &c.parents {
            mine.extend(all[*p].iter().copied());
        }
        all.push(mine);
    }
    all
}

/// Whether `git merge --no-ff` could have made every merge: its parents are distinct,
/// and none but the first is an ancestor of another.
fn mergeable(commits: &[Commit]) -> bool {
    let anc = ancestors(commits);
    commits.iter().all(|c| {
        c.parents.iter().enumerate().all(|(i, p)| {
            c.parents
                .iter()
                .enumerate()
                .all(|(j, q)| i == j || (p != q && (i == 0 || !anc[*q].contains(p))))
        })
    })
}

/// How many best common ancestors two commits have: two or more is a criss-cross.
fn merge_bases(anc: &[BTreeSet<usize>], a: usize, b: usize) -> usize {
    let common: Vec<usize> = anc[a].intersection(&anc[b]).copied().collect();
    common
        .iter()
        .filter(|c| !common.iter().any(|d| d != *c && anc[*d].contains(c)))
        .count()
}

/// What a sweep generated and what the index recorded for it, counted by these names,
/// to show the sweep is not vacuous.
const COUNTED: [&str; 35] = [
    "histories",
    "commits",
    "roots",
    // Steps, on a branch or (some, see below) at a merge.
    "edits",
    "renames",
    // A function renamed and rewritten, its users renamed with it, in one commit.
    "renames with users",
    "function moves",
    "function deletions",
    "function additions",
    "file moves",
    "file deletions",
    "file additions",
    // A file added with content some commit already had at that path.
    "the same file again",
    "merges",
    "octopus merges",
    // Merges of two commits that have more than one merge base.
    "criss-cross merges",
    "merges of merges",
    "merges equal to the first parent",
    "merges equal to another parent",
    // Files a merge resolved, where its parents differed.
    "files kept as the first parent",
    "files taken whole from another parent",
    "files mixed",
    // Files put together from every parent that has them, in an order of the merge's
    // own; and of those, the ones that draw on three parents or more.
    "files rearranged",
    "files rearranged from three parents or more",
    "files dropped",
    "definitions rewritten at a merge",
    "definitions added at a merge",
    // A step as on a branch (an edit, a rename, a move, ...), made by the merge.
    "steps taken at a merge",
    // Events the index recorded at merge commits.
    "created at a merge",
    "created as a copy at a merge",
    "deleted at a merge",
    "reordered at a merge",
    "other events at a merge",
    // Pairs of commits whose semantic diff was checked.
    "diffs checked",
    // Stored links with a guess under 0.5, which only the last pass makes (pass 3
    // links at 0.55 or more, containers at 0.5 or more): a rewritten long body, which
    // the last pass scores. A body too small to score is never linked by it.
    "low guesses",
];

struct Shape([u32; COUNTED.len()]);

impl Default for Shape {
    fn default() -> Shape {
        Shape([0; COUNTED.len()])
    }
}

impl Shape {
    fn count(&mut self, name: &str) -> &mut u32 {
        let i = COUNTED.iter().position(|n| *n == name);
        &mut self.0[i.unwrap_or_else(|| panic!("nothing is counted as {name}"))]
    }

    fn get(&self, name: &str) -> u32 {
        let i = COUNTED.iter().position(|n| *n == name);
        self.0[i.unwrap_or_else(|| panic!("nothing is counted as {name}"))]
    }

    fn add(&mut self, other: &Shape) {
        for (mine, theirs) in self.0.iter_mut().zip(other.0) {
            *mine += theirs;
        }
    }
}

struct Generator {
    rng: Rng,
    commits: Vec<Commit>,
    anc: Vec<BTreeSet<usize>>,
    /// Every function and every file any commit has had, to add again.
    functions: BTreeSet<Func>,
    files: BTreeSet<(&'static str, File)>,
    shape: Shape,
}

impl Generator {
    fn commit(&mut self, parents: Vec<usize>, tree: Tree, what: String) -> usize {
        for (path, file) in &tree {
            self.functions.extend(file.iter().copied());
            self.files.insert((path, file.clone()));
        }
        let n = self.commits.len();
        let mut mine = BTreeSet::from([n]);
        for p in &parents {
            mine.extend(self.anc[*p].iter().copied());
        }
        self.anc.push(mine);
        self.commits.push(Commit {
            parents,
            tree,
            what,
        });
        n
    }

    fn random_file(&mut self) -> File {
        let mut file = File::new();
        for _ in 0..1 + self.rng.below(3) {
            if let Some(name) = self.free_name(&file) {
                file.push(Func {
                    name,
                    body: Body::random(&mut self.rng),
                });
            }
        }
        file
    }

    /// A name from the pool that `file` does not have.
    fn free_name(&mut self, file: &File) -> Option<&'static str> {
        let free: Vec<&'static str> = NAMES
            .iter()
            .copied()
            .filter(|n| file.iter().all(|f| f.name != *n))
            .collect();
        (!free.is_empty()).then(|| self.rng.pick(&free))
    }

    /// A function to add to `file`: new, or with the name or the body (or both) of one
    /// some commit has had.
    fn new_function(&mut self, file: &File) -> Option<Func> {
        let seen: Vec<Func> = self.functions.iter().copied().collect();
        let fresh = Func {
            name: self.free_name(file)?,
            body: Body::random(&mut self.rng),
        };
        if seen.is_empty() {
            return Some(fresh);
        }
        let old = self.rng.pick(&seen);
        let new = match self.rng.below(10) {
            0..4 => fresh,
            4..6 => Func {
                name: old.name,
                body: fresh.body,
            },
            6..8 => Func {
                name: fresh.name,
                body: old.body,
            },
            _ => old,
        };
        file.iter().all(|f| f.name != new.name).then_some(new)
    }

    /// A function somewhere in the tree, as (path, index).
    fn some_function(&mut self, tree: &Tree) -> Option<(&'static str, usize)> {
        let all: Vec<(&'static str, usize)> = tree
            .iter()
            .flat_map(|(path, file)| (0..file.len()).map(|i| (*path, i)))
            .collect();
        (!all.is_empty()).then(|| self.rng.pick(&all))
    }

    /// A path for a function to go to: mostly a file the tree has, sometimes a new one.
    fn some_target(&mut self, tree: &Tree, not: Option<&str>) -> Option<&'static str> {
        let (there, absent): (Vec<&'static str>, Vec<&'static str>) = PATHS
            .iter()
            .copied()
            .filter(|p| Some(*p) != not)
            .partition(|p| tree.contains_key(p));
        if !there.is_empty() && (absent.is_empty() || self.rng.chance(75)) {
            Some(self.rng.pick(&there))
        } else if !absent.is_empty() {
            Some(self.rng.pick(&absent))
        } else {
            None
        }
    }

    /// One step on a branch; `None` when the step chosen does not apply to this tree.
    fn step(&mut self, tree: &mut Tree) -> Option<String> {
        match self.rng.below(100) {
            0..16 => self.step_edit(tree),
            16..30 => self.step_rewrite_and_rename(tree),
            30..36 => self.step_rename(tree),
            36..54 => self.step_move_function(tree),
            54..64 => self.step_delete_function(tree),
            64..78 => self.step_add_function(tree),
            78..86 => self.step_move_file(tree),
            86..91 => self.step_delete_file(tree),
            _ => self.step_add_file(tree),
        }
    }

    /// Changes the body of one function and keeps its name.
    fn step_edit(&mut self, tree: &mut Tree) -> Option<String> {
        let (path, i) = self.some_function(tree)?;
        let f = &mut tree.get_mut(path)?[i];
        f.body = f.body.edited(&mut self.rng);
        *self.shape.count("edits") += 1;
        Some(format!("edit {path}:{}", f.name))
    }

    /// Gives a function that others call a new name and a new body, and updates its callers.
    fn step_rewrite_and_rename(&mut self, tree: &mut Tree) -> Option<String> {
        // A function gets another name and another structure, and every
        // definition that calls it calls the new name: only a name nothing
        // in the tree has, and a name no other definition has, so that the
        // old name is gone and the new one is new.
        let all = || tree.values().flatten();
        // The functions some other definition calls, whose name is theirs alone.
        let called: Vec<(&'static str, usize)> = tree
            .iter()
            .flat_map(|(path, file)| (0..file.len()).map(|i| (*path, i)))
            .filter(|(path, i)| {
                let f = tree[path][*i];
                !matches!(f.body, Body::Calls(..))
                    && all().filter(|g| g.name == f.name).count() == 1
                    && all().any(|g| matches!(g.body, Body::Calls(c, _) if c == f.name))
            })
            .collect();
        if called.is_empty() {
            return None;
        }
        // Often one with a long body, which the last pass can score.
        let long: Vec<(&'static str, usize)> = called
            .iter()
            .copied()
            .filter(|(path, i)| matches!(tree[path][*i].body, Body::Long(..)))
            .collect();
        let (path, i) = if !long.is_empty() && self.rng.chance(85) {
            self.rng.pick(&long)
        } else {
            self.rng.pick(&called)
        };
        let old = tree[path][i];
        let free: Vec<&'static str> = NAMES
            .iter()
            .copied()
            .filter(|n| all().all(|f| f.name != *n))
            .collect();
        if free.is_empty() {
            return None;
        }
        let name = self.rng.pick(&free);
        for file in tree.values_mut() {
            for f in file.iter_mut() {
                if let Body::Calls(c, v) = f.body
                    && c == old.name
                {
                    f.body = Body::Calls(name, v);
                }
            }
        }
        let f = &mut tree.get_mut(path)?[i];
        f.name = name;
        f.body = old.body.rewritten(&mut self.rng);
        *self.shape.count("renames with users") += 1;
        Some(format!("rewrite and rename {path}:{} to {name}", old.name))
    }

    /// Gives one function a new name that nothing else in its file has.
    fn step_rename(&mut self, tree: &mut Tree) -> Option<String> {
        let (path, i) = self.some_function(tree)?;
        let name = self.free_name(&tree[path])?;
        let f = &mut tree.get_mut(path)?[i];
        let old = std::mem::replace(&mut f.name, name);
        *self.shape.count("renames") += 1;
        Some(format!("rename {path}:{old} to {name}"))
    }

    /// Moves one function to another file, which may be new, replacing a function of its name there.
    fn step_move_function(&mut self, tree: &mut Tree) -> Option<String> {
        let (path, i) = self.some_function(tree)?;
        let to = self.some_target(tree, Some(path))?;
        let f = tree[path][i];
        let taken = tree
            .get(to)
            .and_then(|t| t.iter().position(|g| g.name == f.name));
        // When the name is taken there, half the time the function replaces it.
        if taken.is_some() && self.rng.chance(50) {
            return None;
        }
        let target = tree.entry(to).or_default();
        if let Some(j) = taken {
            target.remove(j);
        }
        let at = self.rng.below(target.len() + 1);
        target.insert(at, f);
        self.remove_function(tree, path, i);
        *self.shape.count("function moves") += 1;
        Some(format!("move {path}:{} to {to}", f.name))
    }

    /// Deletes one function; a file left empty may go too.
    fn step_delete_function(&mut self, tree: &mut Tree) -> Option<String> {
        let (path, i) = self.some_function(tree)?;
        let name = tree[path][i].name;
        self.remove_function(tree, path, i);
        *self.shape.count("function deletions") += 1;
        Some(format!("delete {path}:{name}"))
    }

    /// Adds a new function at the end of a file, which may be new.
    fn step_add_function(&mut self, tree: &mut Tree) -> Option<String> {
        let path = self.some_target(tree, None)?;
        let f = self.new_function(tree.get(path).unwrap_or(&File::new()))?;
        tree.entry(path).or_default().push(f);
        *self.shape.count("function additions") += 1;
        Some(format!("add {path}:{}", f.name))
    }

    /// Moves a whole file to a free path, or over another file.
    fn step_move_file(&mut self, tree: &mut Tree) -> Option<String> {
        let paths: Vec<&'static str> = tree.keys().copied().collect();
        if paths.is_empty() {
            return None;
        }
        let from = self.rng.pick(&paths);
        let free: Vec<&'static str> = PATHS
            .iter()
            .copied()
            .filter(|p| !tree.contains_key(p))
            .collect();
        // Mostly to a free path; sometimes over another file.
        let to = if !free.is_empty() && (paths.len() == 1 || self.rng.chance(85)) {
            self.rng.pick(&free)
        } else {
            let others: Vec<&'static str> = paths.iter().copied().filter(|p| *p != from).collect();
            if others.is_empty() {
                return None;
            }
            self.rng.pick(&others)
        };
        let file = tree.remove(from)?;
        tree.insert(to, file);
        *self.shape.count("file moves") += 1;
        Some(format!("move {from} to {to}"))
    }

    /// Deletes a whole file, if the tree has more than one.
    fn step_delete_file(&mut self, tree: &mut Tree) -> Option<String> {
        let paths: Vec<&'static str> = tree.keys().copied().collect();
        if paths.len() < 2 {
            return None;
        }
        let path = self.rng.pick(&paths);
        tree.remove(path);
        *self.shape.count("file deletions") += 1;
        Some(format!("delete {path}"))
    }

    /// Adds a file at a free path, often one that a commit had there before.
    fn step_add_file(&mut self, tree: &mut Tree) -> Option<String> {
        let free: Vec<&'static str> = PATHS
            .iter()
            .copied()
            .filter(|p| !tree.contains_key(p))
            .collect();
        if free.is_empty() {
            return None;
        }
        let path = self.rng.pick(&free);
        // Often what some commit already had there, so that two branches add
        // the same file, or a deleted file comes back.
        let before: Vec<File> = self
            .files
            .iter()
            .filter(|(p, _)| *p == path)
            .map(|(_, f)| f.clone())
            .collect();
        let file = if !before.is_empty() && self.rng.chance(65) {
            *self.shape.count("the same file again") += 1;
            before[self.rng.below(before.len())].clone()
        } else {
            self.random_file()
        };
        tree.insert(path, file);
        *self.shape.count("file additions") += 1;
        Some(format!("add {path}"))
    }

    /// Removes a function; a file left empty goes too, half the time.
    fn remove_function(&mut self, tree: &mut Tree, path: &'static str, i: usize) {
        let file = tree.get_mut(path).expect("the file is there");
        file.remove(i);
        if file.is_empty() && self.rng.chance(50) {
            tree.remove(path);
        }
    }

    /// A commit of one or two steps on top of `head`; `head` itself when no step the
    /// generator tried changed the tree.
    fn step_commit(&mut self, head: usize) -> usize {
        for _ in 0..8 {
            let mut tree = self.commits[head].tree.clone();
            let mut what = Vec::new();
            for _ in 0..1 + usize::from(self.rng.chance(30)) {
                what.extend(self.step(&mut tree));
            }
            if tree != self.commits[head].tree {
                return self.commit(vec![head], tree, format!("({})", what.join("; ")));
            }
        }
        head
    }

    /// A merge of `parents` with a resolution chosen file by file.
    fn merge(&mut self, parents: Vec<usize>) -> usize {
        let trees: Vec<Tree> = parents
            .iter()
            .map(|p| self.commits[*p].tree.clone())
            .collect();
        let mut what = Vec::new();
        let mut tree = Tree::new();
        let whole = self.rng.below(100);
        if whole < 8 {
            tree = trees[0].clone();
            what.push("the first parent's tree".to_string());
        } else if whole < 16 {
            let k = 1 + self.rng.below(parents.len() - 1);
            tree = trees[k].clone();
            what.push(format!("c{}'s tree", parents[k]));
        } else {
            self.resolve_files(&parents, &trees, &mut tree, &mut what);
            self.touch_up_merge(&mut tree, &mut what);
        }
        let merged_merge = parents.iter().any(|p| self.commits[*p].parents.len() > 1);
        let two_bases = parents.len() == 2 && merge_bases(&self.anc, parents[0], parents[1]) > 1;
        for (name, counts) in [
            ("merges", true),
            ("octopus merges", parents.len() > 2),
            ("criss-cross merges", two_bases),
            ("merges of merges", merged_merge),
            ("merges equal to the first parent", tree == trees[0]),
            ("merges equal to another parent", trees[1..].contains(&tree)),
        ] {
            *self.shape.count(name) += u32::from(counts);
        }
        self.commit(parents, tree, format!("(merge: {})", what.join("; ")))
    }

    /// The resolution of one file the parents differ on, or the first parent's when
    /// they agree: written into `tree`, described in `what`.
    fn resolve_file(
        &mut self,
        parents: &[usize],
        trees: &[Tree],
        path: &'static str,
        tree: &mut Tree,
        what: &mut Vec<String>,
    ) {
        let first = trees[0].get(path);
        // The other parents whose version of the file is not the first's.
        let differing: Vec<usize> = (1..trees.len())
            .filter(|k| trees[*k].get(path) != first)
            .collect();
        if differing.is_empty() {
            tree.extend(first.map(|f| (path, f.clone())));
            return;
        }
        // More often at a merge of three parents or more: those are few.
        if self.rng.chance(if parents.len() > 2 { 70 } else { 12 }) {
            let (file, drawn) = self.rearranged(trees, path);
            *self.shape.count("files rearranged") += 1;
            *self
                .shape
                .count("files rearranged from three parents or more") += u32::from(drawn > 2);
            what.push(format!("{path} rearranged from {drawn} parents"));
            if !file.is_empty() {
                tree.insert(path, file);
            }
            return;
        }
        let k = self.rng.pick(&differing);
        let other = trees[k].get(path);
        match self.rng.below(100) {
            0..33 => {
                tree.extend(first.map(|f| (path, f.clone())));
                *self.shape.count("files kept as the first parent") += 1;
                what.push(format!("{path} as the first parent"));
            }
            33..70 => match other {
                Some(f) => {
                    tree.insert(path, f.clone());
                    *self.shape.count("files taken whole from another parent") += 1;
                    what.push(format!("{path} from c{}", parents[k]));
                }
                None => {
                    *self.shape.count("files dropped") += 1;
                    what.push(format!("{path} dropped as in c{}", parents[k]));
                }
            },
            70..95 => {
                let empty = File::new();
                let (a, b) = (first.unwrap_or(&empty), other.unwrap_or(&empty));
                let mut file = File::new();
                for f in a {
                    let theirs = b.iter().find(|g| g.name == f.name);
                    match (self.rng.below(10), theirs) {
                        (0, _) => {}
                        (1..5, Some(g)) => file.push(*g),
                        _ => file.push(*f),
                    }
                }
                for g in b {
                    if a.iter().all(|f| f.name != g.name) && !self.rng.chance(30) {
                        file.push(*g);
                    }
                }
                tree.insert(path, file);
                *self.shape.count("files mixed") += 1;
                what.push(format!("{path} mixed with c{}", parents[k]));
            }
            _ => {
                *self.shape.count("files dropped") += 1;
                what.push(format!("{path} dropped"));
            }
        }
    }

    /// Every file any parent has, resolved one by one.
    fn resolve_files(
        &mut self,
        parents: &[usize],
        trees: &[Tree],
        tree: &mut Tree,
        what: &mut Vec<String>,
    ) {
        let paths: BTreeSet<&'static str> = trees.iter().flat_map(|t| t.keys().copied()).collect();
        for path in paths {
            self.resolve_file(parents, trees, path, tree, what);
        }
    }

    /// What a resolution sometimes does besides choosing files: rewrites, adds or drops a
    /// definition or a file, or takes a step as on a branch.
    fn touch_up_merge(&mut self, tree: &mut Tree, what: &mut Vec<String>) {
        if self.rng.chance(25)
            && let Some((path, i)) = self.some_function(tree)
        {
            let f = &mut tree.get_mut(path).expect("the file is there")[i];
            f.body = f.body.edited(&mut self.rng);
            *self.shape.count("definitions rewritten at a merge") += 1;
            what.push(format!("rewrite {path}:{}", f.name));
        }
        if self.rng.chance(20)
            && let Some(path) = self.some_target(tree, None)
            && let Some(f) = self.new_function(tree.get(path).unwrap_or(&File::new()))
        {
            tree.entry(path).or_default().push(f);
            *self.shape.count("definitions added at a merge") += 1;
            what.push(format!("add {path}:{}", f.name));
        }
        if self.rng.chance(8) && tree.len() > 1 {
            let paths: Vec<&'static str> = tree.keys().copied().collect();
            let path = self.rng.pick(&paths);
            tree.remove(path);
            *self.shape.count("files dropped") += 1;
            what.push(format!("drop {path}"));
        }
        // Sometimes the resolution does what a commit on a branch would: it renames
        // or moves a definition or a file as well.
        if self.rng.chance(12)
            && let Some(step) = self.step(tree)
        {
            *self.shape.count("steps taken at a merge") += 1;
            what.push(step);
        }
    }

    /// A file put together by hand from every parent that has `path`: each name's
    /// definition as one of the parents has it, from as many parents as can be (a few
    /// are left out), in an order of the merge's own. Half the time the order is a shuffle; otherwise it
    /// follows one parent's order, with the definitions that parent lacks put anywhere, so that
    /// some merges have an order one parent has whole. Returns the file and how many
    /// parents it draws on.
    fn rearranged(&mut self, trees: &[Tree], path: &'static str) -> (File, usize) {
        let versions: Vec<&File> = trees.iter().filter_map(|t| t.get(path)).collect();
        let mut names: Vec<&'static str> = Vec::new();
        for f in versions.iter().copied().flatten() {
            if !names.contains(&f.name) {
                names.push(f.name);
            }
        }
        let mut file = File::new();
        let mut drawn: BTreeSet<usize> = BTreeSet::new();
        for name in names {
            let having: Vec<(usize, Func)> = versions
                .iter()
                .enumerate()
                .filter_map(|(k, v)| Some((k, *v.iter().find(|f| f.name == name)?)))
                .collect();
            // From a parent nothing was taken from yet, when one has the name: so that a
            // file of few definitions still draws on every parent.
            let unused: Vec<(usize, Func)> = having
                .iter()
                .copied()
                .filter(|(k, _)| !drawn.contains(k))
                .collect();
            let (k, f) = self
                .rng
                .pick(if unused.is_empty() { &having } else { &unused });
            if !self.rng.chance(12) {
                file.push(f);
                drawn.insert(k);
            }
        }
        if self.rng.chance(50) {
            for i in (1..file.len()).rev() {
                file.swap(i, self.rng.below(i + 1));
            }
        } else {
            let lead = self.rng.pick(&versions);
            let (mut ordered, rest): (File, File) = file
                .iter()
                .partition(|f| lead.iter().any(|g| g.name == f.name));
            ordered.sort_by_key(|f| lead.iter().position(|g| g.name == f.name));
            for f in rest {
                let at = self.rng.below(ordered.len() + 1);
                ordered.insert(at, f);
            }
            file = ordered;
        }
        (file, drawn.len())
    }

    /// Whether `git merge --no-ff` on `first` would take `other` beside `picked`.
    fn can_merge(&self, first: usize, picked: &[usize], other: usize) -> bool {
        !self.anc[first].contains(&other)
            && picked
                .iter()
                .all(|p| !self.anc[*p].contains(&other) && !self.anc[other].contains(p))
    }
}

/// The history for a seed: a base, two to four branches of a few steps each, then
/// rounds of steps, merges (some octopus), criss-cross pairs and new roots.
fn generate(seed: u64) -> (History, Shape) {
    let mut g = Generator {
        rng: Rng::new(seed),
        commits: Vec::new(),
        anc: Vec::new(),
        functions: BTreeSet::new(),
        files: BTreeSet::new(),
        shape: Shape::default(),
    };
    let mut tree = Tree::new();
    for path in &PATHS[..2 + g.rng.below(2)] {
        let file = g.random_file();
        tree.insert(path, file);
    }
    let mut base = g.commit(Vec::new(), tree, "(root)".to_string());
    *g.shape.count("roots") += 1;
    if g.rng.chance(30) {
        base = g.step_commit(base);
    }
    let mut heads = vec![base; 2 + g.rng.below(3)];
    for head in &mut heads {
        if !g.rng.chance(15) {
            for _ in 0..1 + g.rng.below(2) {
                *head = g.step_commit(*head);
            }
        }
    }
    rounds(&mut g, &mut heads);
    if g.rng.chance(50) {
        // Everything not yet in the first branch is merged into it.
        let mut picked: Vec<usize> = Vec::new();
        for other in heads[1..].iter().copied() {
            if picked.len() < 3 && g.can_merge(heads[0], &picked, other) {
                picked.push(other);
            }
        }
        if !picked.is_empty() {
            picked.insert(0, heads[0]);
            heads[0] = g.merge(picked);
        }
    }
    let mut tips: Vec<usize> = Vec::new();
    for h in heads {
        if !tips.contains(&h) {
            tips.push(h);
        }
    }
    *g.shape.count("histories") = 1;
    *g.shape.count("commits") = g.commits.len() as u32;
    (
        History {
            commits: g.commits,
            tips,
        },
        g.shape,
    )
}

/// Rounds of steps, merges, criss-cross pairs and new roots on the branches `heads`.
fn rounds(g: &mut Generator, heads: &mut Vec<usize>) {
    for _ in 0..3 + g.rng.below(5) {
        let t = g.rng.below(heads.len());
        match g.rng.below(100) {
            0..30 => heads[t] = g.step_commit(heads[t]),
            30..75 => {
                let want = match g.rng.below(100) {
                    0..60 => 1,
                    60..93 => 2,
                    _ => 3,
                };
                let mut picked: Vec<usize> = Vec::new();
                let start = g.rng.below(heads.len());
                for i in 0..heads.len() {
                    let other = heads[(start + i) % heads.len()];
                    if picked.len() < want && g.can_merge(heads[t], &picked, other) {
                        picked.push(other);
                    }
                }
                if picked.is_empty() {
                    heads[t] = g.step_commit(heads[t]);
                } else {
                    picked.insert(0, heads[t]);
                    heads[t] = g.merge(picked);
                }
            }
            75..92 => {
                // Each of two branches merges the other: a later merge of the two has
                // two merge bases.
                let u = g.rng.below(heads.len());
                let (a, b) = (heads[t], heads[u]);
                if g.can_merge(a, &[], b) && g.can_merge(b, &[], a) {
                    heads[t] = g.merge(vec![a, b]);
                    heads[u] = g.merge(vec![b, a]);
                } else {
                    heads[t] = g.step_commit(heads[t]);
                }
            }
            _ => {
                if heads.len() < 5 {
                    // A history that shares no commit with the rest.
                    let mut tree = Tree::new();
                    for _ in 0..1 + g.rng.below(2) {
                        let path = g.rng.pick(&PATHS);
                        let file = g.random_file();
                        tree.insert(path, file);
                    }
                    heads.push(g.commit(Vec::new(), tree, "(another root)".to_string()));
                    *g.shape.count("roots") += 1;
                } else {
                    heads[t] = g.step_commit(heads[t]);
                }
            }
        }
    }
}

/// The history as a script: each commit's parents, what the generator did, and its
/// files in full.
fn script(history: &History) -> String {
    let mut out = String::new();
    for (n, c) in history.commits.iter().enumerate() {
        let parents: Vec<String> = c.parents.iter().map(|p| format!("c{p}")).collect();
        let line = format!("c{n} <- [{}] {}", parents.join(", "), c.what);
        let _ = writeln!(out, "{}", line.trim_end());
        for (path, file) in &c.tree {
            let _ = writeln!(out, "    {path}:");
            for line in source(file).lines() {
                let _ = writeln!(out, "        {line}");
            }
        }
    }
    let tips: Vec<String> = history.tips.iter().map(|t| format!("c{t}")).collect();
    let _ = writeln!(out, "tips: {}", tips.join(", "));
    out
}

/// An invariant that does not hold for a history.
struct Failure {
    /// 1 to 4, as in the module's description; 0 for an event on a lineage no commit
    /// holds (which invariant 3 could not see); [`DIFF`] for the diff's properties;
    /// [`ORDER`] for a merge's own order; [`ENGINE`] for an error the engine returned.
    invariant: u8,
    message: String,
}

/// The semantic diff's properties (see `common::diff_is_complete`).
const DIFF: u8 = 5;
/// A merge's own order is recorded (see `common::merge_orders_are_recorded`).
const ORDER: u8 = 6;
/// The engine returned an error: no generated history should make it.
const ENGINE: u8 = 9;

/// The pairs of commits whose diff is checked: each tip against the first commit, and
/// three pairs the seed picks, in either direction.
fn diff_pairs(history: &History, seed: u64) -> Vec<(usize, usize)> {
    let n = history.commits.len();
    let mut pairs: Vec<(usize, usize)> = history
        .tips
        .iter()
        .filter(|t| **t != 0)
        .map(|t| (0, *t))
        .collect();
    let mut rng = Rng::new(seed ^ 0xD1FF);
    for _ in 0..3 {
        let (a, b) = (rng.below(n), rng.below(n));
        if a != b && !pairs.contains(&(a, b)) {
            pairs.push((a, b));
        }
    }
    pairs
}

/// What a store answers for a history, to compare between indexing orders.
///
/// `events_at` orders a lineage's stored events, those at the commit asked about and
/// its ancestors, by git's own walk: equal stored events give equal `events_at` at
/// every commit. So the quick sweep compares the stored events; the deep sweep also
/// asks `events_at` for every lineage at every commit.
struct Answers {
    /// `lineages_at` for every commit, in walk order.
    held: Vec<(CommitId, Vec<Holder>)>,
    /// Every stored event of every lineage some commit holds, by lineage, commit, `seq`.
    stored: Vec<Event>,
    /// `events_at(lineage, commit)`.
    seen_from: Vec<(CommitId, LineageId, Vec<Event>)>,
}

fn answers(
    repo: &Repo,
    store: &SqliteStore,
    commits: Vec<Seen>,
    deep: bool,
) -> Result<Answers, String> {
    let all: BTreeSet<LineageId> = commits
        .iter()
        .flat_map(|c| c.held.iter().map(|(_, _, l)| *l))
        .collect();
    let mut stored = Vec::new();
    for l in &all {
        let mut events = store
            .events(*l)
            .map_err(|e| format!("events({}): {e}", l.short()))?;
        events.sort_by_key(|e| (e.commit.to_hex(), e.seq));
        stored.extend(events);
    }
    let mut seen_from = Vec::new();
    if deep {
        for c in &commits {
            for l in &all {
                let events = events_at(repo, store, *l, &c.id)
                    .map_err(|e| format!("events_at({}): {e}", c.id.0.to_hex()))?;
                seen_from.push((c.id.clone(), *l, events));
            }
        }
    }
    Ok(Answers {
        held: commits.into_iter().map(|c| (c.id, c.held)).collect(),
        stored,
        seen_from,
    })
}

/// The first thing two stores answer differently, with commits named as in the script.
fn difference(ids: &[CommitId], a: &Answers, b: &Answers) -> Option<String> {
    let name = |id: &CommitId| match ids.iter().position(|i| i == id) {
        Some(n) => format!("c{n}"),
        None => id.0.to_hex(),
    };
    for (x, y) in a.held.iter().zip(&b.held) {
        if x != y {
            return Some(format!(
                "lineages_at({}): {:?} against {:?}",
                name(&x.0),
                x.1,
                y.1
            ));
        }
    }
    for (x, y) in a.seen_from.iter().zip(&b.seen_from) {
        if x != y {
            return Some(format!(
                "events_at({}, {}): {:?} against {:?}",
                x.1.short(),
                name(&x.0),
                x.2,
                y.2
            ));
        }
    }
    if a.stored != b.stored {
        let odd = a
            .stored
            .iter()
            .zip(&b.stored)
            .find(|(x, y)| x != y)
            .map(|(x, y)| format!("{x:?} against {y:?}"));
        return Some(format!(
            "the stored events: {} against {}; first {odd:?}",
            a.stored.len(),
            b.stored.len()
        ));
    }
    None
}

/// The orders a history is indexed in, each a list of `index_history` calls: the tips
/// together; each tip alone; and stopped part-way (at the commit in the middle), then
/// each tip alone in the opposite order. `deep` adds every commit alone, in the order
/// generated and in two shuffled orders.
fn orders(history: &History, seed: u64, deep: bool) -> Vec<(&'static str, Vec<Vec<usize>>)> {
    let alone = |list: &[usize]| list.iter().map(|c| vec![*c]).collect::<Vec<_>>();
    let tips = &history.tips;
    let mut resumed = vec![history.commits.len() / 2];
    resumed.extend(tips.iter().rev());
    let mut all = vec![
        ("the tips together", vec![tips.clone()]),
        ("each tip alone", alone(tips)),
        (
            "stopped part-way, then each tip alone backwards",
            alone(&resumed),
        ),
    ];
    if deep {
        let every: Vec<usize> = (0..history.commits.len()).collect();
        all.push(("every commit alone", alone(&every)));
        let mut rng = Rng::new(seed ^ 0x5EED);
        for name in ["every commit alone, shuffled", "shuffled again"] {
            let mut shuffled = every.clone();
            for i in (1..shuffled.len()).rev() {
                shuffled.swap(i, rng.below(i + 1));
            }
            all.push((name, alone(&shuffled)));
        }
    }
    all
}

fn snapshots(history: &History) -> Vec<Snapshot> {
    history
        .commits
        .iter()
        .map(|c| Snapshot {
            parents: c.parents.clone(),
            files: c
                .tree
                .iter()
                .map(|(path, file)| (path.to_string(), source(file)))
                .collect(),
        })
        .collect()
}

/// Indexes the history (whose commits are `ids` in `repo`) in every order and checks
/// the four invariants at every commit, and at every merge that its own order is
/// recorded. On success, counts the events at merge commits into `shape`.
fn verify(
    repo: &Repo,
    ids: &[CommitId],
    history: &History,
    seed: u64,
    deep: bool,
    shape: &mut Shape,
) -> Result<(), Failure> {
    let tips: Vec<CommitId> = history.tips.iter().map(|t| ids[*t].clone()).collect();
    let dir = tempfile::tempdir().unwrap();
    let mut reference: Option<(&str, Answers)> = None;
    for (n, (name, runs)) in orders(history, seed, deep).into_iter().enumerate() {
        let runs: Vec<Vec<CommitId>> = runs
            .iter()
            .map(|run| run.iter().map(|c| ids[*c].clone()).collect())
            .collect();
        let fail = |invariant: u8, message: String| Failure {
            invariant,
            message: format!("{message} (indexed: {name})"),
        };
        let (mut store, written) =
            indexed(repo, &dir, &format!("s{n}.db"), &runs).map_err(|e| fail(ENGINE, e))?;
        let seen =
            observe(repo, &store, &tips, &Options::default()).map_err(|e| fail(ENGINE, e))?;
        assert_eq!(seen.len(), ids.len(), "the tips reach every commit");
        // Invariants 1 to 3 are decided by the answers compared below: the first
        // order's hold for the others too, which the deep sweep checks all the same.
        if deep || n == 0 {
            one_address(&seen).map_err(|e| fail(1, e))?;
            no_loss(repo, &store, &seen).map_err(|e| fail(2, e))?;
            no_false_death(&store, &seen).map_err(|e| fail(3, e))?;
            merge_orders_are_recorded(&store, &seen).map_err(|e| fail(ORDER, e))?;
        }
        // The diff's two properties, between pairs of commits: each tip against the
        // first commit, and a few pairs the seed picks.
        if n == 0 {
            for (a, b) in diff_pairs(history, seed) {
                diff_is_complete(repo, &mut store, &ids[a], &ids[b], &Options::default())
                    .map_err(|e| fail(DIFF, format!("diff c{a}..c{b}: {e}")))?;
                *shape.count("diffs checked") += 1;
            }
        }
        let found = answers(repo, &store, seen, deep).map_err(|e| fail(ENGINE, e))?;
        if n == 0 {
            let low = found
                .stored
                .iter()
                .filter(|e| e.guess.is_some_and(|g| g < 0.5))
                .count();
            *shape.count("low guesses") += low as u32;
        }
        // Invariant 3 looked at the lineages some commit holds: no event is on another.
        if found.stored.len() != written as usize {
            return Err(fail(
                0,
                format!(
                    "{written} events written, {} on lineages some commit holds",
                    found.stored.len()
                ),
            ));
        }
        match &reference {
            None => {
                for e in &found.stored {
                    let at = ids.iter().position(|id| id.0 == e.commit);
                    if at.is_none_or(|n| history.commits[n].parents.len() < 2) {
                        continue;
                    }
                    let name = match e.kind {
                        EventKind::Created if e.copied_from.is_some() => {
                            "created as a copy at a merge"
                        }
                        EventKind::Created => "created at a merge",
                        EventKind::Deleted => "deleted at a merge",
                        EventKind::Reordered => "reordered at a merge",
                        _ => "other events at a merge",
                    };
                    *shape.count(name) += 1;
                }
                reference = Some((name, found));
            }
            Some((first, expected)) => {
                if let Some(d) = difference(ids, expected, &found) {
                    return Err(Failure {
                        invariant: 4,
                        message: format!("indexed `{first}` against `{name}`: {d}"),
                    });
                }
            }
        }
    }
    Ok(())
}

/// [`verify`] for one history in a repository of its own.
fn check(history: &History, seed: u64, deep: bool) -> Result<(), Failure> {
    let r = TestRepo::new();
    let hexes = r.import(&snapshots(history));
    let repo = Repo::discover(r.path()).unwrap();
    let ids: Vec<CommitId> = hexes.iter().map(|h| repo.resolve(h).unwrap()).collect();
    verify(&repo, &ids, history, seed, deep, &mut Shape::default())
}

/// The history without commit `gone`, which no commit has as a parent any more.
fn without_commit(history: &History, gone: usize) -> History {
    let shift = |c: usize| if c > gone { c - 1 } else { c };
    let mut commits = history.commits.clone();
    commits.remove(gone);
    for c in &mut commits {
        for p in &mut c.parents {
            *p = shift(*p);
        }
    }
    let mut tips: Vec<usize> = history
        .tips
        .iter()
        .filter(|t| **t != gone)
        .map(|t| shift(*t))
        .collect();
    // Whatever nothing reaches now becomes a tip.
    let anc = ancestors(&commits);
    for n in 0..commits.len() {
        if !tips.iter().any(|t| anc[*t].contains(&n))
            && !commits.iter().any(|c| c.parents.contains(&n))
        {
            tips.push(n);
        }
    }
    History { commits, tips }
}

/// Smaller histories to try in place of `history`, the most drastic first.
fn smaller(history: &History) -> Vec<History> {
    let mut out = Vec::new();
    let commits = &history.commits;
    let has_child = |n: usize| commits.iter().any(|c| c.parents.contains(&n));
    // Without a commit nothing descends from.
    for n in (0..commits.len()).rev() {
        if !has_child(n) && commits.len() > 1 {
            out.push(without_commit(history, n));
        }
    }
    // A merge without one of its other parents.
    for (n, c) in commits.iter().enumerate() {
        for k in 1..c.parents.len() {
            let mut h = history.clone();
            let dropped = h.commits[n].parents.remove(k);
            if !h.commits.iter().any(|c| c.parents.contains(&dropped)) && !h.tips.contains(&dropped)
            {
                h.tips.push(dropped);
            }
            out.push(h);
        }
    }
    // Without a commit that has one parent: its children take that parent.
    for (n, c) in commits.iter().enumerate() {
        if c.parents.len() != 1 || !has_child(n) {
            continue;
        }
        let mut h = history.clone();
        let parent = c.parents[0];
        for c in &mut h.commits {
            for p in &mut c.parents {
                if *p == n {
                    *p = parent;
                }
            }
        }
        for t in &mut h.tips {
            if *t == n {
                *t = parent;
            }
        }
        out.push(without_commit(&h, n));
    }
    // Without a file, a function name, or a function of one file, everywhere.
    let paths: BTreeSet<&'static str> = commits
        .iter()
        .flat_map(|c| c.tree.keys().copied())
        .collect();
    for path in &paths {
        let mut h = history.clone();
        for c in &mut h.commits {
            c.tree.remove(path);
        }
        out.push(h);
    }
    let names: BTreeSet<(&'static str, &'static str)> = commits
        .iter()
        .flat_map(|c| c.tree.iter())
        .flat_map(|(path, file)| file.iter().map(|f| (*path, f.name)))
        .collect();
    for name in names.iter().map(|(_, n)| *n).collect::<BTreeSet<_>>() {
        let mut h = history.clone();
        for c in &mut h.commits {
            for file in c.tree.values_mut() {
                file.retain(|f| f.name != name);
            }
        }
        out.push(h);
    }
    for (path, name) in &names {
        let mut h = history.clone();
        for c in &mut h.commits {
            if let Some(file) = c.tree.get_mut(path) {
                file.retain(|f| f.name != *name);
            }
        }
        out.push(h);
    }
    // One commit's file as its first parent has it.
    for (n, c) in commits.iter().enumerate() {
        let Some(parent) = c.parents.first() else {
            continue;
        };
        for path in &paths {
            let theirs = commits[*parent].tree.get(path);
            if c.tree.get(path) == theirs {
                continue;
            }
            let mut h = history.clone();
            match theirs {
                Some(f) => h.commits[n].tree.insert(path, f.clone()),
                None => h.commits[n].tree.remove(path),
            };
            out.push(h);
        }
    }
    out.retain(|h| mergeable(&h.commits));
    out
}

/// The smallest history found, from `history` down, that breaks the same invariant.
fn shrink(mut history: History, seed: u64, deep: bool, invariant: u8) -> (History, Failure) {
    let fails = |h: &History| {
        check(h, seed, deep)
            .err()
            .filter(|f| f.invariant == invariant)
    };
    let mut failure = fails(&history).expect("the history fails alone as it did in the sweep");
    // What the generator did is not what a shrunk history shows.
    for c in &mut history.commits {
        c.what.clear();
    }
    'again: loop {
        for candidate in smaller(&history) {
            if let Some(f) = fails(&candidate) {
                history = candidate;
                failure = f;
                continue 'again;
            }
        }
        return (history, failure);
    }
}

/// How many histories go into one repository (one `git fast-import` run).
const BATCH: usize = 40;

/// Generates and checks the history of each seed, a batch to a repository. The first
/// seed that fails ends it, with the failure and the history shrunk, as a script.
fn run(seeds: &[u64], deep: bool) -> Result<Shape, (u64, String)> {
    let mut total = Shape::default();
    for batch in seeds.chunks(BATCH) {
        let generated: Vec<(History, Shape)> = batch.iter().map(|s| generate(*s)).collect();
        let snapshots: Vec<Vec<Snapshot>> = generated.iter().map(|(h, _)| snapshots(h)).collect();
        let slices: Vec<&[Snapshot]> = snapshots.iter().map(Vec::as_slice).collect();
        let r = TestRepo::new();
        let hexes = r.import_all(&slices);
        let repo = Repo::discover(r.path()).unwrap();
        for ((seed, (history, mut shape)), hexes) in batch.iter().zip(generated).zip(hexes) {
            assert!(mergeable(&history.commits), "seed {seed}");
            let ids: Vec<CommitId> = hexes.iter().map(|h| repo.resolve(h).unwrap()).collect();
            if let Err(failure) = verify(&repo, &ids, &history, *seed, deep, &mut shape) {
                let (small, shrunk) = shrink(history, *seed, deep, failure.invariant);
                return Err((
                    *seed,
                    format!(
                        "seed {seed} breaks invariant {}: {}\n\nshrunk to this history ({}):\n{}",
                        failure.invariant,
                        failure.message,
                        shrunk.message,
                        script(&small)
                    ),
                ));
            }
            total.add(&shape);
        }
    }
    Ok(total)
}

/// The variable that makes [`one_share_of_a_sweep`] run, and the lines it answers with.
const SHARE: &str = "GENERATED_SHARE";
const SWEPT: &str = "share swept: ";
const FAILED: &str = "share failed at seed ";
const END: &str = "end of the share's failure";

/// Sweeps the seeds and returns what was generated; panics with the script of the
/// first seed that fails.
///
/// The sweep runs as several processes of this test binary, each taking its share of
/// the seeds on one thread ([`one_share_of_a_sweep`]): the store's SQLite takes one
/// process-wide lock on every allocation, so threads of one process mostly wait.
fn sweep(seeds: Range<u64>, deep: bool) -> Shape {
    let shares = std::thread::available_parallelism().map_or(4, |n| n.get().min(12));
    let exe = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..shares)
        .map(|share| {
            Command::new(&exe)
                .args([
                    "one_share_of_a_sweep",
                    "--exact",
                    "--ignored",
                    "--nocapture",
                ])
                .env(
                    SHARE,
                    format!("{} {} {share} {shares} {deep}", seeds.start, seeds.end),
                )
                // The index parses a commit's files in parallel; here they are few.
                .env("RAYON_NUM_THREADS", "1")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut total = Shape::default();
    let mut failures: Vec<(u64, String)> = Vec::new();
    for child in children {
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        // Each answer is the rest of its line, wherever the test harness left the cursor.
        let after = |mark: &str| {
            text.split_once(mark)
                .and_then(|(_, rest)| rest.split_once('\n'))
        };
        if let Some((seed, rest)) = after(FAILED) {
            let failure = rest.split_once(END).map_or(rest, |(failure, _)| failure);
            failures.push((seed.parse().unwrap(), failure.to_string()));
        } else if let Some((counts, _)) = after(SWEPT) {
            let counts: Vec<u32> = counts.split(' ').map(|n| n.parse().unwrap()).collect();
            total.add(&Shape(
                counts.try_into().expect("one number for each count"),
            ));
        } else {
            panic!(
                "a share of the sweep ended without an answer:\n{text}\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    failures.sort();
    if let Some((_, failure)) = failures.first() {
        panic!("{failure}");
    }
    total
}

/// One process of [`sweep`]: `GENERATED_SHARE="from to share shares deep"` sweeps the
/// seeds in `from..to` that are `share` modulo `shares`. Does nothing run on its own.
#[test]
#[ignore = "one process of a sweep, which the sweeps start"]
fn one_share_of_a_sweep() {
    let Ok(job) = std::env::var(SHARE) else {
        return;
    };
    let words: Vec<&str> = job.split(' ').collect();
    let number = |i: usize| words[i].parse::<u64>().unwrap();
    let mine: Vec<u64> = (number(0)..number(1))
        .filter(|seed| seed % number(3) == number(2))
        .collect();
    match run(&mine, words[4] == "true") {
        Ok(shape) => {
            let counts: Vec<String> = shape.0.iter().map(u32::to_string).collect();
            println!("{SWEPT}{}", counts.join(" "));
        }
        Err((seed, failure)) => println!("{FAILED}{seed}\n{failure}{END}"),
    }
}

/// Sweeps `seeds` and prints what was generated. The sweep must have generated what
/// it is meant to, and the index answered with every kind of event at merges: at least
/// one of each for every 15 histories, or a pass could say little.
///
/// `GENERATED_SEEDS=from..to` sweeps those seeds instead (one that failed, say), and
/// then only prints.
fn sweep_and_count(seeds: Range<u64>, deep: bool) {
    let other = std::env::var("GENERATED_SEEDS").ok().map(|text| {
        let (from, to) = text.split_once("..").expect("GENERATED_SEEDS=from..to");
        from.parse().expect("a number")..to.parse().expect("a number")
    });
    let shape = sweep(other.clone().unwrap_or(seeds), deep);
    print_and_check(&shape, other.is_none());
}

/// Prints what a sweep generated and, with `check`, asserts it generated enough of
/// everything.
fn print_and_check(shape: &Shape, check: bool) {
    let histories = shape.0[0];
    for (name, count) in COUNTED.iter().zip(shape.0) {
        println!("{count:>8} {name}");
        assert!(
            !check || count * 15 >= histories,
            "only {count} {name} in {histories} histories"
        );
    }
}

/// The size of the normal suite's sweep, in work: the commits of the histories it
/// checks, each indexed in three orders.
const QUICK_COMMITS: usize = 400;

/// The first seeds whose histories hold [`QUICK_COMMITS`] commits.
fn quick_seeds() -> Vec<u64> {
    let mut seeds = Vec::new();
    let mut commits = 0;
    for seed in 0.. {
        if commits >= QUICK_COMMITS {
            break;
        }
        commits += generate(seed).0.commits.len();
        seeds.push(seed);
    }
    seeds
}

#[test]
fn generated_histories_keep_the_four_invariants() {
    if std::env::var("GENERATED_SEEDS").is_ok() {
        return sweep_and_count(0..0, false);
    }
    // In this process, on this thread: a fixed amount of work, whatever the machine.
    match run(&quick_seeds(), false) {
        Ok(shape) => {
            assert!(
                shape.get("low guesses") > 0,
                "no generated commit exercised the last pass"
            );
            print_and_check(&shape, true);
        }
        Err((_, failure)) => panic!("{failure}"),
    }
}

/// A larger sweep, in more indexing orders, asking `events_at` for every lineage at
/// every commit.
#[test]
#[ignore = "a larger sweep; run with --ignored"]
fn many_generated_histories_keep_the_four_invariants() {
    sweep_and_count(0..4_000, true);
}

#[test]
fn the_same_seed_gives_the_same_history() {
    let (a, _) = generate(7);
    let (b, _) = generate(7);
    assert_eq!(script(&a), script(&b));
    let (c, _) = generate(8);
    assert_ne!(script(&a), script(&c));
}
