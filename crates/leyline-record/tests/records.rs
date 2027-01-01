//! Which record a folder's project has, on real repositories in folders of the tests' own.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{held, new_id, person};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_platform::testing::{
    allow_writing, cannot_here, folder_named_not_utf8, forbid_writing, mode_of, user_home_vars,
};
use sorcerer_leyline_record::{
    Cause, Change, HandedIn, Known, LocalRecord, RecordError, RecordId, Records, export,
};
use sorcerer_leyline_testkit::TestRepo;
use tempfile::TempDir;

/// A user with some projects, and a folder for the records of them.
struct User {
    dir: TempDir,
    records: Records,
}

impl User {
    fn new() -> User {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::in_folder(dir.path().join("records"));
        User { dir, records }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// A new folder without Git.
    fn folder(&self, name: &str) -> PathBuf {
        std::fs::create_dir_all(self.path(name)).unwrap();
        self.path(name)
    }

    /// Begins the project's record, or opens it, and says which it is.
    fn open(&self, root: &Path) -> RecordId {
        self.records.open(root).unwrap();
        match self.records.of_project(root).unwrap() {
            Known::This(record) => record,
            Known::New { .. } => panic!("{} was opened", root.display()),
        }
    }

    fn alike(&self, root: &Path) -> Vec<RecordId> {
        match self.records.of_project(root).unwrap() {
            Known::New { alike } => alike,
            Known::This(record) => panic!("it is known as {}", record.to_hex()),
        }
    }

    fn directory(&self, record: &RecordId) -> PathBuf {
        self.path("records").join(record.to_hex())
    }

    fn how_many(&self) -> usize {
        let entries = std::fs::read_dir(self.path("records")).unwrap();
        entries
            .filter(|e| e.as_ref().unwrap().path().is_dir())
            .count()
    }
}

const TEMPLATE: &str = "https://example.com/template";

fn git_in(folder: &Path, args: &[&str]) {
    let done = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output();
    let done = done.unwrap();
    assert!(done.status.success(), "{args:?}: {done:?}");
}

fn real_path(folder: &Path) -> String {
    let real = sorcerer_leyline_platform::paths::canonical(folder).unwrap();
    real.to_str().unwrap().to_string()
}

fn clone_of(from: &Path, to: &Path, address: &str) {
    git_in(from, &["clone", "--quiet", ".", to.to_str().unwrap()]);
    set_address(to, address);
}

fn set_address(folder: &Path, address: &str) {
    git_in(folder, &["remote", "set-url", "origin", address]);
}

/// A repository with one commit, whose id is of `name` and so is no other's.
fn repository(name: &str) -> TestRepo {
    let repo = TestRepo::new();
    repo.write("a.py", format!("def {name}(): pass\n"));
    repo.commit(name);
    repo
}

fn cloned_from(repo: &TestRepo, address: &str) {
    repo.git(&["remote", "add", "origin", address]);
}

/// A clone of `repo` that says it is from `address`.
fn clone(repo: &TestRepo, to: &Path, address: &str) {
    let to = to.to_str().unwrap();
    repo.git(&["clone", "--quiet", ".", to]);
    repo.git(&["-C", to, "remote", "set-url", "origin", address]);
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.path().is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(std::fs::copy(entry.path(), to).unwrap()),
        }
    }
}

fn save(record: &mut LocalRecord, text: &str) {
    let change = Change {
        id: new_id(),
        files: vec![HandedIn {
            path: "a.py".to_string(),
            before: held(None),
            after: Some(text.into()),
        }],
        author: person("Ann"),
        at_unix_ms: 1_000,
        cause: Cause::Saved,
    };
    record.record_change(testing::grammars(), &change).unwrap();
}

/// Whether what was saved in one folder is where another stands.
fn share_a_view(user: &User, one: &Path, other: &Path) -> bool {
    save(&mut user.records.open(one).unwrap(), "def saved(): pass\n");
    let other = user.records.open(other).unwrap();
    other.definition_at("a.py", "saved").unwrap().is_some()
}

const TILL: &str = "https://example.com/shop/till.git";

#[test]
fn asking_changes_nothing_and_opening_begins_one_record() {
    let (user, repo) = (User::new(), repository("till"));
    assert_eq!(user.alike(repo.path()), []);
    assert!(!user.path("records").exists());
    assert!(!repo.path().join(".git/leyline").exists());

    let record = user.open(repo.path());
    assert_eq!(user.open(repo.path()), record);
    assert_eq!(user.how_many(), 1);
    assert!(share_a_view(&user, repo.path(), repo.path()));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn nothing_is_written_when_a_known_project_is_opened() {
    let (user, repo) = (User::new(), repository("till"));
    let worktree = user.path("worktree");
    repo.git(&["worktree", "add", "--quiet", worktree.to_str().unwrap()]);
    let record = user.open(repo.path());
    user.open(&worktree);
    let files = [
        user.directory(&record).join("project.json"),
        repo.path().join(".git/leyline/record"),
    ];
    let read = || files.each_ref().map(|file| std::fs::read(file).unwrap());
    let when = || {
        files
            .each_ref()
            .map(|f| f.metadata().unwrap().modified().unwrap())
    };
    let before = (read(), when());
    user.open(repo.path());
    user.open(&worktree);
    assert_eq!((read(), when()), before);
}

#[test]
fn a_moved_project_keeps_its_record_and_its_view() {
    let (user, repo) = (User::new(), repository("till"));
    let (before, after) = (user.path("before"), user.path("after"));
    copy(repo.path(), &before);
    let record = user.open(&before);
    save(
        &mut user.records.open(&before).unwrap(),
        "def saved(): pass\n",
    );
    std::fs::rename(&before, &after).unwrap();
    assert_eq!(user.open(&after), record);
    let moved = user.records.open(&after).unwrap();
    assert!(moved.definition_at("a.py", "saved").unwrap().is_some());
    // Also when another project is by now where it was.
    std::fs::rename(&after, user.path("last")).unwrap();
    copy(repository("drawer").path(), &after);
    assert_ne!(user.open(&after), record);
    let moved = user.records.open(&user.path("last")).unwrap();
    assert!(moved.definition_at("a.py", "saved").unwrap().is_some());
    assert_eq!(user.how_many(), 2);
}

#[test]
fn a_copied_project_has_the_same_record_and_a_view_of_its_own() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(&repo, TILL);
    let record = user.open(repo.path());
    let copied = user.path("copy");
    copy(repo.path(), &copied);
    assert_eq!(user.open(&copied), record);
    assert!(!share_a_view(&user, repo.path(), &copied));
    assert!(share_a_view(&user, &copied, &copied));
    assert!(share_a_view(&user, repo.path(), repo.path()));
    // What becomes of the copy is nothing to the first.
    set_address(&copied, TEMPLATE);
    assert_eq!([user.open(&copied), user.open(repo.path())], [record; 2]);
}

