//! Which folders come to have one record, in random orders of what people do to folders. The
//! seeds are fixed, so each run of the test is the same.
//!
//! The model: a folder joins a record by itself only if all that was ever seen of it, and what
//! its other folders have now where they were seen, is the folder's own address and first
//! commit. Two things that nothing tells are let through: a folder that got another address and
//! was moved or taken away before it was opened again, and a copy put at the very path where
//! the folder was marked that it was copied from.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sorcerer_leyline_platform::files::identity_of;
use sorcerer_leyline_platform::testing::{allow_writing, cannot_here, forbid_writing};
use sorcerer_leyline_record::{Known, RecordError, RecordId, Records};
use sorcerer_leyline_testkit::TestRepo;

const ORDERS: u64 = 24;
const STEPS: usize = 60;
/// So few that folders come to be where others were.
const PATHS: usize = 5;

#[test]
fn no_order_of_what_people_do_joins_two_projects() {
    let test = "no_order_of_what_people_do_joins_two_projects";
    if identity_of(&std::env::temp_dir()).is_none() {
        return cannot_here(test, "the file system does not say when a folder was made");
    }
    let templates = ["one", "two"].map(|name| {
        let repo = TestRepo::new();
        repo.write("a.py", "").commit(name);
        repo
    });
    let (mut openings, mut joined, mut refused) = (0, 0, 0);
    for seed in 1..=ORDERS {
        let mut world = World::new(&templates, seed);
        for _ in 0..STEPS {
            world.step();
        }
        openings += world.openings;
        joined += world.joined;
        refused += world.refused;
    }
    // Else the orders would not show anything.
    assert!(openings > 300, "{openings} openings");
    assert!(joined > 20, "{joined} joined");
    assert!(refused > 0 || !world_has_rights(), "{refused} refused");
}

/// Without Git no two folders are one project, and each keeps its record wherever it is.
#[test]
fn no_order_of_what_people_do_mixes_up_folders_without_git() {
    if identity_of(&std::env::temp_dir()).is_none() {
        let test = "no_order_of_what_people_do_mixes_up_folders_without_git";
        return cannot_here(test, "the file system does not say when a folder was made");
    }
    for seed in 1..=ORDERS {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::in_folder(dir.path().join("records"));
        let at = |path: usize| dir.path().join(format!("path{path}"));
        let mut random = Random::of(seed);
        // What is at each path, by its number, and the record of each.
        let mut there: [Option<usize>; PATHS] = [None; PATHS];
        let mut of: Vec<Option<RecordId>> = Vec::new();
        for _ in 0..STEPS {
            let (one, other) = (random.below(PATHS), random.below(PATHS));
            match (random.below(6), there[one], there[other]) {
                (0 | 1, None, from) => {
                    match from {
                        Some(_) => copy(&at(other), &at(one)),
                        None => std::fs::create_dir(at(one)).unwrap(),
                    }
                    there[one] = Some(of.len());
                    of.push(None);
                }
                (2, Some(_), None) => {
                    std::fs::rename(at(one), at(other)).unwrap();
                    there.swap(one, other);
                }
                (3, Some(_), _) => {
                    std::fs::remove_dir_all(at(one)).unwrap();
                    there[one] = None;
                }
                (4 | 5, Some(it), _) => {
                    records.open(&at(one)).unwrap();
                    let Known::This(record) = records.of_project(&at(one)).unwrap() else {
                        panic!("order {seed}: {it} was opened");
                    };
                    let is_its_own = match of[it] {
                        Some(old) => old == record,
                        None => !of.contains(&Some(record)),
                    };
                    assert!(is_its_own, "order {seed}: {it} at {one} of {of:?}");
                    of[it] = Some(record);
                }
                _ => {}
            }
        }
        assert!(of.iter().flatten().count() > 1, "order {seed}");
    }
}

/// Whether a folder can be made that nothing can be written in. An administrator writes
/// everywhere.
fn world_has_rights() -> bool {
    let dir = tempfile::tempdir().unwrap();
    let is_so =
        forbid_writing(dir.path()).is_ok() && std::fs::write(dir.path().join("x"), "").is_err();
    allow_writing(dir.path()).unwrap();
    is_so
}

