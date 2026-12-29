//! `setup`: each language's pinned indexer installed into the user's folder, in the
//! request's order, saying each line as it goes (design 6.2). The only command that
//! installs or fetches anything; it needs no repository.

use sorcerer_leyline_deps::domain::config::{DepsConfig, SetupConfig, config_of, setup_of};
use sorcerer_leyline_lang::domain::registry::Language;

use crate::error::Error;
use crate::ports::environment::Environment;
use crate::ports::installer::{Install, Installer};
use crate::ports::said::{Ended, Said};

/// What `setup` is asked: the languages to install, in the order to install them. Those
/// without an indexer or a recipe are passed over.
pub(crate) struct Request {
    pub(crate) languages: Vec<&'static Language>,
}

/// Tells the user's folder, then, for each of the request's languages with a recipe, in
/// the request's order (the command line fills it from the registry in name order),
/// installs and proves its indexer, each line the installer gives said before its step,
/// then what was done. Stops at the first that cannot be installed. Once a line could
/// not be written (asked after each language's last line), stops there, what was
/// installed left in place: with nothing more to say when the reader went away, else
/// with that failure.
pub(crate) fn setup<I: Installer, E: Environment, S: Said>(
    request: &Request,
    installer: &I,
    environment: &E,
    said: &S,
) -> Result<(), Error> {
    let env = |name: &str| environment.var(name);
    let path = environment.var("PATH");
    let home = environment.user_folder().ok_or(Error::NoHome)?;
    for (language, config, recipe) in with_recipes(&request.languages) {
        let asked = Install {
            language,
            config,
            recipe,
            home: &home,
            env: &env,
            path: path.as_deref(),
        };
        let installed = installer
            .setup(&asked, &|line| said.say(line))
            .map_err(|why| Error::CannotInstall {
                indexer: config.indexer.clone(),
                why,
            })?;
        said.installed(&config.indexer, &recipe.version, &installed);
        if let Some(ended) = said.ended() {
            return stopped(ended);
        }
    }
    Ok(())
}

/// Each of `languages` with an indexer and a recipe, in their order.
fn with_recipes(
    languages: &[&'static Language],
) -> Vec<(&'static Language, &'static DepsConfig, &'static SetupConfig)> {
    languages
        .iter()
        .filter_map(|&l| Some((l, config_of(l)?, setup_of(l)?)))
        .collect()
}

/// How `setup` ends once its lines could not all be written: as every command ends when
/// its reader went away, or with the failure to write.
fn stopped(ended: Ended) -> Result<(), Error> {
    match ended {
        Ended::ReaderGone => Ok(()),
        Ended::NotWritten(why) => Err(Error::OutputNotWritten { why }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::adapters::testing::{Ending, Heard, HeardEnvironment, HeardInstaller, HeardSaid};
    use crate::ports::installer::InstallFailure;

    /// The one registered language with a recipe.
    fn with_a_recipe() -> &'static Language {
        sorcerer_leyline_lang::domain::registry::all()
            .iter()
            .find(|l| setup_of(l).is_some())
            .expect("a language with a recipe")
    }

    /// The indexer and the version of the one registered language with a recipe.
    fn the_recipe() -> (String, String) {
        let language = with_a_recipe();
        let config = config_of(language).expect("a recipe's language has an indexer");
        let recipe = setup_of(language).expect("found by its recipe");
        (config.indexer.clone(), recipe.version.clone())
    }

    /// `setup` over the test's own installer, which fails with `fails` when given, and
    /// its own lines, which end as `ending` says; with a user's folder when `home`: what
    /// it gives, and every call heard, in order.
    fn setup_with(
        home: Option<PathBuf>,
        fails: Option<InstallFailure>,
        ending: Ending,
    ) -> (Result<(), Error>, Vec<String>) {
        setup_of_languages(vec![with_a_recipe()], home, fails, ending)
    }

    /// As [`setup_with`], asked to install `languages`.
    fn setup_of_languages(
        languages: Vec<&'static Language>,
        home: Option<PathBuf>,
        fails: Option<InstallFailure>,
        ending: Ending,
    ) -> (Result<(), Error>, Vec<String>) {
        let heard = Heard::default();
        let environment = HeardEnvironment::new(&heard, home);
        let installer = HeardInstaller::new(&heard, fails);
        let said = HeardSaid::new(&heard, ending);
        let result = setup(&Request { languages }, &installer, &environment, &said);
        (result, heard.notes())
    }

    fn home() -> Option<PathBuf> {
        Some(PathBuf::from("home"))
    }

    #[test]
    fn a_line_the_installer_says_has_reached_said_before_the_installer_returns() {
        let (indexer, version) = the_recipe();
        let (result, heard) = setup_with(home(), None, Ending::Writing);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            heard,
            [
                "var PATH".to_string(),
                "user_folder".to_string(),
                format!("setup {indexer} {version} in home"),
                "say a line before the step".to_string(),
                "the installer found the line said".to_string(),
                format!(
                    "installed {indexer} {version} Installed in {}",
                    PathBuf::from("home").join("copy").display()
                ),
                "ended".to_string(),
            ]
        );
    }

    #[test]
    fn a_reader_gone_ends_setup_quietly_with_the_copy_left_and_nothing_more_asked() {
        let (result, heard) = setup_with(home(), None, Ending::ReaderGone);
        assert!(result.is_ok(), "{result:?}");
        let asked = heard.iter().filter(|n| n.starts_with("setup ")).count();
        assert_eq!(asked, 1, "{heard:?}");
        assert_eq!(heard.last().map(String::as_str), Some("ended"), "{heard:?}");
    }

    #[test]
    fn a_reader_gone_after_the_first_of_two_languages_leaves_the_second_unasked() {
        let twice = vec![with_a_recipe(), with_a_recipe()];
        let (result, heard) = setup_of_languages(twice, home(), None, Ending::ReaderGone);
        assert!(result.is_ok(), "{result:?}");
        let asked = heard.iter().filter(|n| n.starts_with("setup ")).count();
        assert_eq!(asked, 1, "{heard:?}");
        assert_eq!(heard.last().map(String::as_str), Some("ended"), "{heard:?}");
    }

    #[test]
    fn a_write_that_failed_for_another_reason_ends_setup_with_that_failure() {
        let (result, heard) = setup_with(home(), None, Ending::NotWritten);
        assert!(
            matches!(&result, Err(Error::OutputNotWritten { why }) if why.to_string() == "the disk is full"),
            "{result:?}"
        );
        assert_eq!(heard.last().map(String::as_str), Some("ended"), "{heard:?}");
    }

    #[test]
    fn no_user_folder_fails_before_the_installer_is_asked() {
        let (result, heard) = setup_with(None, None, Ending::Writing);
        assert!(matches!(result, Err(Error::NoHome)), "{result:?}");
        assert_eq!(heard, ["var PATH", "user_folder"]);
    }

    #[test]
    fn an_installer_that_fails_ends_setup_naming_the_indexer_and_says_nothing_more() {
        let (indexer, _) = the_recipe();
        let why = InstallFailure::Installer {
            reason: "the registry cannot be reached".to_string(),
        };
        let (result, heard) = setup_with(home(), Some(why.clone()), Ending::Writing);
        match result {
            Err(Error::CannotInstall {
                indexer: named,
                why: given,
            }) => {
                assert_eq!((named, given), (indexer, why));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            heard.last().map(String::as_str),
            Some("the installer found the line said"),
            "{heard:?}"
        );
    }
}