/// A copy is made to begin another project too: it is a clone, whatever mark came with it.
#[test]
fn a_copy_that_is_not_surely_the_same_project_begins_anew() {
    let other_address = |copied: &Path| set_address(copied, TILL);
    let other_history = |copied: &Path| {
        git_in(copied, &["checkout", "--quiet", "--orphan", "new"]);
        let who = ["-c", "user.name=a", "-c", "user.email=a@example.com"];
        git_in(
            copied,
            &[&who[..], &["commit", "--quiet", "-m", "new"]].concat(),
        );
    };
    let no_address = |copied: &Path| git_in(copied, &["remote", "remove", "origin"]);
    // Nothing but the mark that came with it says of what it is a copy.
    let all_other = |copied: &Path| {
        other_address(copied);
        other_history(copied);
    };
    let changes: [&dyn Fn(&Path); 4] = [&other_address, &other_history, &no_address, &all_other];
    for change in changes {
        let (user, repo) = (User::new(), repository("template"));
        cloned_from(&repo, TEMPLATE);
        let record = user.open(repo.path());
        let (copied, moved) = (user.path("copy"), user.path("moved"));
        copy(repo.path(), &copied);
        change(&copied);
        assert_eq!(user.alike(&copied), [record]);
        let of_the_copy = user.open(&copied);
        assert_ne!(of_the_copy, record);
        // From then on it has a mark of its own.
        std::fs::rename(&copied, &moved).unwrap();
        assert_eq!(user.open(&moved), of_the_copy);
        assert_eq!(user.open(repo.path()), record);
    }
}

/// The copy is opened first, when its original is no longer where it was marked.
#[test]
fn a_copy_is_one_whatever_has_become_of_the_original() {
    let (user, repo) = (User::new(), repository("template"));
    let (starter, moved, shop) = (user.path("starter"), user.path("moved"), user.path("shop"));
    clone(&repo, &starter, TEMPLATE);
    let record = user.open(&starter);
    save(
        &mut user.records.open(&starter).unwrap(),
        "def saved(): pass\n",
    );
    std::fs::rename(&starter, &moved).unwrap();
    copy(&moved, &shop);
    set_address(&shop, TILL);
    assert_eq!(user.alike(&shop), [record]);
    let of_the_shop = user.open(&shop);
    assert_ne!(of_the_shop, record);
    assert_eq!(user.open(&moved), record);
    let first = user.records.open(&moved).unwrap();
    assert!(first.definition_at("a.py", "saved").unwrap().is_some());
    // A copy of the copy has the marks of both.
    std::fs::remove_dir_all(&moved).unwrap();
    let bank = user.path("bank");
    copy(&shop, &bank);
    set_address(&bank, "https://example.com/bank");
    assert_eq!(user.alike(&bank).len(), 2);
    // Also at the path where the first was before it was moved.
    std::fs::rename(&bank, &moved).unwrap();
    assert_eq!(user.open(&shop), of_the_shop);
}

/// The first was opened again where it is now, so the path where it was means nothing.
#[test]
fn a_copy_that_is_put_where_the_first_was_begins_anew() {
    let (user, repo) = (User::new(), repository("template"));
    let (before, after) = (user.path("before"), user.path("after"));
    clone(&repo, &before, TEMPLATE);
    let record = user.open(&before);
    std::fs::rename(&before, &after).unwrap();
    assert_eq!(user.open(&after), record);
    copy(&after, &before);
    set_address(&before, TILL);
    assert_eq!(user.alike(&before), [record]);
}

/// As a backup that is put back: it is where the first was marked.
#[test]
fn a_copy_that_replaces_the_first_goes_on() {
    let (user, repo) = (User::new(), repository("till"));
    let (first, backup) = (user.path("first"), user.path("backup"));
    copy(repo.path(), &first);
    let record = user.open(&first);
    save(
        &mut user.records.open(&first).unwrap(),
        "def saved(): pass\n",
    );
    copy(&first, &backup);
    std::fs::remove_dir_all(&first).unwrap();
    copy(&backup, &first);
    assert_eq!(user.open(&first), record);
    let open = user.records.open(&first).unwrap();
    assert!(open.definition_at("a.py", "saved").unwrap().is_some());
}

/// As macOS gives each folder of the user's.
#[test]
fn a_folder_with_two_real_paths_is_one() {
    let (user, repo) = (User::new(), repository("till"));
    let real = real_path(repo.path());
    let other = PathBuf::from(format!("/System/Volumes/Data{real}"));
    if !other.is_dir() {
        return cannot_here("a_folder_with_two_real_paths_is_one", "it has only one");
    }
    let plain = user.folder("plain");
    let other_plain = PathBuf::from(format!("/System/Volumes/Data{}", real_path(&plain)));
    for (one, two) in [(repo.path(), &other), (&plain, &other_plain)] {
        let record = user.open(one);
        assert_eq!([user.open(two), user.open(one)], [record; 2]);
        assert!(share_a_view(&user, one, two));
    }
}

/// Only its worktree was opened, so no view tells the copy from it.
#[test]
fn a_copy_is_told_by_its_repository_and_not_by_its_folder() {
    let (user, repo) = (User::new(), repository("till"));
    let (worktree, copied) = (user.path("worktree"), user.path("copy"));
    repo.git(&["worktree", "add", "--quiet", worktree.to_str().unwrap()]);
    let record = user.open(&worktree);
    copy(repo.path(), &copied);
    assert_eq!(user.alike(&copied), [record]);
    assert_eq!(user.open(repo.path()), record);
}

#[test]
fn a_moved_project_keeps_its_record_whatever_its_address_is_now() {
    let (user, repo) = (User::new(), repository("till"));
    let (before, after) = (user.path("before"), user.path("after"));
    clone(&repo, &before, TEMPLATE);
    let record = user.open(&before);
    set_address(&before, TILL);
    std::fs::rename(&before, &after).unwrap();
    assert_eq!(user.open(&after), record);
}

