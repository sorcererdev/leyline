//! Where the working folder's text comes from, and what says it may have changed: the
//! disk, watched where the engine looks and nowhere else.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use notify::event::{AccessKind, MetadataKind, ModifyKind};
use notify::{
    Config, Event, EventKind, EventKindMask, PathOp, RecommendedWatcher, Watcher, WatcherKind,
};
use sorcerer_leyline_history::{CommitId, Folder, Options, Repo};

use crate::{Env, Failure, render};

/// Where the working folder's text comes from, and what says it may have changed.
pub(crate) trait Source {
    /// The folder as this source has it, read against `base`.
    fn read(
        &mut self,
        repo: &Repo,
        base: &CommitId,
        options: &Options,
    ) -> Result<Folder, sorcerer_leyline_history::Error>;
    /// Waits until something may have changed and `quiet` has then passed with
    /// nothing more; false when `stop` was set first.
    fn changed(&mut self, quiet: Duration, stop: &AtomicBool) -> bool;
}

/// How often a wait looks whether it was asked to stop.
const LOOK: Duration = Duration::from_millis(100);

/// The suffixes of the files SQLite keeps beside a database.
const BESIDE: [&str; 4] = ["", "-wal", "-shm", "-journal"];

/// The disk: the only source. What counts is what a watch of these places would hear:
/// the directories the engine's last walk entered, each without its subdirectories; and,
/// whatever the walk found, the root of the working tree and the shared `info`
/// directory, each without its subdirectories, this worktree's `HEAD`, the shared
/// `packed-refs`, the engine's ignore file, and everything under the shared `refs`.
///
/// How it is heard depends on notify's backend, read at run time. Where the backend
/// keeps few places apart (FSEvents), the working tree is watched once with its
/// subdirectories, and an event counts only when [`Places`] says such a watch would have
/// heard it. Elsewhere each of those directories is watched on its own. On both, an event
/// counts only by [`Places`], and then not when it is the engine's own doing.
pub(crate) struct Disk {
    watcher: RecommendedWatcher,
    heard: Receiver<notify::Result<Event>>,
    /// The root of the working tree when it is watched once with its subdirectories.
    whole: Option<PathBuf>,
    /// What a watch of the places would hear: the filter.
    places: Places,
    /// The places watched whatever the walk finds, which the walk's watches leave alone.
    kept: BTreeSet<PathBuf>,
    /// The walked directories that have a watch of their own, when the tree is not
    /// watched whole.
    watched: BTreeSet<PathBuf>,
    /// What is heard and dropped: the engine's own files and git's locks.
    own: Own,
    /// Something may have changed that no event will say: a directory newly watched may
    /// have changed between the walk that found it and the watch.
    pending: bool,
    /// Whether a watch that failed has been said, which is said once.
    said: bool,
}

/// The places whose changes count, and what a watch of them would hear.
#[derive(Default)]
struct Places {
    /// Directories watched without their subdirectories whatever the walk found.
    fixed: BTreeSet<PathBuf>,
    /// The directories the last walk entered, watched without their subdirectories.
    walked: BTreeSet<PathBuf>,
    /// Single files.
    files: BTreeSet<PathBuf>,
    /// Places watched with everything under them.
    trees: Vec<PathBuf>,
}

impl Places {
    /// Whether a watch of these places would hear a change at `path`: a watched
    /// directory itself or what is directly in it, a watched file, or anything under a
    /// place watched with its subdirectories.
    fn hears(&self, path: &Path) -> bool {
        let dir = |p: &Path| self.fixed.contains(p) || self.walked.contains(p);
        dir(path)
            || path.parent().is_some_and(dir)
            || self.files.contains(path)
            || self.trees.iter().any(|tree| path.starts_with(tree))
    }
}

/// The files the engine writes, and the git directories, whose locks are dropped.
struct Own {
    store: PathBuf,
    deps: PathBuf,
    deps_dir: PathBuf,
    git_dirs: Vec<PathBuf>,
}