/// The same numbers for the same seed.
struct Random(u64);

impl Random {
    fn of(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// The next number below `end`.
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % end as u64) as usize
    }
}

/// The number of an address, or none.
type Address = Option<usize>;

#[derive(Clone, PartialEq, Debug)]
enum Where {
    There,
    /// On a disk that is out.
    Away,
    Deleted,
}

#[derive(Clone, Debug)]
struct Folder {
    path: usize,
    is: Where,
    address: Address,
    first_commit: usize,
    can_be_written: bool,
    record: Option<RecordId>,
    is_marked: bool,
    /// Where it was when it was last opened.
    seen_at: Option<usize>,
    /// Where the folders were marked that its marks came from.
    marks_from: BTreeSet<usize>,
    worktree: Option<PathBuf>,
}

struct World<'t> {
    templates: &'t [TestRepo; 2],
    dir: tempfile::TempDir,
    seed: u64,
    random: Random,
    folders: Vec<Folder>,
    /// All that was ever seen of each record.
    seen: BTreeMap<RecordId, BTreeSet<(Address, usize)>>,
    /// Records with something in them that nothing tells.
    let_through: BTreeSet<RecordId>,
    names: usize,
    log: Vec<String>,
    openings: usize,
    joined: usize,
    refused: usize,
}