/// With Git and without: the same folder under a new name, and the old name leads to it.
#[test]
fn a_folder_that_its_old_path_leads_to_is_no_copy() {
    for with_git in [true, false] {
        let user = User::new();
        let (before, after) = (user.path("till"), user.path("moved"));
        if with_git {
            copy(repository("till").path(), &before);
        } else {
            user.folder("till");
        }
        let record = user.open(&before);
        save(
            &mut user.records.open(&before).unwrap(),
            "def saved(): pass\n",
        );
        let goes_on = |folder: &Path| {
            assert_eq!(user.open(folder), record);
            let open = user.records.open(folder).unwrap();
            assert!(open.definition_at("a.py", "saved").unwrap().is_some());
        };
        std::fs::rename(&before, &after).unwrap();
        if sorcerer_leyline_platform::testing::link_to(&after, &before).is_ok() {
            goes_on(&after);
            goes_on(&before);
        } else {
            std::fs::rename(&after, &before).unwrap();
            continue;
        }
        let in_capitals = user.path("MOVED");
        if in_capitals.is_dir() {
            std::fs::rename(&after, &in_capitals).unwrap();
            goes_on(&in_capitals);
        }
    }
}

/// The first is moved and then copied, before either is opened again: both are marked with
/// a view whose folder is gone.
#[test]
fn of_a_moved_folder_and_its_copy_one_keeps_the_view() {
    let (user, repo) = (User::new(), repository("till"));
    let (first, moved, copied) = (user.path("first"), user.path("moved"), user.path("copy"));
    cloned_from(&repo, TILL);
    copy(repo.path(), &first);
    user.open(&first);
    std::fs::rename(&first, &moved).unwrap();
    copy(&moved, &copied);
    assert_eq!(user.open(&moved), user.open(&copied));
    assert!(!share_a_view(&user, &moved, &copied));
}

#[test]
fn a_worktree_has_the_record_of_its_repository_and_a_view_of_its_own() {
    let (user, repo) = (User::new(), repository("till"));
    let worktree = user.path("worktree");
    repo.git(&["worktree", "add", "--quiet", worktree.to_str().unwrap()]);
    assert_eq!(user.open(&worktree), user.open(repo.path()));
    assert!(!share_a_view(&user, repo.path(), &worktree));
    assert!(share_a_view(&user, &worktree, &worktree));
}