/// `path` with its directory's links resolved, when that directory is there; as given
/// otherwise, made absolute.
fn resolved(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match (absolute.parent(), absolute.file_name()) {
        (Some(dir), Some(name)) => dir
            .canonicalize()
            .map_or_else(|_| absolute.clone(), |dir| dir.join(name)),
        _ => absolute,
    }
}

impl Own {
    fn of(env: &Env) -> Own {
        let repo = &env.repo;
        Own {
            store: resolved(&env.store_path),
            deps: resolved(&env.deps_path()),
            deps_dir: env
                .deps_dir()
                .canonicalize()
                .unwrap_or_else(|_| env.deps_dir()),
            git_dirs: vec![repo.git_dir(), repo.common_dir()],
        }
    }

    /// Whether what is heard at `path` is the engine's own doing or a lock of git's.
    fn drops(&self, path: &Path) -> bool {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with(".lock") && self.git_dirs.iter().any(|d| path.starts_with(d)) {
            return true;
        }
        let beside = |file: &Path| {
            BESIDE.iter().any(|suffix| {
                let mut with = file.as_os_str().to_owned();
                with.push(suffix);
                path == with
            })
        };
        if beside(&self.store) || beside(&self.deps) {
            return true;
        }
        // The trees the dependency half exports for the indexer, and their scratch.
        path.strip_prefix(&self.deps_dir)
            .ok()
            .and_then(|rest| rest.components().next())
            .and_then(|first| first.as_os_str().to_str())
            .is_some_and(|first| first.starts_with("export-") || first.starts_with("scratch-"))
    }
}

/// Whether an event says nothing of a change: a file read, or its time of access.
fn idle(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Access(AccessKind::Open(_) | AccessKind::Read | AccessKind::Any)
            | EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime))
    )
}

impl Disk {
    /// Watches the places that count whatever the walk finds, for the repository and the
    /// store of `env`, and the engine's ignore file, `ignore_file`: the working tree once
    /// with its subdirectories where notify's backend is FSEvents.
    pub(crate) fn new(env: &Env, ignore_file: Option<&Path>) -> Result<Disk, Failure> {
        let (tx, heard) = channel();
        let config = Config::default().with_event_kinds(EventKindMask::CORE);
        let watcher = RecommendedWatcher::new(tx, config)
            .map_err(|e| Failure::error(format!("cannot watch the working folder: {e}")))?;
        let whole = RecommendedWatcher::kind() == WatcherKind::Fsevent;
        let repo = &env.repo;
        let (git_dir, common) = (repo.git_dir(), repo.common_dir());
        let root = repo.work_dir();
        let ignore_file = ignore_file.map(resolved);
        let places = Places {
            fixed: root.iter().cloned().chain([common.join("info")]).collect(),
            walked: BTreeSet::new(),
            files: [git_dir.join("HEAD"), common.join("packed-refs")]
                .into_iter()
                .chain(ignore_file.clone())
                .collect(),
            trees: vec![common.join("refs")],
        };
        // The directories of the single files are watched, so that a file replaced by
        // another is still heard.
        let mut ops = vec![
            PathOp::watch_non_recursive(&git_dir),
            PathOp::watch_non_recursive(&common),
            PathOp::watch_recursive(common.join("refs")),
            PathOp::watch_non_recursive(common.join("info")),
        ];
        ops.extend(
            ignore_file
                .as_deref()
                .and_then(Path::parent)
                .filter(|dir| dir.is_dir())
                .map(PathOp::watch_non_recursive),
        );
        let whole = root.filter(|_| whole);
        match &whole {
            // A place in the tree is heard through the tree's watch.
            Some(root) => {
                ops.retain(|op| !op.as_path().starts_with(root));
                ops.insert(0, PathOp::watch_recursive(root));
            }
            None => ops.extend(repo.work_dir().map(PathOp::watch_non_recursive)),
        }
        let mut disk = Disk {
            watcher,
            heard,
            whole,
            places,
            kept: ops.iter().map(|op| op.as_path().to_path_buf()).collect(),
            watched: BTreeSet::new(),
            own: Own::of(env),
            pending: false,
            said: false,
        };
        disk.apply(ops);
        Ok(disk)
    }

