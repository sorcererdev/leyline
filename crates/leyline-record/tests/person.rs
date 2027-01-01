//! That a person is named as Git names them in a commit. Each case is a process of its own,
//! since who somebody is depends on the environment, and none reads the machine's Git
//! configuration.

use std::path::Path;
use std::process::Command;

use sorcerer_leyline_record::person_of;
use sorcerer_leyline_testkit::{TestRepo, empty_git_config};

/// What tells this test program to say who the person at a folder is.
const AT: &str = "LEYLINE_TEST_PERSON_AT";

/// Not a test of its own: the body of the process of each case.
#[test]
fn the_other_process_says_who() {
    if let Some(root) = std::env::var_os(AT) {
        let person = person_of(Path::new(&root));
        println!("\nwho {:?}", person.map(|p| (p.name, p.email)));
    }
}

/// `command` with `vars`, and with nothing else that says who somebody is.
fn with<'c>(command: &'c mut Command, global: &Path, vars: &[(&str, &str)]) -> &'c mut Command {
    for name in ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "EMAIL", "GIT_DIR"] {
        command.env_remove(name);
    }
    command
        .env("GIT_CONFIG_GLOBAL", global)
        .env("GIT_CONFIG_SYSTEM", empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(vars.iter().copied())
}

fn who(root: &Path, global: &Path, vars: &[(&str, &str)]) -> Option<(String, String)> {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "the_other_process_says_who", "--nocapture"])
        .env(AT, root);
    let said = with(&mut command, global, vars).output().unwrap().stdout;
    let said = String::from_utf8(said).unwrap();
    let said = said
        .lines()
        .find_map(|line| line.strip_prefix("who "))
        .unwrap();
    let said = said.strip_prefix("Some(")?.strip_suffix(")").unwrap();
    let words: (String, String) = {
        let json = said.replacen('(', "[", 1);
        let json = format!("{}]", json.strip_suffix(')').unwrap());
        serde_json::from_str(&json).unwrap()
    };
    Some(words)
}

/// As Git itself writes the author at `root`.
fn who_by_git(root: &Path, global: &Path, vars: &[(&str, &str)]) -> (String, String) {
    let mut command = Command::new("git");
    command.current_dir(root).args(["var", "GIT_AUTHOR_IDENT"]);
    let out = with(&mut command, global, vars).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ident = String::from_utf8(out.stdout).unwrap();
    let (name, rest) = ident.split_once(" <").unwrap();
    let (email, _) = rest.split_once('>').unwrap();
    (name.to_string(), email.to_string())
}

fn is_as_git_says(root: &Path, global: &Path, vars: &[(&str, &str)]) -> (String, String) {
    let by_git = who_by_git(root, global, vars);
    assert_eq!(who(root, global, vars).as_ref(), Some(&by_git), "{vars:?}");
    by_git
}

fn named(name: &str) -> (String, String) {
    (
        name.to_string(),
        format!("{}@example.com", name.to_lowercase()),
    )
}

/// A user's configuration by which they are Ann, but for repositories in a folder `work`.
fn ann_and_at_work_bea(dir: &Path) -> std::path::PathBuf {
    let (global, work) = (dir.join("global"), dir.join("bea"));
    std::fs::write(&work, "[user]\nname = Bea\nemail = bea@example.com\n").unwrap();
    let path = work.display().to_string().replace('\\', "/");
    let text = format!(
        "[user]\nname = Ann\nemail = ann@example.com\n\
         [includeIf \"gitdir:**/work/\"]\npath = \"{path}\"\n"
    );
    std::fs::write(&global, text).unwrap();
    global
}

#[test]
fn a_person_is_who_git_says() {
    let (dir, repo) = (tempfile::tempdir().unwrap(), TestRepo::new());
    let global = ann_and_at_work_bea(dir.path());
    let root = repo.path();
    let said = |vars: &[(&str, &str)]| is_as_git_says(root, &global, vars);
    assert_eq!(said(&[]), named("Ann"));

    repo.git(&["config", "user.name", "Cem"]);
    assert_eq!(said(&[]).0, "Cem");
    repo.git(&["config", "author.name", "Dot"]);
    repo.git(&["config", "author.email", "dot@example.com"]);
    assert_eq!(said(&[]), named("Dot"));
    let eve = [
        ("GIT_AUTHOR_NAME", "Eve"),
        ("GIT_AUTHOR_EMAIL", "eve@example.com"),
    ];
    assert_eq!(said(&eve), named("Eve"));
    // The committer is not who wrote it, and an address of the user goes before `EMAIL`.
    assert_eq!(
        said(&[("GIT_COMMITTER_NAME", "Fay"), ("EMAIL", "x@y")]),
        named("Dot")
    );
}

#[test]
fn a_folder_without_git_has_the_person_of_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let global = ann_and_at_work_bea(dir.path());
    let (home, work) = (
        dir.path().join("home"),
        dir.path().join("work").join("till"),
    );
    for root in [&home, &work] {
        std::fs::create_dir_all(root).unwrap();
    }
    assert_eq!(is_as_git_says(&home, &global, &[]), named("Ann"));
    let eve = [
        ("GIT_AUTHOR_NAME", "Eve"),
        ("GIT_AUTHOR_EMAIL", "eve@example.com"),
    ];
    assert_eq!(is_as_git_says(&home, &global, &eve), named("Eve"));
    // Who they are once there is a repository, as the first commit will say.
    assert_eq!(who(&work, &global, &[]), Some(named("Bea")));
}

#[test]
fn a_name_is_written_as_in_a_commit() {
    let (dir, repo) = (tempfile::tempdir().unwrap(), TestRepo::new());
    let global = ann_and_at_work_bea(dir.path());
    for name in [
        "  Ann  ",
        "\"Ann\" <x>,",
        "Zoë O'Neill",
        "Ann \"A\" Lee;",
        "A < B > C",
        "Ann\nLee",
        "'Ann\\'",
        "日本",
    ] {
        let vars = [
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", " <ann@example.com> "),
        ];
        let (_, email) = is_as_git_says(repo.path(), &global, &vars);
        assert_eq!(email, "ann@example.com");
    }
}

#[test]
fn nobody_is_made_up() {
    let repo = TestRepo::new();
    let none = empty_git_config();
    assert_eq!(who(repo.path(), &none, &[]), None);
    assert_eq!(who(repo.path(), &none, &[("GIT_AUTHOR_NAME", "Ann")]), None);
    let with_email = [("GIT_AUTHOR_NAME", "Ann"), ("EMAIL", "ann@example.com")];
    assert_eq!(
        is_as_git_says(repo.path(), &none, &with_email),
        named("Ann")
    );
    let blank = [("GIT_AUTHOR_NAME", " , "), ("EMAIL", "ann@example.com")];
    assert_eq!(who(repo.path(), &none, &blank), None);
}
