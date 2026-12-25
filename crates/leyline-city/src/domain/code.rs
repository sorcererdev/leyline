//! The code of each change: the lines of the definition it names, cut from its file's
//! bytes, and, where it changed in place, the lines of its two ends compared.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::Serialize;

use crate::domain::compare::compare;
use crate::domain::folds::folds;
use crate::domain::layout::{Def, Input, Item, Sources};
use crate::domain::sentences::index;

/// What became of a line between the two ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Kept,
    Removed,
    Added,
}

/// One line of code, with its number in its file at `A`, at `B`, or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    /// `None` when the entry shows one text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<u32>,
    pub text: String,
}

/// The code of one change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Code {
    pub lines: Vec<Line>,
    /// The runs of `lines` the page shows as one line each: the index of the first line
    /// and the index after the last, in order, none touching another.
    pub folds: Vec<[u32; 2]>,
}

/// The addresses whose text an item shows, at `A` and at `B`. A change in place shows
/// both ends: `A`'s at `from` when it has one. A removal shows `A`'s alone; any other
/// change, `B`'s alone.
pub(crate) fn texts(item: &Item) -> (Option<&str>, Option<&str>) {
    let address = item.address.as_str();
    match item.change.as_str() {
        "removed" => (Some(address), None),
        "body_changed" | "identifiers_changed" | "references_updated" => {
            (Some(item.from.as_deref().unwrap_or(address)), Some(address))
        }
        _ => (None, Some(address)),
    }
}

/// One end: its definitions by address, those each one holds directly, and its files.
struct End<'a> {
    name: &'a str,
    defs: HashMap<&'a str, &'a Def>,
    held: HashMap<&'a str, Vec<&'a Def>>,
    files: &'a BTreeMap<String, Vec<u8>>,
}

impl<'a> End<'a> {
    fn new(name: &'a str, defs: &'a [Def], files: &'a BTreeMap<String, Vec<u8>>) -> Self {
        let mut held: HashMap<&str, Vec<&Def>> = HashMap::new();
        for def in defs {
            if let Some(parent) = &def.parent {
                held.entry(parent.as_str()).or_default().push(def);
            }
        }
        End {
            name,
            defs: index(defs),
            held,
            files,
        }
    }

    /// The own lines of the definition at `address`, each with its number: its lines less
    /// those inside a definition it holds directly, a held definition's first line kept.
    /// Its lines are its text cut at every line feed, but for a final one.
    ///
    /// Panics when this end holds no definition at `address`, when its file is not among
    /// the files, or when its bytes lie outside the file.
    fn own_lines(&self, address: &str) -> (Vec<u32>, Vec<String>) {
        let end = self.name;
        let def = self
            .defs
            .get(address)
            .unwrap_or_else(|| panic!("no definition at {address} at {end}"));
        let bytes = self
            .files
            .get(&def.path)
            .unwrap_or_else(|| panic!("no bytes for {} at {end}", def.path));
        let (start, stop) = (def.start_byte as usize, def.end_byte as usize);
        if start > stop || stop > bytes.len() {
            panic!("the bytes of {address} at {end} lie outside {}", def.path);
        }
        // The spaces and tabs before it on its line, when nothing else stands there.
        let indent = bytes[..start]
            .iter()
            .rev()
            .take_while(|&&byte| byte == b' ' || byte == b'\t')
            .count();
        let from = match start - indent {
            0 => 0,
            at if bytes[at - 1] == b'\n' => at,
            _ => start,
        };
        let text = String::from_utf8_lossy(&bytes[from..stop]);
        // A final line feed ends the last line and starts none.
        let text = text.strip_suffix('\n').unwrap_or(&text);

        let held = self.held.get(address).map(Vec::as_slice).unwrap_or(&[]);
        let firsts: BTreeSet<u32> = held.iter().map(|d| d.start_line).collect();
        let inside = |n: u32| {
            !firsts.contains(&n) && held.iter().any(|d| n > d.start_line && n <= d.end_line)
        };
        let (mut numbers, mut lines) = (Vec::new(), Vec::new());
        for (n, line) in (def.start_line..).zip(text.split('\n')) {
            if !inside(n) {
                numbers.push(n);
                lines.push(line.to_string());
            }
        }
        (numbers, lines)
    }
}

/// The lines of one text, each with its number at the end it was read at.
fn one_text(numbers: Vec<u32>, lines: Vec<String>, at_a: bool) -> Vec<Line> {
    numbers
        .into_iter()
        .zip(lines)
        .map(|(n, text)| Line {
            mark: None,
            a: at_a.then_some(n),
            b: (!at_a).then_some(n),
            text,
        })
        .collect()
}

/// The own lines of two ends, compared.
fn two_texts(a: (Vec<u32>, Vec<String>), b: (Vec<u32>, Vec<String>)) -> Vec<Line> {
    compare(&a.1, &b.1)
        .into_iter()
        .map(|(mark, i, j)| Line {
            mark: Some(mark),
            a: i.map(|i| a.0[i]),
            b: j.map(|j| b.0[j]),
            text: match (i, j) {
                (Some(i), _) => a.1[i].clone(),
                (None, Some(j)) => b.1[j].clone(),
                (None, None) => unreachable!("a step has a line at one end at least"),
            },
        })
        .collect()
}

/// The code of each item of `input`, in its order, from the files' bytes in `sources`.
///
/// Panics when a definition an item shows is missing from its end, when its file is
/// missing from `sources`, or when its bytes lie outside its file.
pub(crate) fn code(input: &Input, sources: &Sources) -> Vec<Code> {
    let a = End::new("A", &input.a, &sources.a);
    let b = End::new("B", &input.b, &sources.b);
    input
        .items
        .iter()
        .map(|item| {
            let lines = match texts(item) {
                (Some(at_a), Some(at_b)) => two_texts(a.own_lines(at_a), b.own_lines(at_b)),
                (Some(at_a), None) => {
                    let (numbers, lines) = a.own_lines(at_a);
                    one_text(numbers, lines, true)
                }
                (None, Some(at_b)) => {
                    let (numbers, lines) = b.own_lines(at_b);
                    one_text(numbers, lines, false)
                }
                (None, None) => unreachable!("an item shows one end at least"),
            };
            Code {
                folds: folds(&lines),
                lines,
            }
        })
        .collect()
}
