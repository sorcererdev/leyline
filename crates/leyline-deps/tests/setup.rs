//! `setup` in the library (design 6.2): installing a language's indexer into the user's
//! folder and proving the copy before it takes its final name. The installer here is
//! always a stand-in the test writes, named through the recipe's variable; it writes a
//! stand-in indexer at the recipe's program, as an installer writes the program it
//! installs. Nothing is fetched, and nothing installed on this machine is used: the
//! helper is a stand-in too, named through its variable.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::testing::FakeIndex;
use sorcerer_leyline_deps::{
    DepsConfig, SetupConfig, SetupDone, SetupError, config_of, copy_dir, installed, setup, setup_of,
};
use sorcerer_leyline_lang::Language;
use sorcerer_leyline_platform::{files, paths, testing};
use sorcerer_leyline_testkit::{StandIn, copy_stand_in, helper_program};

const INSTALLER_ENV: &str = "TEST_SETUP_INSTALLER";
/// The installer's name in the recipe, and the name of the stand-in that plays it.
const INSTALLER: &str = "stand-in-installer";

fn python() -> &'static Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

fn config() -> DepsConfig {
    config_of(python()).expect("python has a deps.toml").clone()
}

/// The registered recipe with the installer replaced by the test's own: the version,
/// files, program and sample are the real ones.
fn recipe() -> SetupConfig {
    let mut recipe = setup_of(python()).expect("python has a setup.toml").clone();
    recipe.installer = INSTALLER.to_string();
    recipe.installer_env = INSTALLER_ENV.to_string();
    recipe.args = vec!["ci".to_string(), "--from-the-lockfile".to_string()];
    recipe
}

/// The place of the recipe's program in the copy at `dir`, a component at a time.
fn program_place(dir: &Path) -> PathBuf {
    Path::new(&recipe().program)
        .components()
        .fold(dir.to_path_buf(), |path, c| path.join(c))
}

/// The program the system would run at that place, as the folder holds it.
fn program_in(dir: &Path) -> Option<PathBuf> {
    let place = program_place(dir);
    files::program_on(place.parent()?, place.file_name()?.to_str()?)
}

/// What a stand-in indexer does: it gives `version` when its first argument is
/// `--version`; asked to index, it writes exactly `bytes` at the path after `--output`.
fn indexes<'a>(indexer: &'a mut StandIn, version: &str, bytes: &[u8]) -> &'a mut StandIn {
    indexer.version_first(version).write_output(bytes)
}

/// A stand-in indexer, for an installer to write, that gives `version` and, asked to
/// index, writes a real index holding the recipe's sample.
fn indexer(version: &str) -> StandIn {
    indexer_writing(version, &sample_index(&recipe().sample.path))
}

/// A stand-in indexer, for an installer to write, that gives `version` and, asked to
/// index, writes exactly `bytes`.
fn indexer_writing(version: &str, bytes: &[u8]) -> StandIn {
    let mut indexer = unplaced();
    indexes(&mut indexer, version, bytes);
    indexer
}

/// A stand-in that does nothing yet, for an installer to write: where an installer
/// writes it is the installer's step, so its own folder and name are never used.
fn unplaced() -> StandIn {
    StandIn::new(Path::new("."), "indexer")
}

/// Writes at `place` (with the system's extension for a program) the stand-in indexer
/// of [`indexer`], and answers its path.
fn write_indexer(place: &Path, version: &str) -> PathBuf {
    let name = place.file_name().and_then(OsStr::to_str).expect("a name");
    let mut indexer = StandIn::new(place.parent().expect("a folder"), name);
    indexes(&mut indexer, version, &sample_index(&recipe().sample.path));
    indexer.write()
}

/// A real index, as an indexer would write it, of the recipe's sample text at `path`.
fn sample_index(path: &str) -> Vec<u8> {
    FakeIndex::new(python(), &[(path, recipe().sample.text.as_str())]).scip()
}

