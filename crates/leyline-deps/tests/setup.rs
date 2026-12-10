//! `setup` in the library (design 6.2): installing a language's indexer into the user's
//! folder and proving the copy before it takes its final name. The installer here is
//! always a shell script the test writes, named through the recipe's variable; it makes
//! a stand-in indexer, another shell script. Nothing is fetched, and nothing installed
//! on this machine is used: the helper is `/bin/sh`, named through its variable.
#![cfg(unix)]

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::testing::FakeIndex;
use sorcerer_leyline_deps::{
    DepsConfig, SetupConfig, SetupDone, SetupError, config_of, copy_dir, installed, setup, setup_of,
};
use sorcerer_leyline_lang::Language;

const INSTALLER_ENV: &str = "TEST_SETUP_INSTALLER";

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
    recipe.installer = "stand-in-installer".to_string();
    recipe.installer_env = INSTALLER_ENV.to_string();
    recipe.args = vec!["ci".to_string(), "--from-the-lockfile".to_string()];
    recipe
}

/// An executable script at `path` with the given body after `#!/bin/sh`.
fn script(path: &Path, body: &str) -> PathBuf {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

/// A stand-in indexer that gives `version` and, asked to index, writes a real index
/// holding the recipe's sample at the path after `--output`.
fn indexer(version: &str) -> String {
    indexer_writing(version, &sample_index(&recipe().sample.path))
}

/// A real index, as an indexer would write it, of the recipe's sample text at `path`.
fn sample_index(path: &str) -> Vec<u8> {
    FakeIndex::new(python(), &[(path, recipe().sample.text.as_str())]).scip()
}

/// A stand-in indexer that gives `version` and, asked to index, writes exactly `bytes`
/// at the path after `--output`: by the shell's own `printf`, as the child's `PATH`
/// holds nothing but the helpers.
fn indexer_writing(version: &str, bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut escaped = String::new();
    for b in bytes {
        write!(escaped, "\\0{b:03o}").unwrap();
    }
    format!(
        "if [ \"$1\" = --version ]; then echo '{version}'; exit 0; fi\n\
         while [ $# -gt 0 ]; do\n\
           if [ \"$1\" = --output ]; then printf '%b' '{escaped}' > \"$2\"; exit 0; fi\n\
           shift\n\
         done\n\
         echo 'no --output' >&2; exit 1"
    )
}

/// One test's places: the user's folder, the installer and the file it counts its runs
/// in, and a `PATH` directory that holds nothing.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    installer: PathBuf,
    counter: PathBuf,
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
        let fixture = Fixture {
            installer: root.join("installer"),
            counter: root.join("runs"),
            home,
            root,
            empty_bin,
            _dir: dir,
        };
        fixture.installs(&indexer("0.6.8"));
        fixture
    }

    /// The installer counts its run, checks the recipe's file is there, and makes the
    /// recipe's program with this body.
    fn installs(&self, indexer_body: &str) {
        let program = recipe().program;
        let body = format!(
            "echo run >> '{counter}'\n\
             test -f package.json || {{ echo 'no package.json' >&2; exit 1; }}\n\
             mkdir -p \"$(dirname '{program}')\"\n\
             cat > '{program}' <<'END_OF_INDEXER'\n\
             #!/bin/sh\n\
             {indexer_body}\n\
             END_OF_INDEXER\n\
             chmod +x '{program}'",
            counter = self.counter.display(),
        );
        script(&self.installer, &body);
    }

    /// The installer counts its run, then does what `body` says.
    fn installer_does(&self, body: &str) {
        script(
            &self.installer,
            &format!("echo run >> '{}'\n{body}", self.counter.display()),
        );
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
        move |name: &str| match name {
            INSTALLER_ENV => Some(installer.clone()),
            "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
            _ => None,
        }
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
    assert!(dir.join(recipe().program).is_file());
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
    f.installer_does(
        "mkdir -p half/done; echo 'npm notice something' >&2\n\
         echo 'the last line' >&2\necho\nexit 3",
    );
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
    f.installer_does(
        "i=0; while [ $i -lt 20000 ]; do\n\
           echo 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'\n\
           echo 'yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy' >&2\n\
           i=$((i+1))\n\
         done\n\
         echo 'it gave up' >&2; exit 1",
    );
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
    let good = script(&elsewhere.join("scip-python"), &indexer("0.6.8"));
    let installer = f.installer.clone();
    let env = move |name: &str| match name {
        INSTALLER_ENV => Some(installer.clone().into_os_string()),
        "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
        "MONTJOIE_SCIP_PYTHON" => Some(good.clone().into_os_string()),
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
    f.installs("if [ \"$1\" = --version ]; then echo 0.6.8; exit 0; fi\nexit 0");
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
    // The copy records the tree it runs in, and the text of each file the language's
    // `deps.toml` writes there, before writing its index.
    let listing = f.root.join("listing");
    let mut record = format!("/bin/ls -A > '{}'\n", listing.display());
    for (i, file) in config().write.iter().enumerate() {
        record.push_str(&format!(
            "/bin/cat '{}' > '{}'\n",
            file.path,
            f.root.join(format!("written-{i}")).display()
        ));
    }
    let body = indexer("0.6.8").replacen(
        "while [ $# -gt 0 ]",
        &format!("{record}while [ $# -gt 0 ]"),
        1,
    );
    f.installs(&body);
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
    for (i, file) in config().write.iter().enumerate() {
        let written = std::fs::read_to_string(f.root.join(format!("written-{i}"))).unwrap();
        assert_eq!(written, file.text, "{}", file.path);
    }
}

#[test]
fn an_installer_that_makes_no_program_is_not_proved() {
    let f = Fixture::new();
    f.installer_does("exit 0");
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
            program_env: "MONTJOIE_NODE".to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_helper_named_by_its_variable_and_not_runnable() {
    let f = Fixture::new();
    let installer = f.installer.clone();
    let env = move |name: &str| match name {
        INSTALLER_ENV => Some(installer.clone().into_os_string()),
        "MONTJOIE_NODE" => Some(OsString::from("/nonexistent/node")),
        _ => None,
    };
    assert_eq!(
        f.setup_with(&env, &|_| {}),
        Err(SetupError::Unusable {
            program: "node".to_string(),
            program_env: "MONTJOIE_NODE".to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn a_missing_installer() {
    let f = Fixture::new();
    let missing = Err(SetupError::Missing {
        program: "stand-in-installer".to_string(),
        program_env: INSTALLER_ENV.to_string(),
    });
    // Not named, and not on PATH.
    let unset = |name: &str| (name == "MONTJOIE_NODE").then(|| OsString::from("/bin/sh"));
    assert_eq!(f.setup_with(&unset, &|_| {}), missing);
    // Named, and not something that can be run.
    let plain = f.root.join("plain");
    std::fs::write(&plain, "not a program").unwrap();
    let unusable = move |name: &str| match name {
        INSTALLER_ENV => Some(plain.clone().into_os_string()),
        "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
        _ => None,
    };
    assert_eq!(
        f.setup_with(&unusable, &|_| {}),
        Err(SetupError::Unusable {
            program: "stand-in-installer".to_string(),
            program_env: INSTALLER_ENV.to_string(),
        })
    );
    assert_eq!(f.runs(), 0);
    assert_eq!(f.folders(), Vec::<OsString>::new());
}

#[test]
fn the_installer_is_found_on_path() {
    let f = Fixture::new();
    std::fs::copy(&f.installer, f.empty_bin.join("stand-in-installer")).unwrap();
    let env = |name: &str| (name == "MONTJOIE_NODE").then(|| OsString::from("/bin/sh"));
    assert_eq!(f.setup_with(&env, &|_| {}), Ok(SetupDone::Installed));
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
    let program = leftover.join(recipe().program);
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    script(&program, &indexer("0.6.8"));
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
    let program = f.final_dir().join(recipe().program);

    // Its program deleted.
    std::fs::remove_file(&program).unwrap();
    assert!(!f.installed());
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(f.installed());
    assert_eq!(f.runs(), 2);

    // Its program no longer executable.
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!f.installed());
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(f.installed());
    assert_eq!(f.runs(), 3);

    // Its program there and runnable, but not the pinned version.
    script(&program, &indexer("0.6.7"));
    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert_eq!(f.runs(), 4);
    assert_eq!(f.folders(), [f.final_name()]);
}

#[test]
fn two_at_once_leave_one_whole_copy() {
    for _ in 0..5 {
        let f = Fixture::new();
        // Slow enough that both are installing at once.
        f.installs(&indexer("0.6.8"));
        let body = std::fs::read_to_string(&f.installer).unwrap();
        std::fs::write(
            &f.installer,
            body.replacen("echo run", "sleep 0.2; echo run", 1),
        )
        .unwrap();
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
    f.installer_does("read line || { echo 'standard input is closed' >&2; exit 1; }\nexit 0");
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
    assert!(f.final_dir().starts_with(f.root.join("a home/with spaces")));

    // A name that is not UTF-8: used where the file system takes it; where it does not
    // (APFS refuses one), `setup` fails with one line, and leaves nothing.
    let odd = OsStr::from_bytes(b"not \xff utf-8");
    let f = Fixture::with_home(&[OsStr::new("a home"), odd]);
    let taken = std::fs::create_dir_all(&f.home).is_ok();
    match f.setup() {
        Ok(SetupDone::Installed) if taken => {
            assert!(f.installed());
            assert!(f.final_dir().starts_with(f.root.join("a home").join(odd)));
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
    std::fs::File::open(&leftover)
        .unwrap()
        .set_modified(two_days)
        .unwrap();
    // Something else beside it, of no run's naming, is never touched.
    let other = parent.join("someone-elses");
    std::fs::create_dir(&other).unwrap();
    std::fs::File::open(&other)
        .unwrap()
        .set_modified(two_days)
        .unwrap();

    assert_eq!(f.setup(), Ok(SetupDone::Installed));
    assert!(!leftover.exists());
    assert!(other.exists());
}
