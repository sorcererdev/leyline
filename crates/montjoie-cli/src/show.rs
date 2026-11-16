//! `montjoie show`, and the resolution of a target that `lineage` shares.

use montjoie_history::DefAt;
use montjoie_lang::{Idents, address, by_name, normalized_text};
use montjoie_store::LineageId;

use crate::render::{DefJson, ShowJson, clean, json, show_human};
use crate::{Failure, Indexed};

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

/// The definitions the first matching tier selects: an exact address; a name or its last
/// `.` segment, ordinals aside; a hex prefix of a shape or skeleton.
fn resolve(defs: &[DefAt], target: &str) -> Vec<usize> {
    let pick = |keep: &dyn Fn(&DefAt) -> bool| -> Vec<usize> {
        (0..defs.len()).filter(|&i| keep(&defs[i])).collect()
    };
    let by_address = pick(&|d| address(&d.path, &d.def.name) == target);
    if !by_address.is_empty() {
        return by_address;
    }
    let by_name = pick(&|d| names(&d.def.name, target));
    if !by_name.is_empty() || !is_hex_prefix(target) {
        return by_name;
    }
    let prefix = target.to_ascii_lowercase();
    pick(&|d| {
        d.def.shape.to_hex().starts_with(&prefix) || d.def.skeleton.to_hex().starts_with(&prefix)
    })
}

/// The one definition `target` names; exit code 2 with the candidates when it names none
/// or several.
pub fn pick(defs: &[DefAt], target: &str) -> Result<usize, Failure> {
    let found = resolve(defs, target);
    match found.as_slice() {
        [] => Err(Failure {
            code: 2,
            message: format!("no definition matches {}", clean(target)),
        }),
        [one] => Ok(*one),
        many => {
            let mut message = format!("{} matches {} definitions:", clean(target), many.len());
            for &m in many {
                let m = &defs[m];
                message.push_str("\n  ");
                message.push_str(&clean(&address(&m.path, &m.def.name)));
            }
            Err(Failure { code: 2, message })
        }
    }
}

pub fn run(ix: Indexed, target: &str, as_json: bool) -> Result<String, Failure> {
    let d = &ix.defs[pick(&ix.defs, target)?];
    let lineage = ix
        .lineages
        .as_ref()
        .and_then(|l| l.get(&(d.path.clone(), d.index)))
        .map(LineageId::to_hex);
    let lang = by_name(&d.language).ok_or_else(|| Failure::error("unknown language"))?;
    let source = ix.env.repo.read_blob(&d.blob)?;
    let normalized = normalized_text(lang, &source, d.index as usize, Idents::Keep)
        .ok_or_else(|| Failure::error("definition is out of range"))?;
    let def = DefJson::new(d);
    if as_json {
        Ok(json(&ShowJson {
            def,
            normalized,
            lineage,
        })?)
    } else {
        Ok(show_human(&def, &normalized, lineage.as_deref()))
    }
}