/// One test's places: the user's folder, the installer and the file it counts its runs
/// in, the helper, and a `PATH` directory that holds nothing.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    installer: PathBuf,
    counter: PathBuf,
    node: PathBuf,
    empty_bin: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        Fixture::with_home(&[OsStr::new("home")])
    }

    /// The user's folder at these components under the test's directory.
    fn with_home(components: &[&OsStr]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mut home = root.clone();
        for c in components {
            home.push(c);
        }
        let empty_bin = root.join("empty-bin");
        std::fs::create_dir(&empty_bin).unwrap();
        let tools = root.join("tools");
        std::fs::create_dir(&tools).unwrap();
        let mut fixture = Fixture {
            installer: PathBuf::new(),
            counter: root.join("runs"),
            node: helper_program(&tools),
            home,
            root,
            empty_bin,
            _dir: dir,
        };
        fixture.installer = fixture.installs(&indexer("0.6.8"));
        fixture
    }

    /// The installer counts its run, checks the recipe's file is there, and writes the
    /// recipe's program, this stand-in indexer. Answers the installer's path.
    fn installs(&self, indexer: &StandIn) -> PathBuf {
        self.installs_after(None, indexer)
    }

    /// As [`Fixture::installs`], after waiting `wait_ms` milliseconds first when given.
    fn installs_after(&self, wait_ms: Option<u64>, indexer: &StandIn) -> PathBuf {
        let mut installer = StandIn::new(&self.root, INSTALLER);
        if let Some(ms) = wait_ms {
            installer.sleep_ms(ms);
        }
        installer
            .log(&self.counter)
            .unless_exists(Path::new("package.json"), |s| {
                s.stderr("no package.json\n").exit(1);
            })
            .write_stand_in(Path::new(&recipe().program), indexer)
            .write()
    }

    /// The installer counts its run, then does what `steps` add.
    fn installer_does(&self, steps: impl FnOnce(&mut StandIn)) {
        let mut installer = StandIn::new(&self.root, INSTALLER);
        installer.log(&self.counter);
        steps(&mut installer);
        installer.write();
    }

    fn runs(&self) -> usize {
        std::fs::read_to_string(&self.counter).map_or(0, |t| t.lines().count())
    }

    fn final_dir(&self) -> PathBuf {
        copy_dir(
            &self.home,
            python().name,
            &config().indexer,
            &recipe().version,
        )
    }

    fn installed(&self) -> bool {
        installed(&self.home, python(), &config(), &recipe())
    }

    /// The directories beside the final one, the final one included, by name.
    fn folders(&self) -> Vec<OsString> {
        let parent = self.final_dir().parent().unwrap().to_path_buf();
        let Ok(entries) = std::fs::read_dir(&parent) else {
            return Vec::new();
        };
        let mut names: Vec<OsString> = entries
            .map(|e| e.unwrap())
            .filter(|e| e.file_type().unwrap().is_dir())
            .map(|e| e.file_name())
            .collect();
        names.sort();
        names
    }

    fn final_name(&self) -> OsString {
        self.final_dir().file_name().unwrap().to_os_string()
    }

    /// The variables: the installer's and the helper's, nothing else.
    fn env(&self) -> impl Fn(&str) -> Option<OsString> + Sync + use<> {
        let installer = self.installer.as_os_str().to_owned();
        let node = self.node.as_os_str().to_owned();
        move |name: &str| match name {
            INSTALLER_ENV => Some(installer.clone()),
            "LEYLINE_NODE" => Some(node.clone()),
            _ => None,
        }
    }

    /// The helper's variable alone.
    fn node_only(&self) -> impl Fn(&str) -> Option<OsString> + use<> {
        let node = self.node.as_os_str().to_owned();
        move |name: &str| (name == "LEYLINE_NODE").then(|| node.clone())
    }

    fn path(&self) -> OsString {
        std::env::join_paths([&self.empty_bin]).unwrap()
    }

    fn setup(&self) -> Result<SetupDone, SetupError> {
        self.setup_with(&self.env(), &|_| {})
    }

    fn setup_with(
        &self,
        env: &dyn Fn(&str) -> Option<OsString>,
        say: &dyn Fn(&str),
    ) -> Result<SetupDone, SetupError> {
        let path = self.path();
        setup(
            python(),
            &config(),
            &recipe(),
            &self.home,
            env,
            Some(&path),
            say,
        )
    }
}

