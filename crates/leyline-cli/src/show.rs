//! `leyline show`, and the resolution of a target that `lineage` shares.

use sorcerer_leyline_deps::{DefId, TreeDeps, Unavailable};
use sorcerer_leyline_history::DefAt;
use sorcerer_leyline_lang::{Idents, address, by_name, normalized_text};
use sorcerer_leyline_store::LineageId;

use crate::cli::failure::Failure;
use crate::cli::render::{DefJson, DepLanguageJson, ShowJson, ShowRefs, clean, json, show_human};
use crate::deps::{
    DepsArgs, DepsFile, Without, human_line, language_half, needed, note, ok_json,
    unavailable_json, without_json,
};
use crate::env::Indexed;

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
pub fn by_address_or_name<'a>(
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
/// addresses: exit code 2 with the candidates.
pub fn not_one(target: &str, found: &[String]) -> Failure {
    if found.is_empty() {
        return Failure {
            code: 2,
            message: format!("no definition matches {}", clean(target)),
        };
    }
    let mut message = format!("{} matches {} definitions:", clean(target), found.len());
    for address in found {
        message.push_str("\n  ");
        message.push_str(&clean(address));
    }
    Failure { code: 2, message }
}

/// The one definition `target` names; exit code 2 with the candidates when it names none
/// or several.
pub fn pick(defs: &[DefAt], target: &str) -> Result<usize, Failure> {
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

/// What `show` has of the dependency half for its definition.
enum ForDef {
    /// The half, which has the definition.
    Has(Box<TreeDeps>),
    /// No half, and why.
    Without(Unavailable),
    /// The half was had and does not have the definition: an answer, not a failure.
    NotHeld,
    /// The working folder has no dependency half: it is not asked for.
    NotAsked,
}

/// The reason given for [`ForDef::NotAsked`].
const NOT_ASKED: &str = "not asked for the working folder: ask users and uses";

/// The reason given for [`ForDef::NotHeld`].
const NOT_HELD: &str = "the definition is not in the dependency half of its commit";

impl ForDef {
    /// What the half of the definition's language, or why there is none, gives the
    /// definition at `address`.
    fn of(half: Result<TreeDeps, Unavailable>, address: &str) -> ForDef {
        match half {
            Ok(tree) if tree.graph.id(address).is_none() => ForDef::NotHeld,
            Ok(tree) => ForDef::Has(Box::new(tree)),
            Err(why) => ForDef::Without(why),
        }
    }

    /// The language's JSON entry: `unavailable` with [`NOT_HELD`] when not held.
    fn json(&self, language: &str) -> DepLanguageJson {
        match self {
            ForDef::Has(tree) => ok_json(language, tree),
            ForDef::Without(why) => unavailable_json(language, why),
            ForDef::NotHeld => without_json(language, "unavailable", NOT_HELD.to_string()),
            ForDef::NotAsked => without_json(language, "unavailable", NOT_ASKED.to_string()),
        }
    }

    /// The line said instead of what the definition uses, when it is not had.
    fn line(&self) -> String {
        match self {
            ForDef::Has(_) => String::new(),
            ForDef::Without(why @ Unavailable::NotStored) => format!(
                "{}; run leyline show --deps, or leyline index --deps REV",
                why.reason()
            ),
            ForDef::Without(why) => why.reason(),
            ForDef::NotHeld => NOT_HELD.to_string(),
            ForDef::NotAsked => NOT_ASKED.to_string(),
        }
    }
}

/// `show`: the definition `target` names at the commit `at` (as written), and, from the
/// dependency half of its language at the commit, what it uses and what uses it. The
/// indexer runs only when `deps.run` (`--deps`), and then the half is needed: when it
/// cannot be had, the command fails. A half that does not have the definition is an
/// answer: unavailable for it, with the reason, and the command succeeds. The human
/// output begins with the note of the files the half does not cover, when there are
/// any, and ends with the language's `Dependencies:` line, as `diff` writes it.
pub fn run(
    ix: Indexed,
    target: &str,
    at: &str,
    as_json: bool,
    deps: &DepsArgs,
) -> Result<String, Failure> {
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
    let half = if ix.env.repo.folder().is_some() {
        ForDef::NotAsked
    } else {
        let half = language_half(
            &ix.env,
            &mut DepsFile::new(&ix.env),
            &ix.commit,
            lang,
            deps,
            None,
            &[],
            None,
        )?;
        let half = if deps.run {
            needed(lang.name, at, Without::LeaveOutDeps, half)?
        } else {
            half
        };
        ForDef::of(half, &def.address)
    };
    let refs = match &half {
        ForDef::Has(tree) => Some(refs(tree, &def.address, &def.path)),
        _ => None,
    };
    let dependency_half = half.json(lang.name);
    if as_json {
        return Ok(json(&ShowJson {
            def,
            normalized,
            lineage,
            covered: refs.as_ref().map(|r| r.covered),
            meaning: refs.as_ref().map(|r| r.meaning.clone()),
            uses: refs.as_ref().map(|r| r.uses.clone()),
            uses_outside: refs.as_ref().map(|r| r.uses_outside.clone()),
            used_by: refs.as_ref().map(|r| r.used_by.clone()),
            names: refs.as_ref().map(|r| r.names),
            unresolved: refs.as_ref().map(|r| r.unresolved),
            distrusted: refs.as_ref().map(|r| r.distrusted),
            recovered: refs.as_ref().map(|r| r.recovered),
            dependency_half,
            folder: ix.env.folder_keys(),
        })?);
    }
    let line = half.line();
    let mut out = match &half {
        ForDef::Has(tree) => note(at, tree).unwrap_or_default(),
        _ => String::new(),
    };
    out += &show_human(
        &def,
        &normalized,
        lineage.as_deref(),
        refs.as_ref().ok_or(line.as_str()),
    );
    out.push_str(&human_line(&dependency_half));
    Ok(out)
}

/// What the definition at `address`, which `tree` has, refers to and what refers to it,
/// and whether its file, `path`, is covered.
fn refs(tree: &TreeDeps, address: &str, path: &str) -> ShowRefs {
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
        covered: !tree.not_covered.iter().any(|f| f.path == path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::IndexerId;

    /// A half that was had and holds no definition: from the binary this cannot be
    /// reached (the half holds every definition of its language's files), so the
    /// classification is checked here.
    #[test]
    fn show_deps_for_a_definition_outside_the_half_succeeds() {
        let indexer = IndexerId {
            name: "scip-x".to_string(),
            version: "1.0".to_string(),
            mode: "isolated".to_string(),
        };
        let had = Ok(TreeDeps::empty("lang", indexer));
        // Needed (`--deps`), a half that was had is never a failure.
        let half = match needed("lang", "HEAD", Without::LeaveOutDeps, had) {
            Ok(half) => half,
            Err(f) => panic!("a failure: {}", f.message),
        };
        let for_def = ForDef::of(half, "a.x:f");
        assert!(matches!(for_def, ForDef::NotHeld));
        let entry = for_def.json("lang");
        assert_eq!(entry.status, "unavailable");
        assert_eq!(entry.reason.as_deref(), Some(NOT_HELD));
        assert_eq!(entry.indexer, None);
        assert_eq!(for_def.line(), NOT_HELD);
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang: the definition is not in the dependency half of its commit.\n"
        );
    }
}
