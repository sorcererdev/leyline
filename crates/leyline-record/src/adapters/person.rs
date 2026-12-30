//! Who the person at a working folder is.

use std::path::Path;

use gix::config::file::{Metadata, includes, init};
use gix::config::{File, Source, path};

use crate::domain::author::Person;

/// The person whose commits the folder at `root` would make: the author as Git writes one,
/// from `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL`, the repository's configuration, the user's
/// and the system's, and `EMAIL`. So a person's saves and commits are by one author.
///
/// `None` where these do not say both the name and the address, or the repository cannot be
/// read. Git then makes some up from the names of the user and the machine, or refuses. What
/// is noted is for good, so nobody is named here.
pub fn person_of(root: &Path) -> Option<Person> {
    let config = configuration(root)?;
    let configured = |key: &str| Some(config.string(key)?.to_string());
    let name = in_the_environment("GIT_AUTHOR_NAME")
        .or_else(|| configured("author.name"))
        .or_else(|| configured("user.name"))?;
    let email = in_the_environment("GIT_AUTHOR_EMAIL")
        .or_else(|| configured("author.email"))
        .or_else(|| configured("user.email"))
        .or_else(|| in_the_environment("EMAIL"))?;
    Some(Person {
        name: as_git_writes(&name)?,
        email: as_git_writes(&email)?,
    })
}

fn in_the_environment(name: &str) -> Option<String> {
    Some(std::env::var_os(name)?.to_string_lossy().into_owned())
}

/// What is left of a name or an address in a commit, `None` for nothing. Git leaves out what
/// would break the line that they are in, and some signs at their ends: `"Ann" <x>,` is
/// written `Ann" x`.
fn as_git_writes(said: &str) -> Option<String> {
    let is_left_out = |c: char| c <= ' ' || ",:;<>\"\\'".contains(c);
    let said = said.trim_matches(is_left_out);
    let said: String = said.chars().filter(|c| !"\n<>".contains(*c)).collect();
    (!said.is_empty()).then_some(said)
}

/// The configuration that Git reads in the folder. The repository is looked for upward, as
/// Git does.
fn configuration(root: &Path) -> Option<File> {
    match gix::discover(root) {
        Ok(repository) => Some(repository.config_snapshot().plumbing().clone()),
        Err(e) if is_no_repository(&e) => without_a_repository(root),
        Err(_) => None,
    }
}

fn is_no_repository(e: &gix::Error) -> bool {
    use gix::discover::upwards::Error;
    matches!(
        e.downcast_any_ref::<Error>(),
        Some(
            Error::NoGitRepository { .. }
                | Error::NoGitRepositoryWithinCeiling { .. }
                | Error::NoGitRepositoryWithinFs { .. }
        )
    )
}

/// What a repository begun in the folder would have. gix's own way to read this refuses a
/// configuration that includes another for some repositories only.
fn without_a_repository(root: &Path) -> Option<File> {
    let git_dir = root.join(".git");
    let home = gix::path::env::home_dir();
    let includes = includes::Options::follow(
        path::interpolate::Context {
            home_dir: home.as_deref(),
            ..Default::default()
        },
        includes::conditional::Context {
            git_dir: Some(&git_dir),
            branch_name: None,
        },
    );
    let options = init::Options {
        includes,
        ..Default::default()
    };
    let sources = [
        Source::GitInstallation,
        Source::System,
        Source::Git,
        Source::User,
    ];
    let files = sources.into_iter().filter_map(|source| {
        let path = source.storage_location(&mut gix::path::env::var)?;
        path.is_file().then(|| Metadata {
            path: Some(path),
            ..Metadata::from(source)
        })
    });
    let read = File::from_paths_metadata(files, options).ok()?;
    let mut config = read.unwrap_or_default();
    let by_variables = File::from_env(options).ok()?.unwrap_or_default();
    config.append(by_variables).ok()?;
    Some(config)
}
