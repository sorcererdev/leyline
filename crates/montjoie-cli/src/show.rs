//! `montjoie show`, and the resolution of a target that `lineage` shares.

use montjoie_deps::{DefId, TreeDeps, Unavailable};
use montjoie_history::DefAt;
use montjoie_lang::{Idents, address, by_name, normalized_text};
use montjoie_store::LineageId;

use crate::deps::{DepsArgs, DepsFile, human_line, language_half, language_json};
use crate::render::{DefJson, ShowJson, ShowRefs, clean, json, show_human};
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

/// `show`: the definition `target` names at the commit, and, from the dependency half
/// of its language at the commit, what it uses and what uses it. The indexer runs only
/// when `deps.run` (`--deps`). A half that does not have the definition is unavailable
/// for it, with the reason. The human output ends with the language's `Dependencies:`
/// line, as `diff` writes it.
pub fn run(ix: Indexed, target: &str, as_json: bool, deps: &DepsArgs) -> Result<String, Failure> {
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
    let half = language_half(
        &ix.env,
        &mut DepsFile::new(&ix.env),
        &ix.commit,
        lang,
        deps,
        None,
    )?;
    let half = match half {
        Ok(tree) if tree.graph.id(&def.address).is_none() => Err(Unavailable::Local {
            reason: "the definition is not in the dependency half of its commit".to_string(),
        }),
        other => other,
    };
    let refs = half.as_ref().ok().map(|tree| refs(tree, &def.address));
    let dependency_half = language_json(lang.name, &half);
    if as_json {
        return Ok(json(&ShowJson {
            def,
            normalized,
            lineage,
            meaning: refs.as_ref().map(|r| r.meaning.clone()),
            uses: refs.as_ref().map(|r| r.uses.clone()),
            uses_outside: refs.as_ref().map(|r| r.uses_outside.clone()),
            used_by: refs.as_ref().map(|r| r.used_by.clone()),
            names: refs.as_ref().map(|r| r.names),
            unresolved: refs.as_ref().map(|r| r.unresolved),
            distrusted: refs.as_ref().map(|r| r.distrusted),
            recovered: refs.as_ref().map(|r| r.recovered),
            dependency_half,
        })?);
    }
    let line = match &half {
        Ok(_) => String::new(),
        Err(why @ Unavailable::NotStored) => format!(
            "{}; run montjoie show --deps, or montjoie index --deps REV",
            why.reason()
        ),
        Err(why) => why.reason(),
    };
    let mut out = show_human(
        &def,
        &normalized,
        lineage.as_deref(),
        refs.as_ref().ok_or(line.as_str()),
    );
    out.push_str(&human_line(&dependency_half));
    Ok(out)
}

/// What the definition at `address`, which `tree` has, refers to and what refers to it.
fn refs(tree: &TreeDeps, address: &str) -> ShowRefs {
    let g = &tree.graph;
    let id = g.id(address).expect("the half has the definition") as usize;
    let addresses = |ids: &[DefId]| -> Vec<String> {
        let mut out: Vec<String> = ids
            .iter()
            .map(|&i| g.defs[i as usize].address.clone())
            .collect();
        out.sort();
        out
    };
    let mut uses_outside = g.outside[id].clone();
    uses_outside.sort();
    ShowRefs {
        meaning: tree.meanings[id].to_hex(),
        uses: addresses(&g.uses[id]),
        uses_outside,
        used_by: addresses(&g.used_by[id]),
        names: g.names[id].names,
        unresolved: g.names[id].unresolved,
        distrusted: g.names[id].distrusted,
        recovered: g.names[id].recovered,
    }
}
