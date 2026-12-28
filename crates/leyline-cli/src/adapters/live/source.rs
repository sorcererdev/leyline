//! Where the working folder's text comes from, and what says it may have changed: the
//! disk, watched where the engine looks and nowhere else.
//!
//! What [`Disk`] keeps of its watches, and when each changes:
//!
//! | Field     | What it holds                                         | When it changes |
//! |-----------|-------------------------------------------------------|-----------------|
//! | `whole`   | the root, when the tree is watched once, whole        | never, once made |
//! | `kept`    | the places watched whatever the walk finds            | never, once made |
//! | `watched` | the walked directories with a watch of their own      | at each good reading; emptied when a directory goes, events are lost, or the wide watch ends |
//! | `wide`    | whether the root is watched with its subdirectories   | set by a reading that failed; cleared by the next good one |
//! | `pending` | whether a directory newly watched may hold a change no event will say | set by a reading that watched one; cleared by the next wait |
//! | `lost`    | why the disk can no longer follow the folder          | set once, when the system's limit refuses a walked directory |

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use notify::event::{AccessKind, MetadataKind, ModifyKind, RenameMode};
use notify::{
    Config, Event, EventKind, EventKindMask, PathOp, RecommendedWatcher, Watcher, WatcherKind,
};
use sorcerer_leyline_history::{CommitId, Folder, Options, Repo};

use super::bell::LOOK;
use crate::adapters::env::{Env, resolved};
use crate::cli::failure::Failure;
use crate::cli::render;

/// Where the working folder's text comes from, and what says it may have changed.
pub(crate) trait Source {
    /// The folder as this source has it, read against `base`.
    fn read(
        &mut self,
        repo: &Repo,
        base: &CommitId,
        options: &Options,
    ) -> Result<Folder, sorcerer_leyline_history::Error>;
    /// Waits until something may have changed and then `quiet` has passed with nothing
    /// more, or `ceiling` since the first thing heard, whichever comes first: `Ok(true)`.
    /// `Ok(false)` when `rung`, the bell's ring, was set first. Why this source can no
    /// longer follow the folder, as a message without `leyline: `, when it cannot.
    fn changed(
        &mut self,
        quiet: Duration,
        ceiling: Duration,
        rung: &AtomicBool,
    ) -> Result<bool, String>;
}

/// The suffixes of the files SQLite keeps beside a database.
const BESIDE: [&str; 4] = ["", "-wal", "-shm", "-journal"];

/// The disk: the only source. What counts is what a watch of these places would hear:
/// the directories the engine's last walk entered, each without its subdirectories; and,
/// whatever the walk found, the root of the working tree and the shared `info`
/// directory, each without its subdirectories, this worktree's `HEAD`, the shared
/// `packed-refs`, the engine's ignore file, and everything under the shared `refs`.
///
/// How it is heard depends on notify's backend, read at run time. Where the backend
/// watches a tree natively (FSEvents, Windows'), the working tree is watched once with
/// its subdirectories, and an event counts only when [`Places`] says such a watch would have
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
    /// Whether the tree, not watched whole, is watched with its subdirectories while no
    /// reading has a walk to watch: after a reading that failed.
    wide: bool,
    /// What is heard and dropped: the engine's own files and git's locks.
    own: Own,
    /// Something may have changed that no event will say: a directory newly watched may
    /// have changed between the walk that found it and the watch.
    pending: bool,
    /// Whether a watch that failed has been said, which is said once.
    said: bool,
    /// Why the disk can no longer follow the folder: the system's limit on watches
    /// refused a directory a good reading walked.
    lost: Option<String>,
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
    /// The root of the working tree while no reading has a walk to judge by, before the
    /// first and after one that failed: everything under it counts.
    open: Option<PathBuf>,
}