#[test]
fn worktrees_of_a_bare_repository_have_one_record_and_the_bare_one_another() {
    let (user, repo) = (User::new(), repository("till"));
    let (bare, one, two) = (user.path("till.git"), user.path("one"), user.path("two"));
    repo.git(&["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()]);
    for worktree in [&one, &two] {
        let (bare, worktree) = (bare.to_str().unwrap(), worktree.to_str().unwrap());
        repo.git(&["-C", bare, "worktree", "add", "--quiet", worktree]);
    }
    let record = user.open(&one);
    assert_eq!(user.open(&two), record);
    let of_the_bare = user.open(&bare);
    assert_ne!(of_the_bare, record);
    assert_eq!(user.open(&bare), of_the_bare);
    assert_eq!(user.open(&one), record);
}

#[test]
fn a_submodule_is_a_project_of_its_own() {
    let (user, repo, inner) = (User::new(), repository("till"), repository("drawer"));
    let from = inner.path().to_str().unwrap();
    repo.git(&["submodule", "--quiet", "add", from, "drawer"]);
    let submodule = repo.path().join("drawer");
    let record = user.open(repo.path());
    assert_ne!(user.open(&submodule), record);
    assert_eq!(user.open(&submodule), user.open(&submodule));
    assert_eq!(repo.git(&["-C", "drawer", "status", "--porcelain"]), "");
}

/// Else all projects of a person whose home is a repository would be one.
#[test]
fn a_folder_in_a_repository_is_not_the_repository() {
    let (user, home) = (User::new(), repository("dotfiles"));
    home.write("shop/a.py", "").write("bank/a.py", "");
    let (shop, bank) = (home.path().join("shop"), home.path().join("bank"));
    let all = [user.open(home.path()), user.open(&shop), user.open(&bank)];
    assert_eq!(user.how_many(), 3);
    assert_eq!(all, [home.path(), &shop, &bank].map(|root| user.open(root)));
}

/// Git takes the files of such a repository from the other folder.
#[test]
fn a_repository_whose_working_folder_is_elsewhere_is_not_this_ones() {
    let (user, repo) = (User::new(), repository("till"));
    let elsewhere = user.folder("elsewhere");
    repo.git(&["config", "core.worktree", elsewhere.to_str().unwrap()]);
    let record = user.open(repo.path());
    assert_eq!(user.open(repo.path()), record);
    assert!(!repo.path().join(".git/leyline").exists());
}

#[test]
fn a_folder_without_git_is_known_also_when_it_is_moved() {
    let user = User::new();
    let (till, moved) = (user.folder("till"), user.path("moved"));
    let record = user.open(&till);
    assert_eq!(user.open(&till), record);
    assert!(share_a_view(&user, &till, &till));
    std::fs::rename(&till, &moved).unwrap();
    assert_eq!(user.open(&moved), record);
    assert!(share_a_view(&user, &moved, &moved));
}

/// Whichever of the two is opened first.
#[test]
fn a_new_folder_where_one_without_git_was_is_another_project() {
    for is_new_first in [true, false] {
        let user = User::new();
        let (till, moved) = (user.folder("till"), user.path("moved"));
        let record = user.open(&till);
        save(
            &mut user.records.open(&till).unwrap(),
            "def saved(): pass\n",
        );
        std::fs::rename(&till, &moved).unwrap();
        user.folder("till");
        if is_new_first {
            assert_eq!(user.alike(&till), [record]);
            assert_ne!(user.open(&till), record);
        }
        assert_eq!(user.open(&moved), record);
        let open = user.records.open(&moved).unwrap();
        assert!(open.definition_at("a.py", "saved").unwrap().is_some());
        assert_ne!(user.open(&till), record);
        assert_eq!(user.how_many(), 2);
    }
}

/// Its path is what the record of another says, which is gone since.
#[test]
fn a_folder_without_git_is_itself_before_it_is_what_was_at_its_path() {
    // Which of the two records is read first is left to their random ids.
    for _ in 0..6 {
        let user = User::new();
        let (one, two) = (user.folder("one"), user.folder("two"));
        let records = [user.open(&one), user.open(&two)];
        std::fs::remove_dir(&one).unwrap();
        std::fs::rename(&two, &one).unwrap();
        assert_eq!(user.open(&one), records[1]);
    }
}

#[test]
fn a_folder_without_git_that_is_made_anew_begins_anew_and_the_old_is_told_of() {
    let user = User::new();
    let till = user.folder("till");
    let record = user.open(&till);
    std::fs::remove_dir(&till).unwrap();
    user.folder("till");
    assert_eq!(user.alike(&till), [record]);
    let anew = user.open(&till);
    assert_ne!(anew, record);
    assert_eq!(user.open(&till), anew);
}

/// As on a disk that gives no time of birth: the list says no identity.
#[test]
fn where_the_system_does_not_say_which_folder_it_is_the_path_counts() {
    let user = User::new();
    let till = user.folder("till");
    let record = user.open(&till);
    let file = user.directory(&record).join("project.json");
    let mut list: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    list["folders"][0]["place"]["identity"] = serde_json::Value::Null;
    std::fs::write(&file, list.to_string()).unwrap();
    std::fs::remove_dir(&till).unwrap();
    user.folder("till");
    assert_eq!(user.open(&till), record);
}

#[test]
fn a_link_where_a_folder_was_does_not_make_another_its_project() {
    let user = User::new();
    let (one, two) = (user.folder("one"), user.folder("two"));
    let record = user.open(&one);
    std::fs::remove_dir(&one).unwrap();
    if sorcerer_leyline_platform::testing::link_to(&two, &one).is_ok() {
        assert_ne!(user.open(&two), record);
    }
}

#[test]
fn a_path_is_one_however_it_is_written() {
    let user = User::new();
    let till = user.folder("till");
    let record = user.open(&till);
    let round_about = user.folder("shop").join("..").join("till");
    assert_eq!(user.open(&round_about), record);
    let in_capitals = user.path("TILL");
    if in_capitals.is_dir() {
        assert_eq!(user.open(&in_capitals), record);
    }
    let link = user.path("link");
    if sorcerer_leyline_platform::testing::link_to(&till, &link).is_ok() {
        assert_eq!(user.open(&link), record);
    }
}

#[test]
fn a_folder_that_got_a_repository_is_new_and_its_old_record_is_told_of() {
    let user = User::new();
    let repo = TestRepo::new();
    std::fs::rename(repo.path().join(".git"), user.path("aside")).unwrap();
    let record = user.open(repo.path());
    std::fs::rename(user.path("aside"), repo.path().join(".git")).unwrap();
    assert_eq!(user.alike(repo.path()), [record]);
    assert_ne!(user.open(repo.path()), record);
}

#[test]
fn a_project_cloned_anew_is_known_by_its_first_commit_and_address_together() {
    let (user, repo) = (User::new(), repository("till"));
    let (old, new) = (user.path("old"), user.path("new"));
    clone(&repo, &old, TILL);
    let record = user.open(&old);
    std::fs::remove_dir_all(&old).unwrap();
    repo.write("b.py", "").commit("since then");
    clone(&repo, &new, "git@example.com:shop/till");
    assert_eq!(user.records.of_project(&new).unwrap(), Known::This(record));
    assert_eq!(user.open(&new), record);
    // At the same path it goes on from where the folder was, too.
    save(&mut user.records.open(&new).unwrap(), "def saved(): pass\n");
    std::fs::remove_dir_all(&new).unwrap();
    clone(&repo, &new, TILL);
    assert_eq!(user.open(&new), record);
    let again = user.records.open(&new).unwrap();
    assert!(again.definition_at("a.py", "saved").unwrap().is_some());
}

#[test]
fn what_is_by_now_where_a_project_was_does_not_keep_its_clone_from_it() {
    let (user, repo) = (User::new(), repository("till"));
    let (old, new) = (user.path("old"), user.path("new"));
    clone(&repo, &old, TILL);
    let record = user.open(&old);
    std::fs::remove_dir_all(&old).unwrap();
    clone(&repository("drawer"), &old, TEMPLATE);
    clone(&repo, &new, TILL);
    assert_eq!(user.open(&new), record);
}

#[test]
fn where_only_one_of_the_two_fits_a_record_is_begun_and_the_other_told_of() {
    let (user, repo) = (User::new(), repository("till"));
    let (mine, fork, other) = (user.path("mine"), user.path("fork"), user.path("other"));
    clone(&repo, &mine, TILL);
    let record = user.open(&mine);

    clone(&repo, &fork, "https://example.com/bob/till.git");
    assert_eq!(user.alike(&fork), [record]);
    let of_the_fork = user.open(&fork);
    assert_ne!(of_the_fork, record);

    clone(&repository("drawer"), &other, TILL);
    assert_eq!(user.alike(&other), [record]);
    assert_ne!(user.open(&other), record);
}

#[test]
fn a_clone_with_no_remote_is_only_alike() {
    let (user, repo) = (User::new(), repository("till"));
    let record = user.open(repo.path());
    let cloned = user.path("clone");
    clone(&repo, &cloned, TILL);
    repo.git(&["-C", cloned.to_str().unwrap(), "remote", "remove", "origin"]);
    assert_eq!(user.alike(&cloned), [record]);
}

#[test]
fn where_two_records_fit_neither_is_taken() {
    let (user, repo) = (User::new(), repository("till"));
    let all = ["one", "two", "three"].map(|name| user.path(name));
    clone(&repo, &all[0], "https://example.com/ann/till");
    clone(&repo, &all[1], "https://example.com/bob/till");
    let mut two = vec![user.open(&all[0]), user.open(&all[1])];
    for clone in &all[..2] {
        repo.git(&[
            "-C",
            clone.to_str().unwrap(),
            "remote",
            "set-url",
            "origin",
            TILL,
        ]);
    }
    clone(&repo, &all[2], TILL);
    two.sort();
    assert_eq!(user.alike(&all[2]), two);
}

/// A clone of a template that got an address of its own is not what the template is, also if
/// nobody opened it since.
#[test]
fn the_address_is_the_one_that_a_folder_has_now() {
    let (user, template) = (User::new(), repository("template"));
    let (shop, bank) = (user.path("shop"), user.path("bank"));
    clone(&template, &shop, "https://example.com/template");
    let record = user.open(&shop);
    template.git(&[
        "-C",
        shop.to_str().unwrap(),
        "remote",
        "set-url",
        "origin",
        TILL,
    ]);
    clone(&template, &bank, "https://example.com/template");
    assert_eq!(user.alike(&bank), [record]);
}

/// A record has the addresses that its folders ever had, also when the folders are gone.
#[test]
fn a_record_that_was_known_by_two_addresses_takes_no_clone_by_itself() {
    for worktree in [false, true] {
        let (user, template) = (User::new(), repository("template"));
        let (shop, gone, bank) = (user.path("shop"), user.path("gone"), user.path("bank"));
        clone(&template, &shop, TEMPLATE);
        if worktree {
            git_in(&shop, &["worktree", "add", "--quiet", "../gone"]);
        } else {
            clone(&template, &gone, TEMPLATE);
        }
        let record = user.open(&gone);
        assert_eq!(user.open(&shop), record);
        set_address(&shop, TILL);
        assert_eq!(user.open(&shop), record);
        std::fs::remove_dir_all(&gone).unwrap();
        std::fs::rename(&shop, user.path("moved")).unwrap();
        clone(&template, &bank, TEMPLATE);
        assert_eq!(user.alike(&bank), [record]);
        assert_ne!(user.open(&bank), record);
        // And nothing is of both by the second address either.
        clone(&template, &gone, TILL);
        assert!(user.alike(&gone).contains(&record));
    }
}

/// It had none when it was opened again, and is gone since.
#[test]
fn a_record_that_was_known_without_an_address_takes_no_clone() {
    let (user, template) = (User::new(), repository("template"));
    let (shop, bank) = (user.path("shop"), user.path("bank"));
    clone(&template, &shop, TEMPLATE);
    let record = user.open(&shop);
    git_in(&shop, &["remote", "remove", "origin"]);
    assert_eq!(user.open(&shop), record);
    std::fs::remove_dir_all(&shop).unwrap();
    clone(&template, &bank, TEMPLATE);
    assert_eq!(user.alike(&bank), [record]);
}

#[test]
fn a_first_commit_that_was_replaced_begins_anew_in_a_clone_and_not_where_it_is_marked() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(&repo, TILL);
    let record = user.open(repo.path());
    repo.git(&[
        "commit",
        "--quiet",
        "--amend",
        "--message",
        "in other words",
    ]);
    assert_eq!(user.open(repo.path()), record);
    let cloned = user.path("clone");
    clone(&repo, &cloned, TILL);
    assert_eq!(user.alike(&cloned), [record]);
}

/// Both records are known by the same first commit and address, and by nothing else.
#[test]
fn of_two_records_that_surely_fit_only_a_path_tells_which() {
    let (user, repo) = (User::new(), repository("till"));
    let all = ["one", "two", "three"].map(|name| user.path(name));
    for folder in &all {
        clone(&repo, folder, TILL);
    }
    let one = user.open(&all[0]);
    set_address(&all[0], TEMPLATE);
    let mut two = None;
    let is_so = with_git_unwritable(&all[1], || {
        two = Some(user.open(&all[1]));
        set_address(&all[0], TILL);
        assert_eq!(Some(user.open(&all[1])), two);
    });
    if !is_so {
        let name = "of_two_records_that_surely_fit_only_a_path_tells_which";
        return cannot_here(name, "every folder can be written");
    }
    let mut both = [one, two.unwrap()];
    assert_ne!(both[0], both[1]);
    both.sort();
    assert_eq!(user.alike(&all[2]), both);
}

#[test]
fn what_a_fork_was_forked_from_is_not_its_address() {
    let (user, repo) = (User::new(), repository("till"));
    let (fork, original) = (user.path("fork"), user.path("original"));
    clone(&repo, &fork, "https://example.com/ann/till");
    repo.git(&[
        "-C",
        fork.to_str().unwrap(),
        "remote",
        "add",
        "upstream",
        TILL,
    ]);
    let record = user.open(&fork);
    clone(&repo, &original, TILL);
    assert_eq!(user.alike(&original), [record]);
}

#[test]
fn a_shallow_clone_has_no_first_commit() {
    let (user, repo) = (User::new(), repository("till"));
    repo.write("b.py", "").commit("the only one it has");
    let (whole, shallow) = (user.path("whole"), user.path("shallow"));
    clone(&repo, &whole, TILL);
    let record = user.open(&whole);
    let from = format!("file://{}", repo.path().display());
    let to = shallow.to_str().unwrap();
    repo.git(&["clone", "--quiet", "--depth=1", &from, to]);
    repo.git(&["-C", to, "remote", "set-url", "origin", TILL]);
    assert_eq!(user.alike(&shallow), [record]);
    let of_the_shallow = user.open(&shallow);
    let text = std::fs::read_to_string(user.directory(&of_the_shallow).join("project.json"));
    assert!(text.unwrap().contains("\"first_commits\": []"));
}

#[test]
fn a_project_begun_before_its_first_commit_is_known_by_it_later() {
    let (user, repo) = (User::new(), TestRepo::new());
    cloned_from(&repo, TILL);
    let record = user.open(repo.path());
    repo.write("a.py", "").commit("the first");
    assert_eq!(user.open(repo.path()), record);
    let cloned = user.path("clone");
    clone(&repo, &cloned, TILL);
    assert_eq!(user.open(&cloned), record);
}

#[test]
fn a_history_merged_in_does_not_change_which_commit_is_the_first() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(&repo, TILL);
    let record = user.open(repo.path());
    repo.orphan("other")
        .write("b.py", "")
        .commit("another first");
    repo.switch("main").merge_unrelated("other", "both");
    let cloned = user.path("clone");
    clone(&repo, &cloned, TILL);
    assert_eq!(user.open(&cloned), record);
}