    /// Applies `ops` in order, going on past one that fails: the paths of the watches
    /// that could not be made. A directory that is gone is passed over; another failure
    /// is said once on stderr, and after the system's limit on watches is reached no
    /// more watches are asked for.
    fn apply(&mut self, mut ops: Vec<PathOp>) -> BTreeSet<PathBuf> {
        let mut failed = BTreeSet::new();
        while !ops.is_empty() {
            let Err(e) = self.watcher.update_paths(std::mem::take(&mut ops)) else {
                break;
            };
            ops = e.remaining;
            let limit = matches!(e.source.kind, notify::ErrorKind::MaxFilesWatch);
            match e.origin {
                // A watch that is gone needs no unwatching.
                Some(op) if !matches!(op, PathOp::Watch(..)) => {}
                Some(op) => {
                    let path = op.into_path();
                    if path.exists() {
                        self.say(&path, &e.source);
                    }
                    failed.insert(path);
                }
                None => {
                    self.say(Path::new("the working folder"), &e.source);
                    break;
                }
            }
            if limit {
                for op in ops.extract_if(.., |op| matches!(op, PathOp::Watch(..))) {
                    failed.insert(op.into_path());
                }
            }
        }
        failed
    }

    /// Says, once in a run, that a watch could not be made.
    fn say(&mut self, path: &Path, error: &notify::Error) {
        if !self.said {
            self.said = true;
            let shown = render::clean(&path.display().to_string());
            eprintln!(
                "leyline: cannot watch {shown}: {}",
                render::clean(&error.to_string())
            );
        }
    }

    /// Takes the directories of a walk of the working tree at `root`, `walked` as
    /// [`Folder::walked`] gives them, as those whose changes count. Unless the tree is
    /// watched whole, watches them, and no longer those of the walk before that this walk
    /// did not enter.
    fn walked(&mut self, root: &Path, walked: &[String]) {
        let wanted: BTreeSet<PathBuf> = walked
            .iter()
            .map(|rel| {
                if rel.is_empty() {
                    root.to_path_buf()
                } else {
                    root.join(rel)
                }
            })
            .filter(|dir| !self.places.fixed.contains(dir))
            .collect();
        if self.whole.is_none() {
            self.watch_apart(&wanted);
        }
        self.places.walked = wanted;
    }

    /// Watches each of `wanted` without its subdirectories, and no longer the directories
    /// watched so that are not among them.
    fn watch_apart(&mut self, wanted: &BTreeSet<PathBuf>) {
        let wanted: BTreeSet<PathBuf> = wanted.difference(&self.kept).cloned().collect();
        let wanted = &wanted;
        let gone: Vec<PathBuf> = self.watched.difference(wanted).cloned().collect();
        let new: Vec<PathBuf> = wanted.difference(&self.watched).cloned().collect();
        if gone.is_empty() && new.is_empty() {
            return;
        }
        let ops = gone
            .iter()
            .map(PathOp::unwatch)
            .chain(new.iter().map(PathOp::watch_non_recursive))
            .collect();
        let failed = self.apply(ops);
        self.pending |= !new.is_empty();
        self.watched = wanted.difference(&failed).cloned().collect();
    }

    /// Whether what was heard may be a change: an error of the watch, an event without
    /// paths, or one with a path that a watch of the places would hear and that is not
    /// the engine's own or a lock of git's.
    fn counts(&self, heard: &notify::Result<Event>) -> bool {
        match heard {
            Err(_) => true,
            Ok(event) if idle(&event.kind) => false,
            Ok(event) => {
                event.paths.is_empty()
                    || event
                        .paths
                        .iter()
                        .any(|p| self.places.hears(p) && !self.own.drops(p))
            }
        }
    }

