//! `doctor`: what leyline finds, without creating or changing anything.

use std::path::PathBuf;

use sorcerer_leyline_deps::domain::config::{DepsConfig, config_of, setup_of};
use sorcerer_leyline_lang::domain::registry::{Language, all};

use crate::domain::reports::doctor::{
    Doctor, FileState, HelperFound, IndexerFound, LanguageFound, RecipeCopy,
};
use crate::ports::environment::Environment;
use crate::ports::grammar_states::GrammarStates;
use crate::ports::indexers::Indexers;

/// What `doctor` is asked: the repository's git directory, and the store and the
/// dependency file beside it, each as it was looked at before.
pub(crate) struct Request {
    pub(crate) git_dir: PathBuf,
    pub(crate) store: FileState,
    pub(crate) dependency_file: FileState,
}

/// The request's repository and files, then every registered language in name order:
/// its indexer found or why not, by the same lookup the other commands make; the copy
/// `setup` installs, when it has a recipe; each helper; and its grammar, there or not.
/// Looks and makes nothing, and fetches no grammar.
pub(crate) fn doctor<I: Indexers, E: Environment, G: GrammarStates>(
    request: &Request,
    indexers: &I,
    environment: &E,
    grammars: &G,
) -> Doctor {
    let languages = in_name_order()
        .into_iter()
        .map(|language| LanguageFound {
            language: language.name,
            indexer: indexer_found(language, indexers, environment),
            grammar: grammars.state(language),
        })
        .collect();
    Doctor {
        repository: request.git_dir.clone(),
        store: request.store.clone(),
        dependency_file: request.dependency_file.clone(),
        languages,
    }
}

/// Every registered language, sorted by name.
fn in_name_order() -> Vec<&'static Language> {
    let mut languages: Vec<&'static Language> = all().iter().collect();
    languages.sort_by_key(|l| l.name);
    languages
}

/// One language's indexer: None when it has none; else the indexer found, then `setup`'s
/// copy, then each helper, in that order.
fn indexer_found<I: Indexers, E: Environment>(
    language: &'static Language,
    indexers: &I,
    environment: &E,
) -> Option<IndexerFound> {
    let config = config_of(language)?;
    let found = indexers.find(config);
    let path = environment.var("PATH");
    let recipe = recipe_copy(language, config, indexers, environment);
    let env = |name: &str| environment.var(name);
    let helpers = config
        .helpers
        .iter()
        .map(|helper| HelperFound {
            program: helper.program.clone(),
            found: indexers.helper(helper, &env, path.as_deref()),
        })
        .collect();
    Some(IndexerFound {
        indexer: config.indexer.clone(),
        program_env: config.program_env.clone(),
        found,
        recipe,
        helpers,
    })
}

/// The version `language`'s recipe pins and its copy in the user's folder, when a
/// user's folder can be told; None when it has no recipe.
fn recipe_copy<I: Indexers, E: Environment>(
    language: &'static Language,
    config: &DepsConfig,
    indexers: &I,
    environment: &E,
) -> Option<RecipeCopy> {
    let recipe = setup_of(language)?;
    let copy = environment
        .user_folder()
        .map(|home| indexers.setup_copy(&home, language, config, recipe));
    Some(RecipeCopy {
        pinned: recipe.version.clone(),
        copy,
    })
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_store::domain::state::StoreState;

    use super::*;
    use crate::adapters::testing::{Heard, HeardEnvironment, HeardGrammars, HeardIndexers};
    use crate::domain::reports::doctor::{CopyState, GrammarFound, SetupCopy};

    /// A request whose store is absent and whose dependency file is at schema 3.
    fn request() -> Request {
        Request {
            git_dir: PathBuf::from("git"),
            store: FileState {
                path: PathBuf::from("s.db"),
                state: StoreState::Absent,
            },
            dependency_file: FileState {
                path: PathBuf::from("s.deps.db"),
                state: StoreState::Schema(3),
            },
        }
    }

    /// `doctor` of [`request`] over indexers that find everything, with the user's folder
    /// `home`: the report, and every ask heard, in order.
    fn doctor_with(home: Option<PathBuf>) -> (Doctor, Vec<String>) {
        let heard = Heard::default();
        let report = doctor(
            &request(),
            &HeardIndexers(&heard),
            &HeardEnvironment::new(&heard, home),
            &HeardGrammars(&heard),
        );
        (report, heard.notes())
    }

    /// What is asked of each language, in name order, with a user's folder when `home`:
    /// for one with an indexer, the indexer, `PATH`, then the user's folder and the copy
    /// when it has a recipe, then each helper; then, for every one, its grammar.
    fn asks_in_order(home: bool) -> Vec<String> {
        let mut asks = Vec::new();
        for language in in_name_order() {
            let grammar = format!("grammar_state {}", language.name);
            let Some(config) = config_of(language) else {
                asks.push(grammar);
                continue;
            };
            asks.extend(["find".to_string(), "var PATH".to_string()]);
            if let Some(recipe) = setup_of(language) {
                asks.push("user_folder".to_string());
                if home {
                    asks.push(format!(
                        "setup_copy {} {} in home",
                        config.indexer, recipe.version
                    ));
                }
            }
            asks.extend(
                config
                    .helpers
                    .iter()
                    .map(|h| format!("helper {}", h.program)),
            );
            asks.push(grammar);
        }
        asks
    }

    /// The report of the one language with a recipe.
    fn with_recipe(report: &Doctor) -> &IndexerFound {
        report
            .languages
            .iter()
            .filter_map(|l| l.indexer.as_ref())
            .find(|i| i.recipe.is_some())
            .expect("a language with a recipe")
    }

    #[test]
    fn each_language_in_name_order_its_indexer_then_the_copy_then_each_helper() {
        let (report, heard) = doctor_with(Some(PathBuf::from("home")));
        assert_eq!(heard, asks_in_order(true));
        let names: Vec<&str> = report.languages.iter().map(|l| l.language).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!((names.len(), &names), (all().len(), &sorted));
        assert_eq!(report.repository, PathBuf::from("git"));
        assert_eq!(report.store.state, StoreState::Absent);
        assert_eq!(report.dependency_file.state, StoreState::Schema(3));
        let found = with_recipe(&report);
        assert!(found.found.is_ok());
        let recipe = found.recipe.as_ref().unwrap();
        assert_eq!(
            recipe.copy,
            Some(SetupCopy {
                folder: PathBuf::from("home").join("copy"),
                installed: CopyState::NotInstalled,
            })
        );
        for helper in &found.helpers {
            let pretend = PathBuf::from(format!("pretend-{}", helper.program));
            assert_eq!(helper.found, Some(pretend));
        }
        for language in &report.languages {
            let reason = language.reason();
            match &language.indexer {
                None => assert_eq!(reason.as_deref(), Some("no indexer")),
                Some(_) => assert_eq!(reason, None),
            }
        }
    }

    #[test]
    fn each_language_carries_its_grammar_as_told() {
        let (report, _) = doctor_with(Some(PathBuf::from("home")));
        for language in &report.languages {
            assert_eq!(
                language.grammar,
                GrammarFound::There(PathBuf::from(format!("pretend-{}", language.language)))
            );
        }
    }

    #[test]
    fn no_user_folder_leaves_the_copy_out_and_keeps_the_pinned_version() {
        let (report, heard) = doctor_with(None);
        assert_eq!(heard, asks_in_order(false));
        let recipe = with_recipe(&report).recipe.as_ref().unwrap();
        assert_eq!(recipe.copy, None);
        assert!(!recipe.pinned.is_empty());
    }
}
