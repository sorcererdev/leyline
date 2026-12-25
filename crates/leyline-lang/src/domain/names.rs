//! A definition's identifier leaves, and how the `meaning` walk writes each: what the
//! dependency half needs to say which names a definition uses and what each refers to.

use std::collections::BTreeSet;
use std::ops::Range;

use tree_sitter::Node;

use crate::budget::{Meter, OverBudget};
use crate::domain::registry::Language;

/// One identifier leaf of a definition's own nodes, nested definitions excluded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Name {
    /// Its bytes in the file.
    pub range: Range<usize>,
    /// The `shape` walk writes it as an identifier. False for a leaf inside a node
    /// written as source, dropped, or otherwise never reached.
    pub written: bool,
    /// Inside a node whose kind is in `binds`. The `meaning` walk under the same
    /// `binds` leaves the node out, and so does not write the leaf.
    pub binds: bool,
}

/// How the `meaning` walk writes one identifier leaf.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Written {
    /// As `shape` writes it.
    Keep,
    /// As `shape` would write a leaf with this text. A leaf that `shape` writes
    /// without its text (an anonymous one, written as its kind) is written as `shape`
    /// writes it, whatever the text.
    As(String),
    /// `(` kind ` @` json `)`: a form no source text can produce.
    Mark(String),
}

/// What [`names`] needs to know about one definition.
pub(crate) struct Leaves<'a, 't> {
    /// The definition's nodes.
    pub tops: &'a [Node<'t>],
    /// Ids of the nodes of the definitions directly inside it, attached ones included.
    pub nested: &'a BTreeSet<usize>,
    /// Ids of the own name nodes the walk writes as `$self`, which are not names.
    pub own: &'a BTreeSet<usize>,
    /// The identifier kinds.
    pub identifiers: &'a [String],
    /// The kinds a leaf inside of which binds.
    pub binds: &'a [String],
    /// The ranges of the leaves the `shape` walk writes as identifiers.
    pub written: &'a BTreeSet<(usize, usize)>,
}

/// The identifier leaves of `leaves.tops` other than those of the nested definitions
/// and of `leaves.own`, in source order.
pub(crate) fn names(leaves: &Leaves, meter: &Meter) -> Result<Vec<Name>, OverBudget> {
    let mut out = Vec::new();
    // Nodes to look at, with whether a node of theirs or above (within the tops) is of
    // a `binds` kind.
    let mut stack: Vec<(Node, bool)> = leaves.tops.iter().rev().map(|&n| (n, false)).collect();
    let Some(mut cursor) = leaves.tops.first().map(|n| n.walk()) else {
        return Ok(out);
    };
    while let Some((node, inside)) = stack.pop() {
        meter.tick()?;
        // A node the parser invented has no text to name anything.
        if leaves.nested.contains(&node.id())
            || leaves.own.contains(&node.id())
            || node.is_missing()
        {
            continue;
        }
        if node.child_count() == 0 {
            if leaves.identifiers.iter().any(|k| k == node.kind()) {
                let range = node.byte_range();
                out.push(Name {
                    written: leaves.written.contains(&(range.start, range.end)),
                    range,
                    binds: inside,
                });
            }
            continue;
        }
        let inside = inside || leaves.binds.iter().any(|k| k == node.kind());
        let children: Vec<Node> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, inside)));
    }
    out.sort_by_key(|n| (n.range.start, n.range.end));
    Ok(out)
}

/// A definition's own name without a trailing `#<digits>` ordinal (a `#` that is not
/// the first character), then without any number of leading `name_prefixes` of the
/// language, the longest that fits first. A name that would be left empty is returned
/// whole, without its ordinal.
pub fn bare_name<'a>(lang: &Language, own: &'a str) -> &'a str {
    let without = match own.rfind('#') {
        Some(i) if i > 0 => {
            let digits = &own[i + 1..];
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                &own[..i]
            } else {
                own
            }
        }
        _ => own,
    };
    let mut prefixes: Vec<&str> = lang
        .config
        .name_prefixes
        .iter()
        .map(String::as_str)
        .filter(|p| !p.is_empty())
        .collect();
    prefixes.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut rest = without;
    while let Some(next) = prefixes.iter().find_map(|p| rest.strip_prefix(p)) {
        rest = next;
    }
    if rest.is_empty() { without } else { rest }
}