#[test]
fn a_mark_whose_record_is_gone_begins_another_and_finds_the_old_when_it_is_back() {
    let (user, repo) = (User::new(), repository("till"));
    let old = user.open(repo.path());
    let aside = user.path("aside");
    std::fs::rename(user.directory(&old), &aside).unwrap();
    assert_eq!(user.alike(repo.path()), []);
    let new = user.open(repo.path());
    assert_ne!(new, old);
    assert_eq!(user.open(repo.path()), new);
    // While both are there, the one that was begun last goes on.
    std::fs::rename(&aside, user.directory(&old)).unwrap();
    assert_eq!(user.open(repo.path()), new);
    std::fs::remove_dir_all(user.directory(&new)).unwrap();
    assert_eq!(user.open(repo.path()), old);
}

/// As a trial of an editor has its own, or a project on a disk that two machines use.
#[test]
fn each_folder_of_records_has_its_own_and_takes_nothing_from_the_other() {
    let (user, trial, repo) = (User::new(), User::new(), repository("till"));
    let record = user.open(repo.path());
    save(
        &mut user.records.open(repo.path()).unwrap(),
        "def saved(): pass\n",
    );
    let of_the_trial = trial.open(repo.path());
    let again = user.records.open(repo.path()).unwrap();
    assert!(again.definition_at("a.py", "saved").unwrap().is_some());
    assert_ne!(of_the_trial, record);
    assert_eq!(user.open(repo.path()), record);
    assert_eq!(trial.open(repo.path()), of_the_trial);
    let mark = std::fs::read_to_string(repo.path().join(".git/leyline/record")).unwrap();
    assert_eq!(mark.lines().count(), 2);
}

