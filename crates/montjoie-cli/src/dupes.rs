//! `montjoie dupes`.

use std::collections::{BTreeMap, BTreeSet};

use montjoie_history::params::DUPES_MIN_SIZE;
use montjoie_history::{DefAt, lineages_at};
use montjoie_lang::address;

use crate::defs::{repo_path, within};
use crate::index::index_revs;
use crate::render::{DupeGroupJson, DupesJson, clean, json};
use crate::{Env, Failure};

/// A set of definitions with one `tree`, listed by address.
struct Group<'a> {
    /// The whole size of each copy: its own size and everything inside it.
    size: u64,
    /// Address, definition, and whether a container of it is itself in a group.
    members: Vec<(String, &'a DefAt, bool)>,
}

impl Group<'_> {
    /// The items that the copies repeat: `size * (copies - 1)`, where the copies inside
    /// grouped containers count as one (their containers' groups already count them).
    fn duplicated(&self) -> u64 {
        let nested = self.members.iter().filter(|m| m.2).count();
        let copies = self.members.len() - nested + usize::from(nested > 0);
        self.size * (copies as u64 - 1)
    }
}

/// `1 item` or `1,204 items`.
fn count_items(n: u64) -> String {
    format!("{} item{}", thousands(n), if n == 1 { "" } else { "s" })
}

/// `n` with `,` between groups of three digits.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1 word` or `n words`.
fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// The groups of exact copies among `defs` (sorted by path, index), ordered. A group
/// whose every member is inside a grouped container is left out: that container's group
/// says it.
fn groups(defs: &[DefAt]) -> Vec<Group<'_>> {
    // Whole sizes: a definition comes after its container, so go from the end.
    let mut whole: BTreeMap<(&str, u32), u64> = defs
        .iter()
        .map(|d| ((d.path.as_str(), d.index), u64::from(d.def.size)))
        .collect();
    for d in defs.iter().rev() {
        if let Some(p) = d.def.parent {
            let mine = whole[&(d.path.as_str(), d.index)];
            if let Some(total) = whole.get_mut(&(d.path.as_str(), p)) {
                *total += mine;
            }
        }
    }
    let mut by_tree: BTreeMap<(String, &str), Vec<&DefAt>> = BTreeMap::new();
    for d in defs {
        if d.def.kind != "module" && whole[&(d.path.as_str(), d.index)] >= u64::from(DUPES_MIN_SIZE)
        {
            by_tree
                .entry((d.def.tree.to_hex(), d.def.kind.as_str()))
                .or_default()
                .push(d);
        }
    }
    by_tree.retain(|_, v| v.len() >= 2);
    let grouped: BTreeSet<(&str, u32)> = by_tree
        .values()
        .flatten()
        .map(|d| (d.path.as_str(), d.index))
        .collect();
    let by_place: BTreeMap<(&str, u32), &DefAt> = defs
        .iter()
        .map(|d| ((d.path.as_str(), d.index), d))
        .collect();
    // Whether a container, at any depth, is in a group.
    let inside_group = |d: &DefAt| {
        let mut up = d.def.parent;
        while let Some(i) = up {
            if grouped.contains(&(d.path.as_str(), i)) {
                return true;
            }
            up = by_place
                .get(&(d.path.as_str(), i))
                .and_then(|p| p.def.parent);
        }
        false
    };
    let mut out: Vec<Group> = by_tree
        .into_values()
        .map(|v| {
            let size = whole[&(v[0].path.as_str(), v[0].index)];
            let mut members: Vec<(String, &DefAt, bool)> = v
                .into_iter()
                .map(|d| (address(&d.path, &d.def.name), d, inside_group(d)))
                .collect();
            members.sort_by(|a, b| a.0.cmp(&b.0));
            Group { size, members }
        })
        .filter(|g| g.members.iter().any(|m| !m.2))
        .collect();
    out.sort_by(|a, b| {
        b.duplicated()
            .cmp(&a.duplicated())
            .then_with(|| a.members[0].0.cmp(&b.members[0].0))
    });
    out
}

pub fn run(env: &Env, path: Option<&str>, at: &str, as_json: bool) -> Result<String, Failure> {
    let wanted = path.map(|p| repo_path(env, p)).transpose()?;
    let commit = env.repo.resolve(at)?;
    let mut store = env.open_store()?;
    index_revs(env, &mut store, &[at.to_string()])?;
    let defs: Vec<DefAt> = lineages_at(&env.repo, &store, &commit, &env.options)?
        .into_iter()
        .map(|t| t.def)
        .collect();
    let under = |p: &str| wanted.as_deref().is_none_or(|w| within(p, w));
    if let Some(path) = path
        && !defs.iter().any(|d| under(&d.path))
    {
        eprintln!("montjoie: no indexed file matches {}", clean(path));
    }
    let mut found = groups(&defs);
    found.retain(|g| g.members.iter().any(|(_, d, _)| under(&d.path)));
    let items: u64 = found.iter().map(Group::duplicated).sum();

    if as_json {
        return Ok(json(&DupesJson {
            commit: commit.0.to_hex(),
            groups: found
                .iter()
                .map(|g| DupeGroupJson {
                    tree: g.members[0].1.def.tree.to_hex(),
                    size: g.size,
                    definitions: g.members.iter().map(|(a, _, _)| a.clone()).collect(),
                })
                .collect(),
            items_duplicated: items,
        })?);
    }
    let mut out = String::new();
    for g in &found {
        out.push_str(&format!(
            "{} copies, size {}  {}\n",
            g.members.len(),
            g.size,
            &g.members[0].1.def.tree.to_hex()[..12]
        ));
        for (a, _, _) in &g.members {
            out.push_str(&format!("  {}\n", clean(a)));
        }
    }
    let copies: usize = found.iter().map(|g| g.members.len()).sum();
    out.push_str(&format!(
        "{}, {}, {} duplicated\n",
        count(found.len(), "group"),
        count(copies, "definition"),
        count_items(items)
    ));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::thousands;

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1_204), "1,204");
        assert_eq!(thousands(12_345_678), "12,345,678");
    }
}
