//! The lines of a description: each line between two things drawn, by their numbers,
//! and the sums of those lines between files and between areas. The page adds no two
//! numbers, so every sum it draws is written here.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::domain::layout::{Def, Drawn, Line, Lines, Placed};
use crate::domain::tree::directory;

/// The lines as the description writes them. A thing is named by its number: its place
/// in `blocks` followed by `buildings`, from 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DescribedLines {
    /// `[from, to, uses, call, inherits, other, import, implied]`, by `from`, then `to`.
    pub between: Vec<[u32; 8]>,
    /// `[from, to, uses, call, inherits, other, import]` between two blocks, by their
    /// numbers of `blocks`.
    pub files: Vec<[u32; 7]>,
    /// `[from kind, from, to kind, to, uses, call, inherits, other, import]`: kind 0 is a
    /// number of `districts`, kind 1 a number of `blocks`.
    pub areas: Vec<[u32; 9]>,
    /// How many lines of the input have an end that is not a present thing.
    pub left_out: u32,
    /// `[thing, count]`, by thing.
    pub unfollowed: Vec<[u32; 2]>,
    pub not_certain: Vec<u32>,
    pub not_yet: Vec<u32>,
}

/// The sums of a row: `[uses, call, inherits, other, import]`.
type Sums = [u32; 5];

/// An area of the map: a district (kind 0) or a block (kind 1), with its number.
type Area = (u32, u32);

/// The numbers of what is drawn present.
struct Numbers<'a> {
    /// The number of each present thing, by its address.
    things: HashMap<&'a str, u32>,
    /// The number of its block and the path of its file, by the number of a thing.
    files: HashMap<u32, (u32, &'a str)>,
    /// The number of each district, by its path.
    districts: HashMap<&'a str, u32>,
}

impl<'a> Numbers<'a> {
    fn new(placed: &'a Placed, b: &HashMap<&'a str, &'a Def>) -> Self {
        let mut things = HashMap::new();
        let mut blocks = HashMap::new();
        for (i, thing) in placed.blocks.iter().chain(&placed.buildings).enumerate() {
            if thing.drawn == Drawn::Present {
                things.insert(thing.address.as_str(), i as u32);
                if i < placed.blocks.len() {
                    blocks.insert(thing.address.as_str(), i as u32);
                }
            }
        }
        let mut files = HashMap::new();
        for (&address, &number) in &things {
            let path = if (number as usize) < placed.blocks.len() {
                Some(address)
            } else {
                b.get(address).map(|def| def.path.as_str())
            };
            if let Some((path, &block)) = path.and_then(|p| Some((p, blocks.get(p)?))) {
                files.insert(number, (block, path));
            }
        }
        let districts = placed
            .districts
            .iter()
            .enumerate()
            .map(|(i, (path, _))| (path.as_str(), i as u32))
            .collect();
        Numbers {
            things,
            files,
            districts,
        }
    }

    /// The numbers of the present things among `addresses`, sorted, each once.
    fn sorted<'s>(&self, addresses: impl Iterator<Item = &'s String>) -> Vec<u32> {
        let mut out: Vec<u32> = addresses
            .filter_map(|address| self.things.get(address.as_str()).copied())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The two areas directly inside the innermost district that holds both files, or
    /// `None` when that district is not drawn.
    fn areas(&self, from: (u32, &str), to: (u32, &str)) -> Option<(Area, Area)> {
        let (up_from, up_to) = (holders(from.1), holders(to.1));
        let common = up_from.iter().find(|dir| up_to.contains(dir))?;
        let side = |(block, _): (u32, &str), up: &[&str]| -> Option<Area> {
            let k = up.iter().position(|dir| dir == common)?;
            if k == 0 {
                Some((1, block))
            } else {
                Some((0, *self.districts.get(up[k - 1])?))
            }
        };
        Some((side(from, &up_from)?, side(to, &up_to)?))
    }
}

/// The directories that hold the file at `path`, innermost first, the root last.
fn holders(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut dir = directory(path);
    loop {
        out.push(dir);
        if dir.is_empty() {
            return out;
        }
        dir = directory(dir);
    }
}

fn sums(line: &Line) -> Sums {
    [
        line.call + line.inherits + line.other,
        line.call,
        line.inherits,
        line.other,
        line.import,
    ]
}

fn add(total: &mut Sums, more: Sums) {
    for (t, n) in total.iter_mut().zip(more) {
        *t += n;
    }
}

/// The lines as the description writes them, numbered against what is drawn: `b` holds
/// the definitions of `B` by address.
pub(crate) fn described_lines<'a>(
    lines: &'a Lines,
    placed: &'a Placed,
    b: &HashMap<&'a str, &'a Def>,
) -> DescribedLines {
    let numbers = Numbers::new(placed, b);
    let mut between = Vec::new();
    let mut files: BTreeMap<(u32, u32), Sums> = BTreeMap::new();
    let mut areas: BTreeMap<(Area, Area), Sums> = BTreeMap::new();
    let mut left_out = 0;
    for line in &lines.between {
        let ends = (
            numbers.things.get(line.from.as_str()),
            numbers.things.get(line.to.as_str()),
        );
        let (Some(&from), Some(&to)) = ends else {
            left_out += 1;
            continue;
        };
        let s = sums(line);
        let [uses, call, inherits, other, import] = s;
        between.push([from, to, uses, call, inherits, other, import, line.implied]);
        let files_of = (numbers.files.get(&from), numbers.files.get(&to));
        let (Some(&file_from), Some(&file_to)) = files_of else {
            continue;
        };
        if file_from.0 == file_to.0 {
            continue;
        }
        add(files.entry((file_from.0, file_to.0)).or_default(), s);
        if let Some(pair) = numbers.areas(file_from, file_to)
            && (pair.0.0 == 0 || pair.1.0 == 0)
        {
            add(areas.entry(pair).or_default(), s);
        }
    }
    between.sort_by_key(|row| (row[0], row[1]));
    let mut unfollowed: Vec<[u32; 2]> = lines
        .unfollowed
        .iter()
        .filter_map(|(address, n)| Some([*numbers.things.get(address.as_str())?, *n]))
        .collect();
    unfollowed.sort_by_key(|row| row[0]);
    DescribedLines {
        between,
        files: files
            .into_iter()
            .filter(|(_, s)| s.iter().any(|&n| n > 0))
            .map(|((f, t), [u, c, i, o, m])| [f, t, u, c, i, o, m])
            .collect(),
        areas: areas
            .into_iter()
            .filter(|(_, s)| s.iter().any(|&n| n > 0))
            .map(|(((fk, f), (tk, t)), [u, c, i, o, m])| [fk, f, tk, t, u, c, i, o, m])
            .collect(),
        left_out,
        unfollowed,
        not_certain: numbers.sorted(lines.not_certain.iter()),
        not_yet: numbers.sorted(lines.not_yet.iter()),
    }
}