impl World<'_> {
    fn new(templates: &[TestRepo; 2], seed: u64) -> World<'_> {
        World {
            templates,
            dir: tempfile::tempdir().unwrap(),
            seed,
            random: Random::of(seed),
            folders: Vec::new(),
            seen: BTreeMap::new(),
            let_through: BTreeSet::new(),
            names: 10,
            log: Vec::new(),
            openings: 0,
            joined: 0,
            refused: 0,
        }
    }

    fn step(&mut self) {
        match self.below(24) {
            0..=2 => self.clone_a_template(),
            3 | 4 => self.copy_one(),
            5 | 6 => self.move_one(),
            7 => self.delete_one(),
            8 => self.take_one_away(),
            9 => self.put_all_back(),
            10..=12 => self.give_an_address(),
            13 => self.change_rights(),
            14 => self.open_through_a_worktree(),
            15 => self.put_git_back(),
            _ => self.open_one(),
        }
    }

    fn clone_a_template(&mut self) {
        let Some(path) = self.a_free_path() else {
            return;
        };
        let first_commit = self.below(2);
        copy(self.templates[first_commit].path(), &self.at(path));
        let address = (self.below(5) != 0).then_some(first_commit);
        self.folders.push(Folder {
            path,
            is: Where::There,
            address,
            first_commit,
            can_be_written: true,
            record: None,
            is_marked: false,
            seen_at: None,
            marks_from: BTreeSet::new(),
            worktree: None,
        });
        let it = self.folders.len() - 1;
        self.write_address(it);
        self.say(format!("{it} is cloned to {path} from {address:?}"));
    }

    fn copy_one(&mut self) {
        let (Some(it), Some(path)) = (self.one_there(), self.a_free_path()) else {
            return;
        };
        copy(&self.at(self.folders[it].path), &self.at(path));
        allow_writing(&self.at(path).join(".git")).unwrap();
        let mut copied = self.folders[it].clone();
        if copied.is_marked {
            copied.marks_from.extend(copied.seen_at);
        }
        self.folders.push(Folder {
            path,
            can_be_written: true,
            record: None,
            is_marked: false,
            seen_at: None,
            worktree: None,
            ..copied
        });
        let copied = self.folders.len() - 1;
        self.say(format!("{copied} is copied to {path} from {it}"));
    }

    fn move_one(&mut self) {
        let (Some(it), Some(path)) = (self.one_there(), self.a_free_path()) else {
            return;
        };
        self.remove_worktree(it);
        std::fs::rename(self.at(self.folders[it].path), self.at(path)).unwrap();
        self.folders[it].path = path;
        self.say(format!("{it} is moved to {path}"));
    }

    fn delete_one(&mut self) {
        let Some(it) = self.one_there() else { return };
        self.remove_worktree(it);
        allow_writing(&self.git(it)).unwrap();
        std::fs::remove_dir_all(self.at(self.folders[it].path)).unwrap();
        self.folders[it].is = Where::Deleted;
        self.say(format!("{it} is deleted"));
    }

    fn take_one_away(&mut self) {
        let Some(it) = self.one_there() else { return };
        self.remove_worktree(it);
        std::fs::rename(self.at(self.folders[it].path), self.away(it)).unwrap();
        self.folders[it].is = Where::Away;
        self.say(format!("{it} is taken away"));
    }

    fn put_all_back(&mut self) {
        for it in 0..self.folders.len() {
            let back = self.at(self.folders[it].path);
            if self.folders[it].is == Where::Away && !back.exists() {
                std::fs::rename(self.away(it), back).unwrap();
                self.folders[it].is = Where::There;
                self.say(format!("{it} is back"));
            }
        }
    }

    fn give_an_address(&mut self) {
        let Some(it) = self.one_there() else { return };
        self.names += 1;
        self.folders[it].address = match self.below(5) {
            0 => None,
            1 => Some(0),
            _ => Some(self.names),
        };
        self.write_address(it);
        self.say(format!(
            "{it} has the address {:?}",
            self.folders[it].address
        ));
    }

    /// As from a backup: the folder is another one, with the same marks.
    fn put_git_back(&mut self) {
        let Some(it) = self.one_there() else { return };
        self.remove_worktree(it);
        let (git, backup) = (self.git(it), self.dir.path().join("backup"));
        allow_writing(&git).unwrap();
        copy(&git, &backup);
        std::fs::remove_dir_all(&git).unwrap();
        std::fs::rename(&backup, &git).unwrap();
        let folder = &mut self.folders[it];
        if folder.is_marked {
            folder.marks_from.extend(folder.seen_at);
        }
        folder.is_marked = false;
        folder.can_be_written = true;
        self.say(format!("{it} has its Git folder from a backup"));
    }

    fn change_rights(&mut self) {
        let Some(it) = self.one_there() else { return };
        let git = self.git(it);
        let is_so = forbid_writing(&git).is_ok() && std::fs::write(git.join("x"), "").is_err();
        self.folders[it].can_be_written = !self.folders[it].can_be_written || !is_so;
        if self.folders[it].can_be_written {
            allow_writing(&git).unwrap();
        }
        let can = self.folders[it].can_be_written;
        self.say(format!("{it} can be written: {can}"));
    }

    fn open_through_a_worktree(&mut self) {
        let Some(it) = self.one_there() else { return };
        if self.folders[it].worktree.is_some() || !self.folders[it].can_be_written {
            return;
        }
        self.names += 1;
        let worktree = self.dir.path().join(format!("worktree{}", self.names));
        // In place of `git worktree add`, which would take most of the test's time.
        let own = self.git(it).join("worktrees").join(self.names.to_string());
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir(&worktree).unwrap();
        let points = |to: &Path| format!("{}\n", to.display());
        std::fs::copy(self.git(it).join("HEAD"), own.join("HEAD")).unwrap();
        std::fs::write(own.join("commondir"), "../..\n").unwrap();
        std::fs::write(own.join("gitdir"), points(&worktree.join(".git"))).unwrap();
        std::fs::write(worktree.join(".git"), format!("gitdir: {}", points(&own))).unwrap();
        self.say(format!("{it} has a worktree"));
        self.folders[it].worktree = Some(worktree.clone());
        self.open(it, &worktree);
    }

    fn open_one(&mut self) {
        let Some(it) = self.one_there() else { return };
        let root = self.at(self.folders[it].path);
        self.open(it, &root);
    }

    fn open(&mut self, it: usize, root: &Path) {
        self.openings += 1;
        let records = Records::in_folder(self.dir.path().join("records"));
        let known = records.of_project(root).unwrap();
        if let Err(error) = records.open(root) {
            let folder = &self.folders[it];
            let nothing_tells =
                !folder.can_be_written && !folder.is_marked && folder.address.is_none();
            let is_refusal = matches!(error, RecordError::NoMark { .. });
            assert!(is_refusal && nothing_tells, "{error}\n{}", self.told());
            self.refused += 1;
            return;
        }
        let Known::This(record) = records.of_project(root).unwrap() else {
            panic!("{it} was opened\n{}", self.told());
        };
        self.say(format!("{it} is opened: {}", record.to_hex()));
        if let Some(old) = self.folders[it].record.filter(|old| *old != record) {
            let is_told = matches!(known, Known::New { alike } if alike.contains(&old));
            assert!(
                is_told,
                "{it} left its record without a word\n{}",
                self.told()
            );
        }
        self.look_at(it, record);
    }

    fn look_at(&mut self, it: usize, record: RecordId) {
        let folder = self.folders[it].clone();
        if folder.is_marked {
            assert_eq!(folder.record, Some(record), "{it}\n{}", self.told());
        } else if folder.record != Some(record) && self.seen.contains_key(&record) {
            self.joined += 1;
            if folder.marks_from.contains(&folder.path) {
                self.let_through.insert(record);
            }
            let is_one = self.is_all_of(record, &folder);
            assert!(is_one, "{it} was joined\n{}", self.told());
        }
        let known = (folder.address, folder.first_commit);
        self.seen.entry(record).or_default().insert(known);
        let folder = &mut self.folders[it];
        folder.record = Some(record);
        folder.is_marked |= folder.can_be_written;
        folder.seen_at = Some(folder.path);
    }

    fn is_all_of(&self, record: RecordId, folder: &Folder) -> bool {
        let known = (folder.address, folder.first_commit);
        let mut others = self.folders.iter().filter(|o| {
            let is_where_it_was = o.is == Where::There && o.seen_at == Some(o.path);
            o.record == Some(record) && is_where_it_was
        });
        self.let_through.contains(&record)
            || self.seen[&record].iter().all(|seen| *seen == known)
                && others.all(|other| (other.address, other.first_commit) == known)
    }

    /// Without Git's program, which would take most of the test's time.
    fn write_address(&self, it: usize) {
        let folder = &self.folders[it];
        let address = folder
            .address
            .map(|address| format!("[remote \"origin\"]\n\turl = https://example.com/{address}\n"));
        let core = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n";
        let text = format!("{core}{}", address.unwrap_or_default());
        std::fs::write(self.git(it).join("config"), text).unwrap();
    }

    fn remove_worktree(&mut self, it: usize) {
        if let Some(worktree) = self.folders[it].worktree.take() {
            std::fs::remove_dir_all(worktree).unwrap();
        }
    }

    fn at(&self, path: usize) -> PathBuf {
        self.dir.path().join(format!("path{path}"))
    }

    fn git(&self, it: usize) -> PathBuf {
        self.at(self.folders[it].path).join(".git")
    }

    fn away(&self, it: usize) -> PathBuf {
        self.dir.path().join(format!("away{it}"))
    }

    fn a_free_path(&mut self) -> Option<usize> {
        let free: Vec<usize> = (0..PATHS).filter(|p| !self.at(*p).exists()).collect();
        self.one_of(&free)
    }

    fn one_there(&mut self) -> Option<usize> {
        let all = self.folders.iter().enumerate();
        let there = all.filter(|(_, folder)| folder.is == Where::There);
        let there: Vec<usize> = there.map(|(it, _)| it).collect();
        self.one_of(&there)
    }

    fn one_of(&mut self, those: &[usize]) -> Option<usize> {
        (!those.is_empty()).then(|| those[self.below(those.len())])
    }

    fn below(&mut self, end: usize) -> usize {
        self.random.below(end)
    }

    fn say(&mut self, what: String) {
        self.log.push(what);
    }

    fn told(&self) -> String {
        format!("order {}:\n{}", self.seed, self.log.join("\n"))
    }
}

/// Else the folder of the test could not be deleted.
impl Drop for World<'_> {
    fn drop(&mut self) {
        for it in 0..self.folders.len() {
            let git = match self.folders[it].is {
                Where::There => self.git(it),
                Where::Away => self.away(it).join(".git"),
                Where::Deleted => continue,
            };
            let _ = allow_writing(&git);
        }
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}
