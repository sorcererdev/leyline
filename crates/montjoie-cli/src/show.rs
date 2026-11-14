//! `montjoie show`.

use montjoie_history::DefAt;
use montjoie_lang::{Idents, address, by_name, normalized_text};

use crate::render::{DefJson, ShowJson, json, show_human};
use crate::{Failure, Indexed};

fn is_hex_prefix(s: &str) -> bool {
    s.len() >= 6 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The definitions the first matching tier selects: an exact address; a name or its last
/// `.` segment; a hex prefix of a shape or skeleton.
fn resolve<'a>(defs: &'a [DefAt], target: &str) -> Vec<&'a DefAt> {
    let by_address: Vec<_> = defs
        .iter()
        .filter(|d| address(&d.path, &d.def.name) == target)
        .collect();
    if !by_address.is_empty() {
        return by_address;
    }
    let by_name: Vec<_> = defs
        .iter()
        .filter(|d| {
            let name = d.def.name.as_str();
            !name.is_empty()
                && (name == target || name.rsplit('.').next().is_some_and(|last| last == target))
        })
        .collect();
    if !by_name.is_empty() || !is_hex_prefix(target) {
        return by_name;
    }
    let prefix = target.to_ascii_lowercase();
    defs.iter()
        .filter(|d| {
            d.def.shape.to_hex().starts_with(&prefix)
                || d.def.skeleton.to_hex().starts_with(&prefix)
        })
        .collect()
}

pub fn run(ix: Indexed, target: &str, as_json: bool) -> Result<String, Failure> {
    let found = resolve(&ix.defs, target);
    let d = match found.as_slice() {
        [] => {
            return Err(Failure {
                code: 2,
                message: format!("no definition matches {target}"),
            });
        }
        [one] => *one,
        many => {
            let mut message = format!("{target} matches {} definitions:", many.len());
            for m in many {
                message.push_str("\n  ");
                message.push_str(&address(&m.path, &m.def.name));
            }
            return Err(Failure { code: 2, message });
        }
    };
    let lang = by_name(&d.language).ok_or_else(|| Failure::error("unknown language"))?;
    let source = ix.repo.read_blob(&d.blob)?;
    let normalized = normalized_text(lang, &source, d.index as usize, Idents::Keep)
        .ok_or_else(|| Failure::error("definition is out of range"))?;
    let def = DefJson::new(d);
    if as_json {
        Ok(json(&ShowJson { def, normalized })?)
    } else {
        Ok(show_human(&def, &normalized))
    }
}
