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
    members: Vec<(String, &'a DefAt)>,
}

impl Group<'_> {
    fn size(&self) -> u64 {
        u64::from(self.members[0].1.def.size)
    }

    /// The items that the copies repeat: `size * (members - 1)`.
    fn duplicated(&self) -> u64 {
        self.size() * (self.members.len() as u64 - 1)
    }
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

/// The groups of exact copies among `defs`, ordered, with nothing listed inside a
/// definition that is itself in a group.
fn groups(defs: &[DefAt]) -> Vec<Group<'_>> {
    let mut by_tree: BTreeMap<(String, &str), Vec<&DefAt>> = BTreeMap::new();
    for d in defs {
        if d.def.kind != "module" && d.def.size >= DUPES_MIN_SIZE {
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
            let mut members: Vec<(String, &DefAt)> = v
                .into_iter()
                .filter(|d| !inside_group(d))
                .map(|d| (address(&d.path, &d.def.name), d))
                .collect();
            members.sort_by(|a, b| a.0.cmp(&b.0));
            Group { members }
        })
        .filter(|g| g.members.len() >= 2)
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
    found.retain(|g| g.members.iter().any(|(_, d)| under(&d.path)));
    let items: u64 = found.iter().map(Group::duplicated).sum();

    if as_json {
        return Ok(json(&DupesJson {
            commit: commit.0.to_hex(),
            groups: found
                .iter()
                .map(|g| DupeGroupJson {
                    tree: g.members[0].1.def.tree.to_hex(),
                    size: g.members[0].1.def.size,
                    definitions: g.members.iter().map(|(a, _)| a.clone()).collect(),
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
            g.size(),
            &g.members[0].1.def.tree.to_hex()[..12]
        ));
        for (a, _) in &g.members {
            out.push_str(&format!("  {}\n", clean(a)));
        }
    }
    let count = found.len();
    out.push_str(&format!(
        "{count} {}, {} definitions, {} items duplicated\n",
        if count == 1 { "group" } else { "groups" },
        found.iter().map(|g| g.members.len()).sum::<usize>(),
        thousands(items)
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