#[test]
fn it_installs_and_proves() {
    let f = Fixture::new();
    assert!(!f.installed());
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    let dir = f.final_dir();
    for name in &recipe().files {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(Some(text.as_str()), python().setup_file(name), "{name}");
    }
    let program = program_in(&dir);
    assert!(program.as_ref().is_some_and(|p| p.is_file()), "{program:?}");
    assert!(f.installed());
    assert_eq!(f.folders(), [f.final_name()]);
    assert_eq!(f.runs(), 1);
}

#[test]
fn the_second_run_fetches_nothing() {
    let f = Fixture::new();
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert_eq!(f.setup(), Ok(SetupDone::AlreadyInstalled));
    assert_eq!(f.runs(), 1);
    assert_eq!(f.folders(), [f.final_name()]);
}

#[test]
fn a_failing_installer_leaves_nothing() {
    let f = Fixture::new();
    // It leaves half a tree in its folder, says things, and fails.
    f.installer_does(|s| {
        s.write_stand_in(Path::new("half/done/partial"), &unplaced())
            .stderr("npm notice something\n")
            .stderr("the last line\n")
            .stdout("\n")
            .exit(3);
    });
    assert_eq!(
        f.setup(),
        Err(SetupError::Installer {
            reason: "the last line".to_string()
        })
    );
    assert_eq!(f.folders(), Vec::<OsString>::new());
    assert!(!f.installed());
}

