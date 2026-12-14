//! The commit graph: every commit reachable from some tips, parents first.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap};

use crate::repo::{from_gix, to_gix};
use crate::{CommitId, Error, Folder, Repo, git_err};

/// One commit's place in the graph.
pub struct CommitInfo {
    pub id: CommitId,
    /// Parents present in the object store, in the commit's own order.
    pub parents: Vec<CommitId>,
    /// Seconds since the epoch, UTC. Only displayed: the committer's time when the
    /// author line cannot be read, and 0 when neither can.
    pub author_time: i64,
    /// Some parent is absent from the object store (a shallow clone's boundary).
    pub missing_parents: bool,
}

impl CommitInfo {
    /// The working folder's place: its only parent is its base, its author time is 0.
    pub(crate) fn of_folder(folder: &Folder) -> CommitInfo {
        CommitInfo {
            id: folder.id.clone(),
            parents: vec![folder.base.clone()],
            author_time: 0,
            missing_parents: false,
        }
    }
}

/// The commit's author time in seconds since the epoch; its committer's when the
/// author line, or the time on it, cannot be read; 0 when neither can. Read from the
/// header lines themselves (`author Name <email> seconds zone`), so that a line no
/// parser accepts costs only its own time.
fn author_time(commit: &gix::Commit) -> i64 {
    let header = |name: &[u8]| -> Option<i64> {
        for line in commit.data.split(|b| *b == b'\n') {
            if line.is_empty() {
                // The headers end at the first empty line.
                return None;
            }
            let Some(rest) = line.strip_prefix(name) else {
                continue;
            };
            let after_email = rest.iter().rposition(|b| *b == b'>')? + 1;
            let time = std::str::from_utf8(&rest[after_email..]).ok()?;
            return time.split_whitespace().next()?.parse().ok();
        }
        None
    };
    header(b"author ")
        .or_else(|| header(b"committer "))
        .unwrap_or(0)
}

impl Repo {
    /// Whether the commit is in the object store with every one of its parents.
    pub(crate) fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error> {
        let repo = self.local();
        let id = to_gix(&commit.0)?;
        if !repo.has_object(id) {
            return Ok(false);
        }
        let commit = repo
            .find_object(id)
            .map_err(git_err)?
            .try_into_commit()
            .map_err(git_err)?;
        Ok(commit.parent_ids().all(|p| repo.has_object(p.detach())))
    }

    /// Every commit reachable from `tips`, parents before children. Among commits that are
    /// ready at the same time, the one with the smaller id comes first. A commit whose
    /// author line cannot be parsed is walked all the same (see
    /// [`CommitInfo::author_time`]).
    ///
    /// The working folder's id, when it is a tip, is walked as its base and then the
    /// folder itself last: its only parent is the base, and its author time is 0.
    pub fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error> {
        if let Some(folder) = self.folder()
            && tips.contains(&folder.id)
        {
            let mut real: Vec<CommitId> =
                tips.iter().filter(|t| **t != folder.id).cloned().collect();
            real.push(folder.base.clone());
            let mut walked = self.walk(&real)?;
            walked.push(CommitInfo::of_folder(folder));
            return Ok(walked);
        }
        let repo = self.local();
        let mut index: HashMap<gix::ObjectId, usize> = HashMap::new();
        let mut infos: Vec<CommitInfo> = Vec::new();
        let mut parent_idx: Vec<Vec<gix::ObjectId>> = Vec::new();
        let mut pending: Vec<gix::ObjectId> = Vec::new();
        for tip in tips {
            let id = to_gix(&tip.0)?;
            if let Entry::Vacant(e) = index.entry(id) {
                e.insert(usize::MAX);
                pending.push(id);
            }
        }
        // Discovery: each commit is loaded once, with an explicit stack.
        while let Some(id) = pending.pop() {
            let commit = repo
                .find_object(id)
                .map_err(git_err)?
                .try_into_commit()
                .map_err(git_err)?;
            let author_time = author_time(&commit);
            let mut present = Vec::new();
            let mut missing = false;
            for p in commit.parent_ids() {
                let p = p.detach();
                if repo.has_object(p) {
                    if !present.contains(&p) {
                        present.push(p);
                    }
                    if let Entry::Vacant(e) = index.entry(p) {
                        e.insert(usize::MAX);
                        pending.push(p);
                    }
                } else {
                    missing = true;
                }
            }
            index.insert(id, infos.len());
            infos.push(CommitInfo {
                id: CommitId(from_gix(id)),
                parents: present.iter().map(|p| CommitId(from_gix(p))).collect(),
                author_time,
                missing_parents: missing,
            });
            parent_idx.push(present);
        }
        // Kahn's algorithm; the ready set is a heap on raw id bytes.
        let n = infos.len();
        let mut waiting: Vec<usize> = parent_idx.iter().map(Vec::len).collect();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (child, parents) in parent_idx.iter().enumerate() {
            for p in parents {
                children[index[p]].push(child);
            }
        }
        let mut ready: BinaryHeap<Reverse<(&[u8], usize)>> = (0..n)
            .filter(|&i| waiting[i] == 0)
            .map(|i| Reverse((infos[i].id.0.0.as_slice(), i)))
            .collect();
        let mut order = Vec::with_capacity(n);
        while let Some(Reverse((_, i))) = ready.pop() {
            order.push(i);
            for &c in &children[i] {
                waiting[c] -= 1;
                if waiting[c] == 0 {
                    ready.push(Reverse((infos[c].id.0.0.as_slice(), c)));
                }
            }
        }
        drop(ready);
        let mut slots: Vec<Option<CommitInfo>> = infos.into_iter().map(Some).collect();
        Ok(order
            .into_iter()
            .map(|i| slots[i].take().expect("each commit is emitted once"))
            .collect())
    }
}