impl Places {
    /// Whether a watch of these places would hear a change at `path`: a watched
    /// directory itself or what is directly in it, a watched file, or anything under a
    /// place watched with its subdirectories.
    fn hears(&self, path: &Path) -> bool {
        let dir = |p: &Path| self.fixed.contains(p) || self.walked.contains(p);
        self.open
            .as_ref()
            .is_some_and(|root| path.starts_with(root))
            || dir(path)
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

impl Own {
    fn of(env: &Env) -> Own {
        let repo = &env.repo;
        Own {
            store: resolved(&env.store_path),
            deps: resolved(&env.deps_path()),
            deps_dir: resolved(&env.deps_dir()),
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
        // What the dependency half makes for a tree: the trees it exports for the
        // indexer, their scratch, and the tree's lock; and whatever lies under them.
        path.strip_prefix(&self.deps_dir)
            .ok()
            .and_then(|rest| rest.components().next())
            .and_then(|first| first.as_os_str().to_str())
            .is_some_and(sorcerer_leyline_deps::made_for_a_tree)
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

/// Whether `event` says only that the data of folders themselves changed, which the
/// engine never reads: the event is a modification of no stated kind
/// (`Modify(ModifyKind::Any)`), and each of its paths is a folder, not a link, that can
/// still be listed, and is not under `open`, the root while no reading has a walk to
/// judge by.
///
/// A backend that watches a tree may say, besides each change inside a folder, that the
/// folder itself was modified: its time of last write moved. What changed inside comes as
/// its own events, which the places judge. Some backends say so with this kind alone, for
/// a file's change as well; so the path is asked of the file system when the event is
/// judged: a path that is gone by then, a link, a file, or a folder that can no longer be
/// listed (its rights changed, and a reading would now fail) is not passed over. Before a
/// good reading, or after one that failed, nothing is passed over this way: a folder
/// whose rights were given back must be read again.
fn only_folders_themselves(event: &Event, open: Option<&Path>) -> bool {
    matches!(event.kind, EventKind::Modify(ModifyKind::Any))
        && !event.paths.is_empty()
        && event.paths.iter().all(|path| {
            !open.is_some_and(|root| path.starts_with(root))
                && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
                && std::fs::read_dir(path).is_ok()
        })
}

/// How the places are heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hearing {
    /// The working tree watched once with its subdirectories, what counts filtered.
    Whole,
    /// Each directory watched on its own, without its subdirectories.
    Apart,
}

impl Hearing {
    /// The way notify's backend, read at run time, is heard best.
    fn of_backend() -> Hearing {
        Hearing::of_kind(RecommendedWatcher::kind())
    }

    /// The way the backend `kind` is heard best: whole where it watches a tree natively
    /// (FSEvents, and Windows' backend, under which a watched directory cannot be renamed
    /// while a directory under it holds a watch of its own); apart elsewhere.
    fn of_kind(kind: WatcherKind) -> Hearing {
        if matches!(
            kind,
            WatcherKind::Fsevent | WatcherKind::ReadDirectoryChangesWatcher
        ) {
            Hearing::Whole
        } else {
            Hearing::Apart
        }
    }
}

/// What could not be watched.
#[derive(Default)]
struct Failed {
    /// Every path whose watch could not be made.
    all: BTreeSet<PathBuf>,
    /// Those of them refused for the system's limit on watches.
    limit: BTreeSet<PathBuf>,
}

impl Failed {
    /// Takes the watches among `ops` as not made, refused for the limit when `limit`;
    /// the rest of `ops` stays.
    fn unmade(&mut self, ops: &mut Vec<PathOp>, limit: bool) {
        for op in ops.extract_if(.., |op| matches!(op, PathOp::Watch(..))) {
            if limit {
                self.limit.insert(op.as_path().to_path_buf());
            }
            self.all.insert(op.into_path());
        }
    }
}

/// Whether a refusal for the system's limit on watches is said on stderr as another
/// failure is, or left for the end of the command to say.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Limit {
    Said,
    Ends,
}

impl Disk {
    /// Watches the places that count whatever the walk finds, for the repository and the
    /// store of `env`, and the engine's ignore file, `ignore_file`: the working tree once
    /// with its subdirectories where notify's backend watches a tree natively.
    pub(crate) fn new(env: &Env, ignore_file: Option<&Path>) -> Result<Disk, Failure> {
        Disk::hearing(env, ignore_file, Hearing::of_backend())
    }

    /// [`Disk::new`], heard as `hearing` says: tests choose.
    fn hearing(env: &Env, ignore_file: Option<&Path>, hearing: Hearing) -> Result<Disk, Failure> {
        let (tx, heard) = channel();
        let config = Config::default().with_event_kinds(EventKindMask::CORE);
        let watcher = RecommendedWatcher::new(tx, config)
            .map_err(|e| Failure::error(format!("cannot watch the working folder: {e}")))?;
        let whole = hearing == Hearing::Whole;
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
            open: root.clone(),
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
            wide: false,
            own: Own::of(env),
            pending: false,
            said: false,
            lost: None,
        };
        disk.apply(ops, Limit::Said);
        Ok(disk)
    }

    /// Applies `ops` in order, going on past one that fails: the paths of the watches
    /// that could not be made. A directory that is gone is passed over; another failure
    /// is said once on stderr, but a refusal for the system's limit on watches only as
    /// `limit` says; after that limit is reached no more watches are asked for. A failure
    /// that names no watch leaves the watches not yet applied unmade.
    fn apply(&mut self, mut ops: Vec<PathOp>, limit_is: Limit) -> Failed {
        let mut failed = Failed::default();
        while !ops.is_empty() {
            let Err(e) = self.watcher.update_paths(std::mem::take(&mut ops)) else {
                break;
            };
            ops = e.remaining;
            let limit = matches!(e.source.kind, notify::ErrorKind::MaxFilesWatch);
            let said = !limit || limit_is == Limit::Said;
            match e.origin {
                // A watch that is gone needs no unwatching.
                Some(op) if !matches!(op, PathOp::Watch(..)) => {}
                Some(op) => {
                    let path = op.into_path();
                    if path.exists() && said {
                        self.say(&path, &e.source);
                    }
                    if limit {
                        failed.limit.insert(path.clone());
                    }
                    failed.all.insert(path);
                }
                None => {
                    if said {
                        self.say(Path::new("the working folder"), &e.source);
                    }
                    failed.unmade(&mut ops, limit);
                    break;
                }
            }
            if limit {
                failed.unmade(&mut ops, true);
            }
        }
        failed
    }

    /// Says, once in a run, that a watch could not be made. A stderr that is closed is
    /// no reason to stop following.
    fn say(&mut self, path: &Path, error: &notify::Error) {
        if !self.said {
            self.said = true;
            let shown = render::clean(&path.display().to_string());
            let _ = writeln!(
                std::io::stderr(),
                "leyline: cannot watch {shown}: {}",
                render::clean(&error.to_string())
            );
        }
    }

    /// Takes the directories a reading of the working tree at `root` looked in,
    /// `walked` as [`Folder::walked`] gives them, as those whose changes count. Unless the
    /// tree is watched whole, watches them, and no longer those of the reading before
    /// that this one did not look in.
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
            if self.wide {
                // Back to the root alone: what its wide watch covered is watched anew.
                self.wide = false;
                self.watched.clear();
                self.apply(vec![PathOp::watch_non_recursive(root)], Limit::Said);
            }
            self.watch_apart(&wanted);
        }
        self.places.walked = wanted;
        self.places.open = None;
    }

