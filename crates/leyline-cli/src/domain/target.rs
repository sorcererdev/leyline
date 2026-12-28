//! Which definitions a target names: an exact address, else a name or its last `.`
//! segment, ordinals aside, else (for `show` and `lineage`) a hex prefix of a shape or
//! skeleton; and the failure of a target that names not one.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_lang::domain::address::address;

use crate::error::Error;

fn is_hex_prefix(s: &str) -> bool {
    s.len() >= 6 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `name` without a trailing `#n` ordinal: `top#2` is `top`.
fn without_ordinal(name: &str) -> &str {
    match name.rsplit_once('#') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    }
}

/// Whether `target` names the definition `name`: it is the full name or its last `.`
/// segment, either as written or without its `#n` ordinal, so that `top` finds `top`
/// and `top#2` alike, and `top#2` finds only `top#2`.
fn names(name: &str, target: &str) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    !name.is_empty()
        && [name, last]
            .into_iter()
            .any(|n| n == target || without_ordinal(n) == target)
}

/// The definitions of `defs`, each given as its address and its name, that the first
/// of the first two tiers that matches selects: an exact address; a name or its last
/// `.` segment, ordinals aside. Indexes into `defs`.
pub(crate) fn by_address_or_name<'a>(
    defs: impl Iterator<Item = (&'a str, &'a str)> + Clone,
    target: &str,
) -> Vec<usize> {
    let pick = |keep: &dyn Fn(&str, &str) -> bool| -> Vec<usize> {
        defs.clone()
            .enumerate()
            .filter(|(_, (address, name))| keep(address, name))
            .map(|(i, _)| i)
            .collect()
    };
    let by_address = pick(&|address, _| address == target);
    if !by_address.is_empty() {
        return by_address;
    }
    pick(&|_, name| names(name, target))
}

/// The definitions the first matching tier selects: an exact address; a name or its last
/// `.` segment, ordinals aside; a hex prefix of a shape or skeleton.
fn resolve(defs: &[DefAt], target: &str) -> Vec<usize> {
    let addresses: Vec<String> = defs.iter().map(|d| address(&d.path, &d.def.name)).collect();
    let pairs = addresses
        .iter()
        .zip(defs)
        .map(|(a, d)| (a.as_str(), d.def.name.as_str()));
    let found = by_address_or_name(pairs, target);
    if !found.is_empty() || !is_hex_prefix(target) {
        return found;
    }
    let prefix = target.to_ascii_lowercase();
    (0..defs.len())
        .filter(|&i| {
            let d = &defs[i].def;
            d.shape.to_hex().starts_with(&prefix) || d.skeleton.to_hex().starts_with(&prefix)
        })
        .collect()
}

/// The failure of a `target` that names none of the definitions or several, these
/// addresses.
pub(crate) fn not_one(target: &str, found: &[String]) -> Error {
    Error::NotOne {
        target: target.to_string(),
        found: found.to_vec(),
    }
}

/// The one definition `target` names; [`Error::NotOne`] with the candidates when it names
/// none or several.
pub(crate) fn pick(defs: &[DefAt], target: &str) -> Result<usize, Error> {
    match resolve(defs, target).as_slice() {
        [one] => Ok(*one),
        found => Err(not_one(
            target,
            &found
                .iter()
                .map(|&m| address(&defs[m].path, &defs[m].def.name))
                .collect::<Vec<_>>(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three definitions, as (address, name): two named `run`, one of them the second of
    /// its name in its file, and a method `K.run`.
    const DEFS: [(&str, &str); 3] = [
        ("a.py:run", "run"),
        ("a.py:run#2", "run#2"),
        ("b.py:K.run", "K.run"),
    ];

    fn found(target: &str) -> Vec<usize> {
        by_address_or_name(DEFS.iter().copied(), target)
    }

    #[test]
    fn an_exact_address_is_the_first_tier() {
        assert_eq!(found("a.py:run"), [0]);
        assert_eq!(found("b.py:K.run"), [2]);
    }

    #[test]
    fn a_name_or_its_last_segment_finds_every_ordinal_and_an_ordinal_only_itself() {
        assert_eq!(found("run"), [0, 1, 2]);
        assert_eq!(found("run#2"), [1]);
        assert_eq!(found("K.run"), [2]);
        assert_eq!(found("nosuch"), Vec::<usize>::new());
    }

    #[test]
    fn not_one_holds_the_target_and_the_addresses_found() {
        let e = not_one("run", &["a.py:run".to_string()]);
        assert!(
            matches!(&e, Error::NotOne { target, found } if target == "run" && found == &["a.py:run"]),
            "{e:?}"
        );
    }
}
