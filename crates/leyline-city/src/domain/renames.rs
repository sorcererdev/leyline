//! Which files are one file under two paths. A file whose path changed between the
//! revisions is the same file at both, and is counted once.

use std::collections::{HashMap, HashSet};

use crate::domain::layout::{Def, Input};
use crate::domain::sentences::index;
use crate::domain::tree::kept;

/// Whether `def` is its file's own definition: the module whose address is its path.
fn is_file(def: &Def) -> bool {
    def.parent.is_none() && def.address == def.path
}

/// The pairs `(P, Q)` where the path `P` of `A` is the same file as the path `Q` of `B`:
/// a pair of `carried` goes from the file's own definition at `P` to its own at `Q`,
/// `P` is no file at `B` and `Q` none at `A`, and each path is joined once, by the first
/// pair of `carried` that names it. In `carried`'s order. `P` differs from `Q` because
/// `P` is no file at `B`.
pub(crate) fn renamed_files(input: &Input) -> Vec<(&str, &str)> {
    let a = index(&input.a);
    let b = index(&input.b);
    let paths =
        |defs: &'_ [Def]| -> HashSet<String> { defs.iter().map(|def| def.path.clone()).collect() };
    let (paths_a, paths_b) = (paths(&input.a), paths(&input.b));
    let mut taken_p = HashSet::new();
    let mut taken_q = HashSet::new();
    let mut out = Vec::new();
    for (was, now) in &input.carried {
        let own_at = |end: &HashMap<&str, &Def>, address: &str| {
            end.get(address).is_some_and(|def| is_file(def))
        };
        if !own_at(&a, was)
            || !own_at(&b, now)
            || paths_b.contains(was)
            || paths_a.contains(now)
            || taken_p.contains(was.as_str())
            || taken_q.contains(now.as_str())
        {
            continue;
        }
        taken_p.insert(was.as_str());
        taken_q.insert(now.as_str());
        out.push((was.as_str(), now.as_str()));
    }
    out
}

/// The number of files the command counted, with a renamed file counted once: its count
/// less one for each old path of a renamed file that it counted. With a path to look
/// within, it counted only the paths under it, so an old path outside is not taken off.
pub(crate) fn files_counted(input: &Input) -> u32 {
    let counted = renamed_files(input)
        .into_iter()
        .filter(|(was, _)| kept(input.within.as_deref(), was))
        .count();
    input.files.saturating_sub(counted as u32)
}