    /// After a reading that failed: everything under the working tree at `root` counts,
    /// and unless the tree is watched whole, it is watched with its subdirectories until
    /// a reading has a walk again.
    fn unwalked(&mut self, root: &Path) {
        self.places.open = Some(root.to_path_buf());
        if self.whole.is_none() && !self.wide {
            self.wide = true;
            self.apply(vec![PathOp::watch_recursive(root)], Limit::Said);
        }
    }

    /// Watches each of `wanted` without its subdirectories, and no longer the directories
    /// watched so that are not among them.
    fn watch_apart(&mut self, wanted: &BTreeSet<PathBuf>) {
        let wanted: BTreeSet<PathBuf> = wanted.difference(&self.kept).cloned().collect();
        let gone: Vec<PathBuf> = self.watched.difference(&wanted).cloned().collect();
        let new: Vec<PathBuf> = wanted.difference(&self.watched).cloned().collect();
        if gone.is_empty() && new.is_empty() {
            return;
        }
        let ops = gone
            .iter()
            .map(PathOp::unwatch)
            .chain(new.iter().map(PathOp::watch_non_recursive))
            .collect();
        let failed = self.apply(ops, Limit::Ends);
        self.took(wanted, &new, &failed);
    }

    /// Takes what came of watching `new`, among `wanted`, apart: those whose watch was
    /// made are watched. Something may have changed unheard in a directory newly
    /// watched, between the walk and the watch: the next wait does not wait for an
    /// event. A directory refused for the system's limit on watches cannot be followed:
    /// the disk can no longer follow the folder.
    fn took(&mut self, wanted: BTreeSet<PathBuf>, new: &[PathBuf], failed: &Failed) {
        self.pending |= new.iter().any(|dir| !failed.all.contains(dir));
        self.watched = wanted.difference(&failed.all).cloned().collect();
        if !failed.limit.is_empty() && self.lost.is_none() {
            let watching = self.kept.len() + self.watched.len();
            self.lost = Some(format!(
                "cannot watch the working folder: the system's limit on watches was \
                 reached with {watching} directories watched"
            ));
        }
    }