/// What a program leaves that ended between the mark and the record, or after that.
#[test]
fn a_beginning_that_was_cut_off_is_begun_again() {
    let (user, repo) = (User::new(), repository("till"));
    let mark = repo.path().join(".git/leyline/record");
    std::fs::create_dir_all(mark.parent().unwrap()).unwrap();
    let id = "0123456789abcdef0123456789abcdef";
    // The mark alone, the second one cut off in its line.
    std::fs::write(&mark, format!("{id}\n0123456")).unwrap();
    let record = user.open(repo.path());
    assert_eq!(user.open(repo.path()), record);
    let text = std::fs::read_to_string(&mark).unwrap();
    let begins_with = format!("{id}\n0123456\n{} ", record.to_hex());
    assert!(text.starts_with(&begins_with), "{text}");

    // The record's folder with nothing in it.
    std::fs::remove_dir_all(user.directory(&record)).unwrap();
    std::fs::create_dir(user.directory(&record)).unwrap();
    assert_eq!(user.open(repo.path()), record);
    // An empty file, where the program ended before SQLite wrote.
    std::fs::remove_dir_all(user.directory(&record)).unwrap();
    std::fs::create_dir(user.directory(&record)).unwrap();
    std::fs::write(user.directory(&record).join("record.db"), "").unwrap();
    assert_eq!(user.open(repo.path()), record);
}

/// Runs `with` while nothing can be written in the Git folder of `root`, if that can be had.
fn with_git_unwritable(root: &Path, with: impl FnOnce()) -> bool {
    let git = root.join(".git");
    let is_so = forbid_writing(&git).is_ok() && std::fs::write(git.join("x"), "").is_err();
    if is_so {
        with();
    }
    allow_writing(&git).unwrap();
    is_so
}

#[test]
fn a_clone_that_cannot_be_marked_is_known_by_what_it_is_and_marked_later() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(&repo, TILL);
    let mut record = None;
    let is_so = with_git_unwritable(repo.path(), || {
        record = Some(user.open(repo.path()));
        assert_eq!(Some(user.open(repo.path())), record);
        assert!(share_a_view(&user, repo.path(), repo.path()));
        assert!(!repo.path().join(".git/leyline").exists());
    });
    if !is_so {
        let name = "a_clone_that_cannot_be_marked_is_known_by_what_it_is_and_marked_later";
        return cannot_here(name, "every folder can be written");
    }
    let record = record.unwrap();
    assert_eq!(user.open(repo.path()), record);
    assert!(repo.path().join(".git/leyline/record").exists());
    assert!(share_a_view(&user, repo.path(), repo.path()));
}

#[test]
fn a_fork_that_cannot_be_marked_is_another_project_than_what_was_there() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(&repo, TILL);
    let mut record = None;
    let is_so = with_git_unwritable(repo.path(), || {
        record = Some(user.open(repo.path()));
    });
    if !is_so {
        let name = "a_fork_that_cannot_be_marked_is_another_project_than_what_was_there";
        return cannot_here(name, "every folder can be written");
    }
    let record = record.unwrap();
    set_address(repo.path(), TEMPLATE);
    with_git_unwritable(repo.path(), || {
        assert_eq!(user.alike(repo.path()), [record]);
        let of_the_fork = user.open(repo.path());
        assert_ne!(of_the_fork, record);
        assert_eq!(user.open(repo.path()), of_the_fork);
    });
    // The record it left was known by two addresses, so it takes no clone.
    let gone = user.path("gone");
    std::fs::rename(repo.path(), &gone).unwrap();
    let cloned = user.path("cloned");
    clone_of(&gone, &cloned, TILL);
    assert!(user.alike(&cloned).contains(&record));
    std::fs::rename(&gone, repo.path()).unwrap();
}

/// Its new address is the one that another project is known by.
#[test]
fn a_folder_that_cannot_be_marked_does_not_go_to_another_record_without_a_word() {
    let (user, repo) = (User::new(), repository("till"));
    let (one, two) = (user.path("one"), user.path("two"));
    clone(&repo, &one, TILL);
    clone(&repo, &two, TEMPLATE);
    let of_one = user.open(&one);
    let mut of_two = None;
    let is_so = with_git_unwritable(&two, || of_two = Some(user.open(&two)));
    if !is_so {
        let name = "a_folder_that_cannot_be_marked_does_not_go_to_another_record_without_a_word";
        return cannot_here(name, "every folder can be written");
    }
    set_address(&two, TILL);
    with_git_unwritable(&two, || {
        let mut both = [of_one, of_two.unwrap()];
        both.sort();
        assert_eq!(user.alike(&two), both);
        let anew = user.open(&two);
        assert!(!both.contains(&anew));
        assert_eq!(user.open(&two), anew);
    });
    assert_eq!(user.open(&one), of_one);
}

/// The other clone had another address for a while. The record fits again now, and so does the
/// one that was begun meanwhile.
#[test]
fn a_folder_that_cannot_be_marked_stays_in_the_record_that_it_went_to() {
    let (user, repo) = (User::new(), repository("till"));
    let (one, two) = (user.path("one"), user.path("two"));
    clone(&repo, &one, TILL);
    clone(&repo, &two, TILL);
    let record = user.open(&one);
    let is_so = with_git_unwritable(&two, || {
        assert_eq!(user.open(&two), record);
        set_address(&one, TEMPLATE);
        let anew = user.open(&two);
        assert_ne!(anew, record);
        set_address(&one, TILL);
        assert_eq!(user.open(&two), anew);
    });
    if !is_so {
        let name = "a_folder_that_cannot_be_marked_stays_in_the_record_that_it_went_to";
        cannot_here(name, "every folder can be written");
    }
}