    /// The next thing heard that counts, within `within`: `Some(true)` for one,
    /// `Some(false)` for none, `None` when nothing more can be heard.
    fn hear(&self, within: Duration) -> Option<bool> {
        match self.heard.recv_timeout(within) {
            Ok(heard) => Some(self.counts(&heard)),
            Err(RecvTimeoutError::Timeout) => Some(false),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}

impl Source for Disk {
    fn read(
        &mut self,
        repo: &Repo,
        base: &CommitId,
        options: &Options,
    ) -> Result<Folder, sorcerer_leyline_history::Error> {
        let folder = Folder::read(repo, base, options)?;
        if let Some(root) = repo.work_dir() {
            self.walked(&root, folder.walked());
        }
        Ok(folder)
    }

    fn changed(&mut self, quiet: Duration, stop: &AtomicBool) -> bool {
        // What was heard while the last answer was made is still in the channel.
        let mut heard = std::mem::take(&mut self.pending);
        while !heard {
            if stop.load(Ordering::SeqCst) {
                return false;
            }
            match self.hear(LOOK) {
                Some(counts) => heard = counts,
                None => return false,
            }
        }
        let mut last = Instant::now();
        loop {
            if stop.load(Ordering::SeqCst) {
                return false;
            }
            let left = quiet.saturating_sub(last.elapsed());
            if left.is_zero() {
                return true;
            }
            match self.hear(left.min(LOOK)) {
                Some(true) => last = Instant::now(),
                Some(false) => {}
                None => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Own, Places};

    /// The places of a working tree at `/w` whose walk entered the root, `src` and
    /// `src/deep`, and not `build`.
    fn places() -> Places {
        let set = |paths: &[&str]| paths.iter().map(PathBuf::from).collect();
        Places {
            fixed: set(&["/w", "/w/.git/info"]),
            walked: set(&["/w/src", "/w/src/deep"]),
            files: set(&["/w/.git/HEAD", "/w/.git/packed-refs"]),
            trees: vec![PathBuf::from("/w/.git/refs")],
        }
    }

    #[test]
    fn a_file_directly_in_a_walked_directory_is_heard() {
        let places = places();
        for path in [
            "/w/src/a.src",
            "/w/src/deep/b.src",
            "/w/top.src",
            "/w/.git/info/exclude",
        ] {
            assert!(places.hears(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn a_new_directory_directly_in_a_walked_directory_is_heard() {
        assert!(places().hears(Path::new("/w/src/fresh")));
    }

    #[test]
    fn head_packed_refs_and_what_is_under_refs_are_heard() {
        let places = places();
        for path in [
            "/w/.git/HEAD",
            "/w/.git/packed-refs",
            "/w/.git/refs/heads/main",
            "/w/.git/refs/heads/topic/one",
        ] {
            assert!(places.hears(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn what_no_watch_of_the_places_would_hear_is_not() {
        let places = places();
        for path in [
            // Two levels down in a directory the walk did not enter.
            "/w/build/out/gen.src",
            "/w/src/fresh/inner/c.src",
            "/w/.git/objects/ab/cdef",
            "/w/.git/index",
            "/w/.git/ORIG_HEAD",
            "/elsewhere/a.src",
            "/",
        ] {
            assert!(!places.hears(Path::new(path)), "{path}");
        }
    }

    fn own() -> Own {
        Own {
            store: PathBuf::from("/w/data/s.db"),
            deps: PathBuf::from("/w/data/s.deps.db"),
            deps_dir: PathBuf::from("/w/data"),
            git_dirs: vec![PathBuf::from("/w/.git")],
        }
    }

    #[test]
    fn the_engine_s_own_files_and_git_s_locks_are_dropped() {
        let own = own();
        for path in [
            "/w/data/s.db",
            "/w/data/s.db-wal",
            "/w/data/s.db-shm",
            "/w/data/s.db-journal",
            "/w/data/s.deps.db",
            "/w/data/s.deps.db-wal",
            "/w/data/export-abc",
            "/w/data/export-edited-abc/m.src",
            "/w/data/scratch-abc/x",
            "/w/.git/index.lock",
            "/w/.git/refs/heads/main.lock",
        ] {
            assert!(own.drops(&PathBuf::from(path)), "{path}");
        }
    }

    #[test]
    fn everything_else_counts() {
        let own = own();
        for path in [
            "/w/data/s.db.old",
            "/w/data/notes.src",
            "/w/data/exported",
            "/w/src/a.lock",
            "/w/.git/HEAD",
            "/w/.git/index",
            "/w/.git/refs/heads/main",
        ] {
            assert!(!own.drops(&PathBuf::from(path)), "{path}");
        }
    }
}
