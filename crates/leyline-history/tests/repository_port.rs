//! The git port: history is indexed over any repository that implements it, and the
//! parallel parse reads each blob through the handle one thread took.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use sorcerer_leyline_history::ports::repository::{Reader, Repository};
use sorcerer_leyline_history::{
    BlobId, Change, CommitId, CommitInfo, Error, ExportLimits, Folder, IgnoreSet, Options, Repo,
    TreeListing, index_history,
};
use sorcerer_leyline_store::Oid;
use sorcerer_leyline_testkit::TestRepo;

mod common;

use common::open_store;

const TWO_FNS: &str = "def f():\n    return 1\n\n\ndef g():\n    return 2\n";
const G_ONLY: &str = "def g():\n    return 2\n";
const F_EDITED: &str = "def f():\n    print(1)\n    return 1\n\n\ndef g():\n    return 2\n";

#[test]
fn index_history_runs_over_a_repository_that_is_not_repo() {
    let test_repo = TestRepo::new();
    test_repo.write("a.py", TWO_FNS).write("b.py", G_ONLY);
    test_repo.commit("first");
    test_repo.write("a.py", F_EDITED);
    let tip = test_repo.commit("second");
    let dir = tempfile::tempdir().unwrap();

    let repo = Repo::discover(test_repo.path()).unwrap();
    let tips = [repo.resolve(&tip).unwrap()];
    let mut store = open_store(&dir, "over-repo.db");
    let over_repo = index_history(&repo, &mut store, &tips, &Options::default()).unwrap();

    let counted = Counted::new(Repo::discover(test_repo.path()).unwrap());
    let mut store = open_store(&dir, "over-counted.db");
    let over_counted = index_history(&counted, &mut store, &tips, &Options::default()).unwrap();

    assert_eq!(over_counted, over_repo);
    assert!(over_counted.events > 0);
    assert!(counted.readers_taken() >= 1);
    assert!(counted.blobs_read_through_readers() >= 2);
}

#[test]
fn the_parallel_parse_reads_through_the_readers() {
    let test_repo = TestRepo::new();
    for n in 0..40 {
        test_repo.write(
            &format!("m{n}.py"),
            format!("def f{n}():\n    return {n}\n"),
        );
    }
    let tip = test_repo.commit("forty files");
    let dir = tempfile::tempdir().unwrap();
    let counted = Counted::new(Repo::discover(test_repo.path()).unwrap());
    let tips = [counted.repo.resolve(&tip).unwrap()];
    let mut store = open_store(&dir, "fresh.db");

    index_history(&counted, &mut store, &tips, &Options::default()).unwrap();

    assert!(counted.readers_taken() >= 1);
    assert!(counted.blobs_read_through_readers() >= 40);
}

/// A repository that answers as the `Repo` it wraps, and counts the readers it hands
/// out and the blobs read through them.
struct Counted {
    repo: Repo,
    readers_taken: AtomicUsize,
    blobs_read: AtomicUsize,
}

impl Counted {
    fn new(repo: Repo) -> Counted {
        Counted {
            repo,
            readers_taken: AtomicUsize::new(0),
            blobs_read: AtomicUsize::new(0),
        }
    }

    /// How many readers have been taken.
    fn readers_taken(&self) -> usize {
        self.readers_taken.load(Ordering::SeqCst)
    }

    /// How many blobs have been read through the readers handed out.
    fn blobs_read_through_readers(&self) -> usize {
        self.blobs_read.load(Ordering::SeqCst)
    }
}

/// One thread's reader of the wrapped `Repo`, which counts each blob it reads.
struct CountedReader<'a> {
    inner: <Repo as Repository>::Reader<'a>,
    blobs_read: &'a AtomicUsize,
}

impl Reader for CountedReader<'_> {
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        self.blobs_read.fetch_add(1, Ordering::SeqCst);
        self.inner.read_blob(blob)
    }
}

impl Repository for Counted {
    type Reader<'a> = CountedReader<'a>;

    fn reader(&self) -> CountedReader<'_> {
        self.readers_taken.fetch_add(1, Ordering::SeqCst);
        CountedReader {
            inner: Repository::reader(&self.repo),
            blobs_read: &self.blobs_read,
        }
    }

    fn folder(&self) -> Option<&Folder> {
        Repository::folder(&self.repo)
    }

    fn folder_of(&self, commit: &CommitId) -> Option<&Folder> {
        Repository::folder_of(&self.repo, commit)
    }

    fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        Repository::files_at(&self.repo, commit, ignore)
    }

    fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error> {
        Repository::changed_paths(&self.repo, from, to)
    }

    fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error> {
        Repository::tree_id(&self.repo, commit)
    }

    fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
        Repository::blob_at(&self.repo, commit, path)
    }

    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        Repository::read_blob(&self.repo, blob)
    }

    fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error> {
        Repository::within_limit(&self.repo, blob)
    }

    fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error> {
        Repository::has_all_parents(&self.repo, commit)
    }

    fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error> {
        Repository::walk(&self.repo, tips)
    }

    fn export_tree(
        &self,
        commit: &CommitId,
        dir: &Path,
        include: &dyn Fn(&str) -> bool,
        limits: ExportLimits,
    ) -> Result<u64, Error> {
        Repository::export_tree(&self.repo, commit, dir, include, limits)
    }
}