/// Neither the folder nor the path is the one that was marked.
#[test]
fn a_git_folder_put_back_and_moved_does_not_go_to_another_record_without_a_word() {
    let (user, repo) = (User::new(), repository("till"));
    let (one, two, moved) = (user.path("one"), user.path("two"), user.path("moved"));
    clone(&repo, &one, TILL);
    clone(&repo, &two, TEMPLATE);
    let mut both = [user.open(&one), user.open(&two)];
    both.sort();
    set_address(&two, TILL);
    let backup = user.path("backup");
    copy(&two.join(".git"), &backup);
    std::fs::remove_dir_all(two.join(".git")).unwrap();
    copy(&backup, &two.join(".git"));
    std::fs::rename(&two, &moved).unwrap();
    assert_eq!(user.alike(&moved), both);
}

/// It got an address of its own, and was not opened since.
#[test]
fn a_folder_that_cannot_be_marked_is_asked_for_its_address_too() {
    let (user, template) = (User::new(), repository("template"));
    let (shop, bank) = (user.path("shop"), user.path("bank"));
    clone(&template, &shop, TEMPLATE);
    let mut record = None;
    let is_so = with_git_unwritable(&shop, || record = Some(user.open(&shop)));
    if !is_so {
        let name = "a_folder_that_cannot_be_marked_is_asked_for_its_address_too";
        return cannot_here(name, "every folder can be written");
    }
    set_address(&shop, TILL);
    clone(&template, &bank, TEMPLATE);
    assert_eq!(user.alike(&bank), [record.unwrap()]);
}

/// It would begin a record at each opening, or go on in that of whatever was at its path.
#[test]
fn a_repository_that_nothing_would_know_again_gets_no_record() {
    let (user, repo) = (User::new(), repository("till"));
    repo.write("b.py", "").commit("the only one it has");
    let shallow = user.path("shallow");
    let from = format!("file://{}", repo.path().display());
    let to = shallow.to_str().unwrap();
    repo.git(&["clone", "--quiet", "--depth=1", &from, to]);
    set_address(&shallow, TILL);
    for root in [repo.path(), &shallow] {
        let is_so = with_git_unwritable(root, || {
            let error = user.records.open(root).err().unwrap();
            assert!(matches!(error, RecordError::NoMark { .. }), "{error}");
            assert!(!error.helps_to_try_again());
            assert_eq!(user.how_many(), 0);
        });
        if !is_so {
            let name = "a_repository_that_nothing_would_know_again_gets_no_record";
            return cannot_here(name, "every folder can be written");
        }
    }
    // One that was marked before is known by that.
    let record = user.open(repo.path());
    with_git_unwritable(repo.path(), || assert_eq!(user.open(repo.path()), record));
}

#[test]
fn a_worktree_whose_repository_is_away_can_be_opened_later() {
    let (user, repo) = (User::new(), repository("till"));
    let (disk, away) = (user.path("disk"), user.path("away"));
    copy(repo.path(), &disk);
    git_in(&disk, &["worktree", "add", "--quiet", "../worktree"]);
    let worktree = user.path("worktree");
    let record = user.open(&worktree);
    std::fs::rename(&disk, &away).unwrap();
    let error = user.records.open(&worktree).err().unwrap();
    assert!(matches!(error, RecordError::GitAway(_)), "{error}");
    assert!(error.helps_to_try_again());
    std::fs::rename(&away, &disk).unwrap();
    assert_eq!(user.open(&worktree), record);
}

#[test]
fn a_repository_that_cannot_be_read_is_an_error_that_tells_no_secret() {
    let (user, repo) = (User::new(), repository("till"));
    let config = repo.path().join(".git/config");
    std::fs::write(
        &config,
        "[remote \"origin\"\nurl = https://ann:secret@example.com/x\n",
    )
    .unwrap();
    let error = user.records.open(repo.path()).err().unwrap();
    assert!(matches!(error, RecordError::Git(_)));
    assert!(!format!("{error} {error:?}").contains("secret"));
    assert!(!error.helps_to_try_again());
}

#[test]
fn an_empty_git_folder_is_no_repository() {
    let user = User::new();
    let till = user.folder("till");
    let record = user.open(&till);
    user.folder("till/.git");
    assert_eq!(user.open(&till), record);
}

#[test]
fn no_password_and_no_address_is_kept() {
    let (user, repo) = (User::new(), repository("till"));
    cloned_from(
        &repo,
        "https://ann:secret@example.com/shop/till.git?private_token=other",
    );
    let record = user.open(repo.path());
    for file in ["project.json", "record.db"] {
        let bytes = std::fs::read(user.directory(&record).join(file)).unwrap();
        for word in ["secret", "ann", "other", "example.com", "shop"] {
            let is_there = bytes.windows(word.len()).any(|w| w == word.as_bytes());
            assert!(!is_there, "{word} is in {file}");
        }
    }
}

#[test]
fn only_the_user_may_read_a_record() {
    let (user, repo) = (User::new(), repository("till"));
    let mut open = user.records.open(repo.path()).unwrap();
    save(&mut open, "KEY = 1\n");
    let mut looked_at = 0;
    let mut dirs = vec![user.path("records")];
    while let Some(dir) = dirs.pop() {
        let Some(mode) = mode_of(&dir).unwrap() else {
            return cannot_here("only_the_user_may_read_a_record", "files have no mode");
        };
        assert_eq!(mode & 0o7777, 0o700, "{}", dir.display());
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let mode = mode_of(&path).unwrap().unwrap();
            assert_eq!(mode & 0o7777, 0o600, "{}", path.display());
            looked_at += 1;
        }
    }
    // The lock, `project.json`, the record and SQLite's two files beside it.
    assert_eq!(looked_at, 5);
}