    /// Forgets the watches notify no longer has: those of directories removed, whose
    /// watch ends with them where each directory is watched on its own; and all of them
    /// when events were lost, so that the next reading watches them anew. A directory
    /// moved away keeps its watch, which follows it under the old name: its watches are
    /// ended here, so that a directory made again at that name is watched by the next
    /// reading. A directory moved in is not forgotten: it is heard through its parent.
    fn forget(&mut self, event: &Event) {
        if event.need_rescan() {
            self.watched.clear();
            return;
        }
        let (gone, moved) = match event.kind {
            EventKind::Remove(_) => (&event.paths[..], false),
            // The first path of a rename that names both is where it came from.
            EventKind::Modify(ModifyKind::Name(RenameMode::From | RenameMode::Both)) => {
                (&event.paths[..event.paths.len().min(1)], true)
            }
            _ => return,
        };
        let ended: Vec<PathBuf> = self
            .watched
            .iter()
            .filter(|dir| gone.iter().any(|path| dir.starts_with(path)))
            .cloned()
            .collect();
        for dir in &ended {
            self.watched.remove(dir);
        }
        if moved && !ended.is_empty() {
            self.apply(ended.iter().map(PathOp::unwatch).collect(), Limit::Said);
        }
    }

    /// Whether what was heard may be a change: an error of the watch, an event without
    /// paths, one that says events were lost, or one with a path that a watch of the
    /// places would hear and that is not the engine's own or a lock of git's. An event
    /// that says only that folders themselves were modified is passed over: what changed
    /// in them comes as events of its own ([`only_folders_themselves`]).
    fn counts(&self, heard: &notify::Result<Event>) -> bool {
        match heard {
            Err(_) => true,
            // Events were lost: whatever its path, it may stand for a change.
            Ok(event) if event.need_rescan() => true,
            Ok(event) if idle(&event.kind) => false,
            Ok(event) if only_folders_themselves(event, self.places.open.as_deref()) => false,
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
    fn hear(&mut self, within: Duration) -> Option<bool> {
        match self.heard.recv_timeout(within) {
            Ok(heard) => {
                if let Ok(event) = &heard {
                    self.forget(event);
                }
                Some(self.counts(&heard))
            }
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
        let read = Folder::read(repo, base, options);
        if let Some(root) = repo.work_dir() {
            match &read {
                Ok(folder) => self.walked(&root, folder.walked()),
                Err(_) => self.unwalked(&root),
            }
        }
        read
    }

    fn changed(
        &mut self,
        quiet: Duration,
        ceiling: Duration,
        rung: &AtomicBool,
    ) -> Result<bool, String> {
        if let Some(lost) = &self.lost {
            return Err(lost.clone());
        }
        let ended = || "no longer following: the watch of the working folder ended".to_string();
        // What was heard while the last answer was made is still in the channel.
        let mut heard = std::mem::take(&mut self.pending);
        while !heard {
            if rung.load(Ordering::SeqCst) {
                return Ok(false);
            }
            heard = self.hear(LOOK).ok_or_else(ended)?;
        }
        let first = Instant::now();
        let mut last = first;
        loop {
            if rung.load(Ordering::SeqCst) {
                return Ok(false);
            }
            let left = quiet
                .saturating_sub(last.elapsed())
                .min(ceiling.saturating_sub(first.elapsed()));
            if left.is_zero() {
                return Ok(true);
            }
            if self.hear(left.min(LOOK)).ok_or_else(ended)? {
                last = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use clap::Parser;
    use sorcerer_leyline_testkit::TestRepo;

    use notify::Watcher;

    use super::{Disk, Failed, Hearing, LOOK, Own, Places, Source};
    use crate::adapters::env::Env;
    use crate::cli::args::Cli;
    use crate::cli::failure::Failure;

    /// A repository whose files are `files`, committed, and its environment, with a
    /// store of its own.
    fn repository(files: &[(&str, &str)]) -> (TestRepo, tempfile::TempDir, Env) {
        let r = TestRepo::new();
        for (path, text) in files {
            r.write(path, text);
        }
        r.commit("one");
        let store = tempfile::tempdir().unwrap();
        let at = store.path().join("s.db");
        let args = ["leyline", "-C", r.path().to_str().unwrap()];
        let cli =
            Cli::try_parse_from(
                args.into_iter()
                    .chain(["--store", at.to_str().unwrap(), "city"]),
            )
            .unwrap();
        let env = Env::new(&cli.global_options())
            .unwrap_or_else(|e| panic!("{}", Failure::from(e).message));
        (r, store, env)
    }

    /// The disk for `env`, heard as `hearing` says.
    fn disk(env: &Env, hearing: Hearing) -> Disk {
        Disk::hearing(env, None, hearing).unwrap_or_else(|f| panic!("{}", f.message))
    }

    /// Reads the folder through `disk`, which must succeed.
    fn read(disk: &mut Disk, env: &Env) {
        let head = env.repo.resolve("HEAD").unwrap();
        disk.read(&env.repo, &head, &env.options).unwrap();
    }

    /// Whether something that counts is heard within `within`.
    fn hears_within(disk: &mut Disk, within: Duration) -> bool {
        let start = Instant::now();
        while start.elapsed() < within {
            if disk.hear(LOOK) == Some(true) {
                return true;
            }
        }
        false
    }

    /// Passes over what was heard so far: until nothing counts for 300 ms.
    fn settle(disk: &mut Disk) {
        disk.pending = false;
        while hears_within(disk, Duration::from_millis(300)) {}
    }

    const SOURCE: &str = "def f(a):\n    return a\n";
    const EDITED: &str = "def f(a):\n    return a + 1\n";

    #[test]
    fn apart_an_edit_in_a_walked_directory_is_heard() {
        let (r, _store, env) = repository(&[("src/a.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        assert!(
            disk.watched
                .contains(&env.repo.work_dir().unwrap().join("src"))
        );
        settle(&mut disk);
        r.write("src/a.py", EDITED);
        assert!(hears_within(&mut disk, Duration::from_secs(30)));
    }

    #[test]
    fn apart_a_write_deep_in_a_directory_not_walked_is_not_heard() {
        let (r, _store, env) = repository(&[("src/a.py", SOURCE), (".gitignore", "build/\n")]);
        std::fs::create_dir_all(r.path().join("build/out")).unwrap();
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        settle(&mut disk);
        r.write("build/out/gen.py", SOURCE);
        assert!(!hears_within(&mut disk, Duration::from_secs(1)));
    }

    #[test]
    fn apart_a_directory_made_again_is_heard_after_the_next_reading() {
        let (r, _store, env) = repository(&[("src/pkg/p.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        settle(&mut disk);
        std::fs::remove_dir_all(r.path().join("src/pkg")).unwrap();
        r.write("src/pkg/p.py", SOURCE);
        assert!(hears_within(&mut disk, Duration::from_secs(30)));
        settle(&mut disk);
        read(&mut disk, &env);
        settle(&mut disk);
        r.write("src/pkg/p.py", EDITED);
        assert!(hears_within(&mut disk, Duration::from_secs(30)));
    }

    #[test]
    fn apart_a_directory_moved_away_and_made_again_is_heard_after_the_next_reading() {
        let (r, _store, env) = repository(&[("src/pkg/p.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        settle(&mut disk);
        std::fs::rename(r.path().join("src/pkg"), r.path().join("src/old")).unwrap();
        r.write("src/pkg/p.py", SOURCE);
        assert!(hears_within(&mut disk, Duration::from_secs(30)));
        settle(&mut disk);
        read(&mut disk, &env);
        settle(&mut disk);
        r.write("src/pkg/p.py", EDITED);
        assert!(hears_within(&mut disk, Duration::from_secs(30)));
    }

    #[test]
    fn a_directory_moved_away_is_forgotten_and_one_moved_in_is_not() {
        use notify::event::{EventKind, ModifyKind, RenameMode};
        let (_r, _store, env) = repository(&[("src/pkg/sub/p.py", SOURCE), ("lib/l.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        let root = env.repo.work_dir().unwrap();
        let (pkg, sub, lib) = (
            root.join("src/pkg"),
            root.join("src/pkg/sub"),
            root.join("lib"),
        );
        assert!([&pkg, &sub, &lib].iter().all(|d| disk.watched.contains(*d)));
        let renamed = |mode, paths: &[&Path]| {
            paths.iter().fold(
                notify::Event::new(EventKind::Modify(ModifyKind::Name(mode))),
                |event, path| event.add_path(path.to_path_buf()),
            )
        };
        // Moved in, or moved without saying which way: nothing is forgotten.
        disk.forget(&renamed(RenameMode::To, &[&lib]));
        disk.forget(&renamed(RenameMode::Any, &[&lib]));
        disk.forget(&renamed(RenameMode::Both, &[&root.join("elsewhere"), &lib]));
        assert!(disk.watched.contains(&lib));
        // Moved away: the directory and those under it.
        disk.forget(&renamed(RenameMode::From, &[&pkg]));
        assert!(!disk.watched.contains(&pkg) && !disk.watched.contains(&sub));
        disk.forget(&renamed(RenameMode::Both, &[&lib, &root.join("lib2")]));
        assert!(!disk.watched.contains(&lib));
    }

    #[test]
    fn apart_a_directory_refused_for_the_limit_ends_the_following() {
        let (_r, _store, env) = repository(&[("src/a.py", SOURCE), ("lib/b.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        settle(&mut disk);
        assert!(
            disk.changed(Duration::ZERO, Duration::ZERO, &AtomicBool::new(true))
                .is_ok()
        );
        // As if the system's limit had refused `lib` when a reading asked for it.
        let lib = env.repo.work_dir().unwrap().join("lib");
        let wanted = disk.watched.clone();
        let refused: BTreeSet<PathBuf> = [lib.clone()].into();
        let failed = Failed {
            all: refused.clone(),
            limit: refused,
        };
        disk.took(wanted, std::slice::from_ref(&lib), &failed);
        assert!(!disk.watched.contains(&lib));
        let watched = disk.kept.len() + disk.watched.len();
        let lost = disk
            .changed(Duration::ZERO, Duration::ZERO, &AtomicBool::new(true))
            .expect_err("the following ends");
        assert_eq!(
            lost,
            format!(
                "cannot watch the working folder: the system's limit on watches was reached \
                 with {watched} directories watched"
            )
        );
    }

    /// A directory refused for another reason than the limit, or one that is gone, does
    /// not end the following.
    #[test]
    fn apart_a_directory_refused_for_another_reason_does_not_end_the_following() {
        let (_r, _store, env) = repository(&[("src/a.py", SOURCE), ("lib/b.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::Apart);
        read(&mut disk, &env);
        let lib = env.repo.work_dir().unwrap().join("lib");
        let wanted = disk.watched.clone();
        let failed = Failed {
            all: [lib.clone()].into(),
            limit: BTreeSet::new(),
        };
        disk.took(wanted, &[lib], &failed);
        let stop = AtomicBool::new(true);
        assert_eq!(
            disk.changed(Duration::ZERO, Duration::ZERO, &stop),
            Ok(false)
        );
    }

    /// A change heard without pause: the wait ends at the ceiling, not after the quiet
    /// time. Fed by the test, no watch of the disk; with a quiet time of an hour the wait
    /// could end no other way. Should it not end, the test stops it after 30 seconds and
    /// fails.
    #[test]
    fn the_wait_ends_at_the_ceiling_whatever_the_quiet_time() {
        let (_r, _store, env) = repository(&[("src/a.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::of_backend());
        let (tx, heard) = std::sync::mpsc::channel();
        disk.heard = heard;
        let root = env.repo.work_dir().unwrap();
        let change = notify::Event::new(notify::EventKind::Any).add_path(root.join("noise.log"));
        tx.send(Ok(change)).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let (done, ended) = std::sync::mpsc::channel::<()>();
        let watchdog = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                if ended.recv_timeout(Duration::from_secs(30)).is_err() {
                    stop.store(true, Ordering::SeqCst);
                }
            })
        };
        let changed = disk.changed(Duration::from_secs(3600), Duration::ZERO, &stop);
        drop(done);
        watchdog.join().unwrap();
        assert_eq!(changed, Ok(true), "the wait did not end at the ceiling");
        drop(tx);
    }

    /// The backends that watch a tree natively are heard whole; every other apart.
    #[test]
    fn each_backend_is_heard_as_it_watches() {
        use notify::WatcherKind;
        for (kind, hearing) in [
            (WatcherKind::Fsevent, Hearing::Whole),
            (WatcherKind::ReadDirectoryChangesWatcher, Hearing::Whole),
            (WatcherKind::Inotify, Hearing::Apart),
            (WatcherKind::Kqueue, Hearing::Apart),
            (WatcherKind::PollWatcher, Hearing::Apart),
            (WatcherKind::NullWatcher, Hearing::Apart),
        ] {
            assert_eq!(Hearing::of_kind(kind), hearing, "{kind:?}");
        }
    }

    #[test]
    fn a_notice_that_events_were_lost_counts_whatever_its_path() {
        let (_r, _store, env) = repository(&[("src/a.py", SOURCE)]);
        let mut disk = disk(&env, Hearing::of_backend());
        read(&mut disk, &env);
        let at_top = || notify::Event::new(notify::EventKind::Other).add_path(PathBuf::from("/"));
        assert!(!disk.counts(&Ok(at_top())));
        let lost = at_top().set_flag(notify::event::Flag::Rescan);
        assert!(disk.counts(&Ok(lost)));
    }

    #[test]
    fn whole_an_ordinary_repository_has_one_watch() {
        if Hearing::of_backend() != Hearing::Whole {
            sorcerer_leyline_platform::testing::cannot_here(
                "whole_an_ordinary_repository_has_one_watch",
                "the watching backend does not hear a whole tree from one watch; it watches \
                 each directory apart",
            );
            return;
        }
        let files: Vec<(String, &str)> =
            (0..30).map(|i| (format!("d{i:02}/m.py"), SOURCE)).collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        let (_r, _store, env) = repository(&files);
        let mut disk = disk(&env, Hearing::of_backend());
        read(&mut disk, &env);
        assert_eq!(disk.places.walked.len(), 30);
        let watched: Vec<PathBuf> = disk
            .watcher
            .watched_paths()
            .unwrap()
            .into_iter()
            .map(|w| w.path)
            .collect();
        assert_eq!(watched, [env.repo.work_dir().unwrap()]);
    }

    /// An event that says only `path` itself was modified, as Windows' backend says it of a
    /// folder when something inside it changes, and of a file when its data changes.
    fn modified_itself(path: &Path) -> notify::Event {
        notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
            .add_path(path.to_path_buf())
    }

    /// A repository with a store's folder, an ignored folder and a file at its root, read
    /// once through a disk; its root.
    fn with_folders_at_the_root() -> (TestRepo, tempfile::TempDir, Env, Disk, PathBuf) {
        let (r, store, env) = repository(&[
            ("src/a.py", SOURCE),
            (".gitignore", "build/\n"),
            ("b.py", SOURCE),
        ]);
        r.write("data/s.db", "x");
        r.write("build/out0.py", SOURCE);
        let mut disk = disk(&env, Hearing::of_backend());
        read(&mut disk, &env);
        let root = env.repo.work_dir().unwrap();
        (r, store, env, disk, root)
    }

    /// The sequences Windows' backend gives for staging, for the engine's own store in the
    /// working folder, and for writes in an ignored folder: the folder itself modified,
    /// directly in the root. None counts.
    #[test]
    fn a_folder_modified_itself_is_passed_over() {
        let (_r, _store, _env, disk, root) = with_folders_at_the_root();
        for folder in [".git", "data", "build", "src"] {
            let event = modified_itself(&root.join(folder));
            assert!(!disk.counts(&Ok(event)), "{folder}");
        }
        // The same with several folders in one event.
        let both = modified_itself(&root.join(".git")).add_path(root.join("data"));
        assert!(!disk.counts(&Ok(both)));
    }

    /// A file modified itself, directly in the root or in a walked folder, still counts;
    /// so does an event that names a file beside a folder.
    #[test]
    fn a_file_modified_itself_counts() {
        let (_r, _store, _env, disk, root) = with_folders_at_the_root();
        assert!(disk.counts(&Ok(modified_itself(&root.join("b.py")))));
        assert!(disk.counts(&Ok(modified_itself(&root.join("src/a.py")))));
        let mixed = modified_itself(&root.join("data")).add_path(root.join("b.py"));
        assert!(disk.counts(&Ok(mixed)));
    }

    /// A folder made, removed or renamed in the root counts, and so does a folder
    /// modified itself that is gone by the time the event is judged.
    #[test]
    fn a_new_or_gone_folder_in_the_root_counts() {
        use notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind, RenameMode};
        let (r, _store, _env, disk, root) = with_folders_at_the_root();
        r.write("fresh/x.py", SOURCE);
        let fresh = root.join("fresh");
        for kind in [
            EventKind::Create(CreateKind::Folder),
            EventKind::Remove(RemoveKind::Folder),
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
        ] {
            let event = notify::Event::new(kind).add_path(fresh.clone());
            assert!(disk.counts(&Ok(event)), "{kind:?}");
        }
        assert!(disk.counts(&Ok(modified_itself(&root.join("gone")))));
    }

    /// What Linux's and macOS's backends give for a folder whose rights or attributes
    /// changed counts, as it did before.
    #[test]
    fn a_folder_s_metadata_changed_counts() {
        use notify::event::{EventKind, MetadataKind, ModifyKind};
        let (_r, _store, _env, disk, root) = with_folders_at_the_root();
        for kind in [
            MetadataKind::Any,
            MetadataKind::Permissions,
            MetadataKind::Ownership,
            MetadataKind::Extended,
            MetadataKind::WriteTime,
            MetadataKind::Other,
        ] {
            let event = notify::Event::new(EventKind::Modify(ModifyKind::Metadata(kind)))
                .add_path(root.join("src"));
            assert!(disk.counts(&Ok(event)), "{kind:?}");
        }
    }

    /// Before the first good reading, everything under the root counts: a folder modified
    /// itself too.
    #[test]
    fn before_a_good_reading_a_folder_modified_itself_counts() {
        let (r, _store, env) = repository(&[("src/a.py", SOURCE)]);
        r.write("data/s.db", "x");
        let disk = disk(&env, Hearing::of_backend());
        let root = env.repo.work_dir().unwrap();
        assert!(disk.counts(&Ok(modified_itself(&root.join("data")))));
    }

    /// A link to a folder, modified itself, counts: the link is not the folder.
    #[test]
    fn a_link_to_a_folder_modified_itself_counts() {
        use sorcerer_leyline_platform::testing;
        let (_r, _store, _env, disk, root) = with_folders_at_the_root();
        let link = root.join("linked");
        if let Err(e) = testing::link_to(&root.join("src"), &link) {
            testing::not_run(
                "a_link_to_a_folder_modified_itself_counts",
                &format!("a symbolic link cannot be made: {e}"),
            );
            return;
        }
        assert!(disk.counts(&Ok(modified_itself(&link))));
    }

    /// A folder that can no longer be listed, modified itself, counts: a reading would now
    /// fail on it.
    #[test]
    fn a_folder_that_can_no_longer_be_listed_counts() {
        use sorcerer_leyline_platform::testing;
        let test = "a_folder_that_can_no_longer_be_listed_counts";
        let (_r, _store, _env, disk, root) = with_folders_at_the_root();
        let build = root.join("build");
        testing::forbid_listing(&build).unwrap();
        let listed = std::fs::read_dir(&build).is_ok();
        let counted = disk.counts(&Ok(modified_itself(&build)));
        testing::allow_listing(&build).unwrap();
        if listed {
            if testing::mode_of(&build).unwrap().is_none() {
                testing::cannot_here(
                    test,
                    "listing rights are in access lists, which forbid_listing does not touch",
                );
            } else {
                testing::not_run(
                    test,
                    "the process is the superuser, for whom a mode stops no one",
                );
            }
            return;
        }
        assert!(counted, "a folder that cannot be listed was passed over");
    }

    /// The places of a working tree at `/w` whose walk entered the root, `src` and
    /// `src/deep`, and not `build`.
    fn places() -> Places {
        let set = |paths: &[&str]| paths.iter().map(PathBuf::from).collect();
        Places {
            fixed: set(&["/w", "/w/.git/info"]),
            walked: set(&["/w/src", "/w/src/deep"]),
            files: set(&["/w/.git/HEAD", "/w/.git/packed-refs"]),
            trees: vec![PathBuf::from("/w/.git/refs")],
            open: None,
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

    /// A tree's id as the dependency half names its directories by it.
    macro_rules! tree {
        () => {
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
        };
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
            concat!("/w/data/export-", tree!()),
            concat!("/w/data/export-edited-", tree!(), "/m.src"),
            concat!("/w/data/scratch-", tree!(), "/x"),
            concat!("/w/data/scratch-edited-", tree!(), "/deep/x"),
            concat!("/w/data/lock-", tree!()),
            concat!("/w/data/export-", tree!(), "000000000000000000000000/m.src"),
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
            "/w/data/scratch-notes.py",
            "/w/data/export-data/x.py",
            "/w/data/lock-file",
            concat!("/w/data/export-other-", tree!(), "/x"),
            "/w/data/export-b825dc642cb6eb9a060e54bf8d69288fbee4904/x",
            "/w/data/scratch-4B825DC642CB6EB9A060E54BF8D69288FBEE4904/x",
            "/w/src/a.lock",
            "/w/.git/HEAD",
            "/w/.git/index",
            "/w/.git/refs/heads/main",
        ] {
            assert!(!own.drops(&PathBuf::from(path)), "{path}");
        }
    }

    #[test]
    fn the_errors_file_of_a_tree_is_dropped_and_a_user_s_is_not() {
        let own = own();
        assert!(own.drops(&PathBuf::from(concat!("/w/data/errors-", tree!(), ".txt"))));
        for path in [
            "/w/data/errors-notes.txt",
            concat!("/w/data/errors-", tree!()),
            concat!("/w/data/errors-", tree!(), ".txt.old"),
            concat!("/w/src/errors-", tree!(), ".txt"),
        ] {
            assert!(!own.drops(&PathBuf::from(path)), "{path}");
        }
    }
}
