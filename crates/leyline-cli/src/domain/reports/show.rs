//! What `show` answers: one definition at a commit, its normalised text, its lineage, and
//! what the dependency half of its language gives it, or why it gives nothing.

use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_store::domain::lineage::LineageId;

/// The definition a target names at a commit, and what is known of it.
pub(crate) struct Shown {
    pub(crate) definition: DefAt,
    /// The name of the definition's language.
    pub(crate) language: &'static str,
    /// The definition's text as its language normalises it, identifiers kept.
    pub(crate) normalized: String,
    /// `None` while the history is not indexed.
    pub(crate) lineage: Option<LineageId>,
    pub(crate) for_def: ForDef,
}

/// What `show` has of the dependency half for its definition.
pub(crate) enum ForDef {
    /// The half, which has the definition, and what it says of it; the half holds the
    /// files the indexer was not shown.
    Has { half: Box<TreeDeps>, refs: ShowRefs },
    /// No half, and why.
    Without(Unavailable),
    /// The half was had and does not have the definition: an answer, not a failure.
    NotHeld,
    /// The working folder has no dependency half: it is not asked for.
    NotAsked,
}

/// What `show` says of a definition when the dependency half is there.
pub(crate) struct ShowRefs {
    /// 64 hex digits.
    pub(crate) meaning: String,
    /// The addresses of the definitions it refers to, in byte order.
    pub(crate) uses: Vec<String>,
    /// The outside symbols it refers to, in byte order.
    pub(crate) uses_outside: Vec<String>,
    /// The addresses of the definitions that refer to it, in byte order.
    pub(crate) used_by: Vec<String>,
    pub(crate) names: u32,
    pub(crate) unresolved: u32,
    /// Of `unresolved`, how many the index said were definitions of another name.
    pub(crate) distrusted: u32,
    /// Of `names`, how many the engine resolved itself where the index was wrong.
    pub(crate) recovered: u32,
    /// Whether the indexer was shown the definition's file: when not, `uses` and
    /// `used_by` are what was found, and may be missing some.
    pub(crate) covered: bool,
}

impl ForDef {
    /// What the half of the definition's language, or why there is none, gives the
    /// definition at `address`, in the file `path`.
    pub(crate) fn of(half: Result<TreeDeps, Unavailable>, address: &str, path: &str) -> ForDef {
        match half {
            Ok(tree) if tree.graph.id(address).is_none() => ForDef::NotHeld,
            Ok(tree) => ForDef::Has {
                refs: refs(&tree, address, path),
                half: Box::new(tree),
            },
            Err(why) => ForDef::Without(why),
        }
    }

    /// What the half says of the definition, when it has it.
    pub(crate) fn refs(&self) -> Option<&ShowRefs> {
        match self {
            ForDef::Has { refs, .. } => Some(refs),
            _ => None,
        }
    }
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