#[test]
fn the_folders_can_have_odd_letters() {
    let dir = tempfile::tempdir().unwrap();
    let odd = "Zoë's # 100% ?x=1 日本";
    let names = [odd, "file:till", " a\nline "];
    for name in names {
        let home = dir.path().join(name);
        if std::fs::create_dir(&home).is_err() {
            cannot_here("the_folders_can_have_odd_letters", "it has no such name");
            continue;
        }
        goes_in(&home);
    }
    match folder_named_not_utf8(dir.path()) {
        Some(home) => goes_in(&home),
        None => cannot_here("the_folders_can_have_odd_letters", "names are UTF-8"),
    }
}

/// A project and the records, both in `home`.
fn goes_in(home: &Path) {
    let records = Records::in_folder(home.join("records"));
    let root = home.join("till");
    std::fs::create_dir(&root).unwrap();
    save(&mut records.open(&root).unwrap(), "def saved(): pass\n");
    let again = records.open(&root).unwrap();
    assert!(again.definition_at("a.py", "saved").unwrap().is_some());
}

#[test]
fn the_records_of_the_user_are_in_the_home_that_the_environment_names() {
    assert!(Records::of_the_user(&|_| None).is_none());
    let home = tempfile::tempdir().unwrap();
    let vars: Vec<(&str, OsString)> = user_home_vars(home.path());
    let env = |name: &str| {
        let data = (name == "LOCALAPPDATA").then(|| home.path().into());
        let of_the_home = vars.iter().find(|(known, _)| *known == name);
        of_the_home.map(|(_, value)| value.clone()).or(data)
    };
    let records = Records::of_the_user(&env).unwrap();
    let till = home.path().join("till");
    std::fs::create_dir(&till).unwrap();
    records.open(&till).unwrap();
    let mut found = vec![home.path().to_path_buf()];
    while let Some(dir) = found.pop() {
        if dir.ends_with("leyline/records") {
            return;
        }
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        found.extend(entries.filter(|path| path.is_dir()));
    }
    panic!("no leyline/records in the home");
}

#[test]
fn a_list_of_a_newer_format_is_refused_and_not_touched() {
    let (user, repo) = (User::new(), repository("till"));
    let record = user.open(repo.path());
    let file = user.directory(&record).join("project.json");
    let newer = r#"{"format": 2, "folders": "in another way"}"#;
    std::fs::write(&file, newer).unwrap();
    for root in [repo.path().to_path_buf(), user.folder("new")] {
        let error = user.records.open(&root).err().unwrap();
        assert!(
            matches!(error, RecordError::Newer { format: 2, .. }),
            "{error}"
        );
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
}

#[test]
fn a_damaged_list_is_told_and_begins_no_record() {
    let (user, repo) = (User::new(), repository("till"));
    let (plain, other) = (user.folder("plain"), repository("drawer"));
    let (record, of_the_plain) = (user.open(repo.path()), user.open(&plain));
    let of_the_other = user.open(other.path());
    let file = |of: &RecordId| user.directory(of).join("project.json");
    for damaged in [record, of_the_plain] {
        std::fs::write(file(&damaged), "{").unwrap();
    }
    for root in [repo.path(), &plain, &user.folder("new")] {
        let error = user.records.open(root).err().unwrap();
        assert!(matches!(error, RecordError::BadList { .. }), "{error}");
    }
    assert!(user.records.of_project(&user.path("new")).is_err());
    assert_eq!(user.how_many(), 3);
    // It holds up no project that has a mark.
    assert_eq!(user.open(other.path()), of_the_other);
    // Without it the mark is enough, and it is written anew. A record of which nothing says
    // whose it is stays told of.
    for damaged in [record, of_the_plain] {
        std::fs::remove_file(file(&damaged)).unwrap();
    }
    assert_eq!(user.open(repo.path()), record);
    assert!(file(&record).exists());
    assert_eq!(user.alike(&plain), [of_the_plain]);
}

/// What tells this test program that it is another process: a folder of records, and after a
/// line's end the folder it opens.
const OTHER: &str = "LEYLINE_TEST_OPENS";

/// Not a test of its own: the body of the other processes, which the tests below start.
#[test]
fn the_other_process_opens() {
    let Ok(what) = std::env::var(OTHER) else {
        return;
    };
    let (records, root) = what.split_once('\n').unwrap();
    let records = Records::in_folder(records.into());
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    save(
        &mut records.open(Path::new(root)).unwrap(),
        "def a(): pass\n",
    );
}

fn start(user: &User, root: &Path) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_other_process_opens"])
        .env(
            OTHER,
            format!("{}\n{}", user.path("records").display(), root.display()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn programs_that_begin_at_once_get_one_record() {
    for _ in 0..5 {
        let (user, repo) = (User::new(), repository("till"));
        cloned_from(&repo, TILL);
        let worktree = user.path("worktree");
        repo.git(&["worktree", "add", "--quiet", worktree.to_str().unwrap()]);
        let cloned = user.path("clone");
        clone(&repo, &cloned, TILL);
        let roots = [repo.path(), repo.path(), &worktree, &cloned];
        let mut others = roots.map(|root| start(&user, root));
        // All wait for a line, and go on together.
        for other in &mut others {
            drop(other.stdin.take());
        }
        for mut other in others {
            assert!(other.wait().unwrap().success());
        }
        assert_eq!(user.how_many(), 1);
        let record = user.open(repo.path());
        assert_eq!([user.open(&worktree), user.open(&cloned)], [record; 2]);
        let mark = repo.path().join(".git/leyline/record");
        assert_eq!(std::fs::read_to_string(mark).unwrap().lines().count(), 1);
        assert!(!share_a_view(&user, &cloned, &worktree));
    }
}

/// Killed at any moment, a program leaves a project that opens, with one record or none.
#[test]
fn a_program_killed_as_it_begins_leaves_a_project_that_opens() {
    let repo = repository("till");
    for wait_ms in (0..72).step_by(6) {
        let user = User::new();
        let root = user.path("till");
        copy(repo.path(), &root);
        let mut other = start(&user, &root);
        drop(other.stdin.take());
        std::thread::sleep(std::time::Duration::from_millis(wait_ms));
        let _ = other.kill();
        other.wait().unwrap();
        let record = user.open(&root);
        assert_eq!(user.open(&root), record);
        assert_eq!(user.how_many(), 1);
        let file = user.directory(&record).join("record.db");
        let whole = sorcerer_leyline_record::SqliteRecord::open(&file).unwrap();
        assert!(export(&whole, &mut std::io::sink()).unwrap().is_whole());
    }
}