#[test]
fn a_loud_installer_gives_one_line() {
    let f = Fixture::new();
    // Megabytes on both outputs, then a last line.
    f.installer_does(|s| {
        s.both_repeat(
            &format!("{}\n", "x".repeat(100)),
            &format!("{}\n", "y".repeat(100)),
            20000,
        )
        .stderr("it gave up\n")
        .exit(1);
    });
    match f.setup() {
        Err(SetupError::Installer { reason }) => assert_eq!(reason, "it gave up"),
        other => panic!("{other:?}"),
    }
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_wrong_version_leaves_nothing() {
    let f = Fixture::new();
    f.installs(&indexer("0.6.7"));
    // A program of the right version by the variable and on PATH: the copy is what is
    // proved, never another.
    let elsewhere = f.root.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let good = write_indexer(&elsewhere.join("scip-python"), "0.6.8");
    let installer = f.installer.clone();
    let node = f.node.clone();
    let env = move |name: &str| match name {
        INSTALLER_ENV => Some(installer.clone().into_os_string()),
        "LEYLINE_NODE" => Some(node.clone().into_os_string()),
        "LEYLINE_SCIP_PYTHON" => Some(good.clone().into_os_string()),
        _ => None,
    };
    let path = std::env::join_paths([&elsewhere]).unwrap();
    let got = setup(
        python(),
        &config(),
        &recipe(),
        &f.home,
        &env,
        Some(&path),
        &|_| {},
    );
    match got {
        Err(SetupError::NotProved { reason }) => {
            assert!(reason.contains("0.6.7"), "{reason}");
            assert!(reason.contains("0.6.8"), "{reason}");
            assert!(!reason.contains('\n'));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f.folders(), Vec::<OsString>::new());
    assert!(!f.installed());
}

#[test]
fn a_copy_that_cannot_index_is_not_proved() {
    let f = Fixture::new();
    let mut copy = unplaced();
    copy.version_first("0.6.8").exit(0);
    f.installs(&copy);
    match f.setup() {
        Err(SetupError::NotProved { reason }) => {
            assert!(reason.contains("no index"), "{reason}");
            assert!(!reason.contains('\n'));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_copy_that_writes_what_is_not_an_index_is_not_proved() {
    let f = Fixture::new();
    f.installs(&indexer_writing("0.6.8", b"index"));
    match f.setup() {
        Err(SetupError::NotProved { reason }) => {
            assert!(reason.contains("on a one-file tree"), "{reason}");
            assert!(reason.contains("cannot be read"), "{reason}");
            assert!(!reason.contains('\n'), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f.folders(), Vec::<OsString>::new());
    assert!(!f.installed());
}

#[test]
fn a_copy_whose_index_does_not_hold_the_sample_is_not_proved() {
    let f = Fixture::new();
    f.installs(&indexer_writing("0.6.8", &sample_index("elsewhere.py")));
    match f.setup() {
        Err(SetupError::NotProved { reason }) => {
            assert!(reason.contains(&recipe().sample.path), "{reason}");
            assert!(!reason.contains('\n'), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(f.folders(), Vec::<OsString>::new());
    assert!(!f.installed());
}

#[test]
fn the_trial_tree_is_made_as_for_a_real_run() {
    let f = Fixture::new();
    // The copy records the names in the tree it runs in, and a copy of that tree, with
    // the files the language's `deps.toml` writes there, before writing its index.
    let listing = f.root.join("listing");
    let seen = f.root.join("seen");
    let mut copy = unplaced();
    copy.version_first("0.6.8")
        .record_listing(Path::new("."), &listing)
        .copy_tree(&seen)
        .write_output(&sample_index(&recipe().sample.path));
    f.installs(&copy);
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    let mut expected: Vec<String> = config()
        .write
        .iter()
        .map(|w| w.path.split('/').next().unwrap().to_string())
        .collect();
    expected.push(recipe().sample.path.split('/').next().unwrap().to_string());
    expected.sort();
    expected.dedup();
    let mut got: Vec<String> = std::fs::read_to_string(&listing)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    got.sort();
    assert_eq!(got, expected);
    assert!(
        !config().write.is_empty(),
        "the language writes its configuration"
    );
    for file in &config().write {
        let written = std::fs::read_to_string(seen.join(&file.path)).unwrap();
        assert_eq!(written, file.text, "{}", file.path);
    }
}

#[test]
fn an_installer_that_makes_no_program_is_not_proved() {
    let f = Fixture::new();
    f.installer_does(|s| {
        s.exit(0);
    });
    assert!(matches!(f.setup(), Err(SetupError::NotProved { .. })));
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_missing_helper_stops_before_the_installer() {
    let f = Fixture::new();
    let installer = f.installer.clone();
    let env = move |name: &str| (name == INSTALLER_ENV).then(|| installer.clone().into());
    assert_eq!(
        f.setup_with(&env, &|_| {}),
        Err(SetupError::Missing {
            program: "node".to_string(),
            program_env: "LEYLINE_NODE".to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_helper_named_by_its_variable_and_not_runnable() {
    let f = Fixture::new();
    let installer = f.installer.clone();
    let nonexistent = f.root.join("nonexistent").join("node");
    let env = move |name: &str| match name {
        INSTALLER_ENV => Some(installer.clone().into_os_string()),
        "LEYLINE_NODE" => Some(nonexistent.clone().into_os_string()),
        _ => None,
    };
    assert_eq!(
        f.setup_with(&env, &|_| {}),
        Err(SetupError::Unusable {
            program: "node".to_string(),
            program_env: "LEYLINE_NODE".to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_missing_installer() {
    let f = Fixture::new();
    let missing = Err(SetupError::Missing {
        program: INSTALLER.to_string(),
        program_env: INSTALLER_ENV.to_string(),
    });
    // Not named, and not on PATH.
    assert_eq!(f.setup_with(&f.node_only(), &|_| {}), missing);
    // Named, and not something that can be run.
    let plain = f.root.join("plain");
    std::fs::write(&plain, "not a program").unwrap();
    let node = f.node.clone();
    let unusable = move |name: &str| match name {
        INSTALLER_ENV => Some(plain.clone().into_os_string()),
        "LEYLINE_NODE" => Some(node.clone().into_os_string()),
        _ => None,
    };
    assert_eq!(
        f.setup_with(&unusable, &|_| {}),
        Err(SetupError::Unusable {
            program: INSTALLER.to_string(),
            program_env: INSTALLER_ENV.to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn the_installer_is_found_on_path() {
    let f = Fixture::new();
    // Under its own name (with the system's extension for a program).
    let name = f.installer.file_name().unwrap();
    copy_stand_in(&f.installer, &f.empty_bin.join(name));
    assert_eq!(
        f.setup_with(&f.node_only(), &|_| {}),
        Ok(SetupDone::Installed)
    );
    assert!(f.installed());
}

#[test]
fn a_leftover_folder_is_ignored() {
    let f = Fixture::new();
    // What a killed run could leave beside the final name: a whole-looking copy of the
    // right version, under a name of the kind a run uses.
    let parent = f.final_dir().parent().unwrap().to_path_buf();
    let name = format!(
        ".{}.new-1-0-0",
        f.final_dir().file_name().unwrap().display()
    );
    let leftover = parent.join(&name);
    let program = program_place(&leftover);
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    write_indexer(&program, "0.6.8");
    std::fs::write(leftover.join("marker"), "left").unwrap();
    assert!(!f.installed());

    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert_eq!(f.runs(), 1);
    assert!(f.installed());
    assert!(!f.final_dir().join("marker").exists());
    let mut expected = vec![f.final_name()];
    if leftover.exists() {
        assert_eq!(
            std::fs::read_to_string(leftover.join("marker")).unwrap(),
            "left"
        );
        expected.insert(0, OsString::from(&name));
    }
    assert_eq!(f.folders(), expected);
}

#[test]
fn a_damaged_copy_is_replaced() {
    let f = Fixture::new();
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    let place = program_place(&f.final_dir());
    let program = program_in(&f.final_dir()).expect("the copy's program");
    let mut runs = 1;

    // Its program deleted.
    std::fs::remove_file(&program).unwrap();
    assert!(!f.installed());
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(f.installed());
    runs += 1;
    assert_eq!(f.runs(), runs);

    // Its program no longer executable.
    testing::set_mode(&program, 0o644).unwrap();
    if testing::mode_of(&program).unwrap().is_some() {
        assert!(!f.installed());
        assert_eq!(f.setup(), Ok(SetupDone::Installed));
        assert!(f.installed());
        runs += 1;
        assert_eq!(f.runs(), runs);
    } else {
        testing::cannot_here(
            "a_damaged_copy_is_replaced",
            "files have no mode, so a copy cannot lose its right to run",
        );
    }

    // In its program's place, a file that is not a program: no right to run where
    // files have a mode, no program's extension where a program is known by it.
    std::fs::remove_file(&program).unwrap();
    files::create_new_plain(&place)
        .and_then(|mut file| file.write_all(b"not a program"))
        .unwrap();
    assert!(!f.installed());
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(f.installed());
    runs += 1;
    assert_eq!(f.runs(), runs);

    // Its program there and runnable, but not the pinned version.
    write_indexer(&place, "0.6.7");
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    runs += 1;
    assert_eq!(f.runs(), runs);
    assert_eq!(f.folders(), [f.final_name()]);
}

#[test]
fn two_at_once_leave_one_whole_copy() {
    for _ in 0..5 {
        let f = Fixture::new();
        // Slow enough that both are installing at once.
        f.installs_after(Some(200), &indexer("0.6.8"));
        let barrier = Barrier::new(2);
        let env = f.env();
        let results: Vec<_> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        f.setup_with(&env, &|_| {})
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for result in &results {
            assert!(result.is_ok(), "{results:?}");
        }
        assert!(results.contains(&Ok(SetupDone::Installed)), "{results:?}");
        assert!(f.installed());
        assert_eq!(f.folders(), [f.final_name()]);
    }
}

#[test]
fn an_installer_that_waits_on_input_ends() {
    let f = Fixture::new();
    f.installer_does(|s| {
        s.read_line_or("standard input is closed", 1).exit(0);
    });
    let start = Instant::now();
    assert_eq!(
        f.setup(),
        Err(SetupError::Installer {
            reason: "standard input is closed".to_string()
        })
    );
    assert!(start.elapsed() < Duration::from_secs(30));
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn say_tells_before_it_fetches() {
    let f = Fixture::new();
    // Each line, with whether the installer had run when it was said.
    let lines: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    let say = |line: &str| {
        lines
            .lock()
            .unwrap()
            .push((line.to_string(), f.counter.exists()));
    };
    assert_eq!(f.setup_with(&f.env(), &say), Ok(SetupDone::Installed));
    let lines = lines.into_inner().unwrap();
    for line in &lines {
        assert!(!line.0.contains('\n'), "{line:?}");
    }
    let before: Vec<&str> = lines
        .iter()
        .filter(|(_, ran)| !ran)
        .map(|(l, _)| l.as_str())
        .collect();
    let told = |what: &str| before.iter().any(|l| l.contains(what));
    assert!(told("scip-python"), "{lines:?}");
    assert!(told("0.6.8"), "{lines:?}");
    assert!(
        told("stand-in-installer ci --from-the-lockfile"),
        "{lines:?}"
    );
    assert!(told(&f.final_dir().display().to_string()), "{lines:?}");
    // Each line comes before its step: the last is the check, and what was done is the
    // caller's to say.
    let last = &lines.last().unwrap().0;
    assert!(last.starts_with("checking scip-python 0.6.8"), "{lines:?}");
    assert!(
        lines.iter().all(|(l, _)| !l.contains("is installed")),
        "{lines:?}"
    );

    // Already installed: nothing to do, so nothing said, and nothing fetched.
    let again: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let say = |line: &str| again.lock().unwrap().push(line.to_string());
    assert_eq!(
        f.setup_with(&f.env(), &say),
        Ok(SetupDone::AlreadyInstalled)
    );
    let again = again.into_inner().unwrap();
    assert_eq!(again, Vec::<String>::new());
}

#[test]
fn an_odd_home_is_used_as_it_is() {
    // Spaces.
    let f = Fixture::with_home(&[OsStr::new("a home"), OsStr::new("with spaces")]);
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(f.installed());
    assert!(
        f.final_dir()
            .starts_with(f.root.join("a home").join("with spaces"))
    );

    // A name that is not UTF-8: used where the file system takes it; where it does not
    // (APFS refuses one), `setup` fails with one line, and leaves nothing.
    let mut odd = OsString::from("not ");
    odd.push(testing::name_not_utf8());
    odd.push(" utf-8");
    assert_eq!(odd.to_str(), None);
    let f = Fixture::with_home(&[OsStr::new("a home"), &odd]);
    // Where the platform says the system keeps such a folder name, the home must be made:
    // a failure there is no refusal by the file system.
    let kept = testing::folder_named_not_utf8(&f.root).is_some();
    let taken = std::fs::create_dir_all(&f.home).is_ok();
    assert!(taken || !kept, "{}", f.home.display());
    match f.setup() {
        Ok(SetupDone::Installed) if taken => {
            assert!(f.installed());
            assert!(f.final_dir().starts_with(f.root.join("a home").join(&odd)));
        }
        Err(SetupError::Local { reason }) if !taken => {
            assert!(!reason.contains('\n'), "{reason}");
            assert!(!f.installed());
        }
        other => panic!("taken: {taken}, {other:?}"),
    }
}

#[test]
fn a_leftover_older_than_a_day_is_removed() {
    let f = Fixture::new();
    let parent = f.final_dir().parent().unwrap().to_path_buf();
    let name = format!(
        ".{}.new-1-0-0",
        f.final_dir().file_name().unwrap().display()
    );
    let leftover = parent.join(&name);
    std::fs::create_dir_all(leftover.join("node_modules")).unwrap();
    let two_days = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    paths::set_directory_modified(&leftover, two_days).unwrap();
    // Something else beside it, of no run's naming, is never touched.
    let other = parent.join("someone-elses");
    std::fs::create_dir(&other).unwrap();
    paths::set_directory_modified(&other, two_days).unwrap();

    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(!leftover.exists());
    assert!(other.exists());
}
