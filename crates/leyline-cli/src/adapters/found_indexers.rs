//! The indexers as the machine has them: by variable, by `leyline setup`'s copy, on PATH.

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use sorcerer_leyline_deps::{DepsConfig, Found, Helper, SetupConfig, Unavailable};
use sorcerer_leyline_lang::Language;

use crate::domain::reports::doctor::{CopyState, SetupCopy};
use crate::ports::indexers::Indexers;

/// What asking for an indexer gives.
type Answer = Result<Found, Unavailable>;

/// Finds an indexer as the dependency crate's `find` does, from the process's
/// environment; a helper and `setup`'s copy as its `find_helper`, `copy_dir` and
/// `installed` do. Finding an indexer starts it to ask its version, so what a config was
/// answered, found or unavailable, is kept for the life of the value: it is asked once.
/// A helper and `setup`'s copy are looked for at each ask.
pub(crate) struct FoundIndexers {
    /// What an indexer is asked with: the dependency crate's `find`.
    ask: Box<dyn Fn(&DepsConfig) -> Answer>,
    /// The answer to each config asked, in the order asked.
    answered: RefCell<Vec<(DepsConfig, Answer)>>,
}

impl FoundIndexers {
    pub(crate) fn new() -> FoundIndexers {
        FoundIndexers {
            ask: Box::new(sorcerer_leyline_deps::find),
            answered: RefCell::default(),
        }
    }

    /// As [`FoundIndexers::new`], asking with `ask`, so that a test can count the asks.
    #[cfg(test)]
    fn asking_with(ask: impl Fn(&DepsConfig) -> Answer + 'static) -> FoundIndexers {
        FoundIndexers {
            ask: Box::new(ask),
            answered: RefCell::default(),
        }
    }
}

impl Indexers for FoundIndexers {
    fn find(&self, config: &DepsConfig) -> Result<Found, Unavailable> {
        if let Some((_, answer)) = self
            .answered
            .borrow()
            .iter()
            .find(|(asked, _)| asked == config)
        {
            return answer.clone();
        }
        let answer = (self.ask)(config);
        self.answered
            .borrow_mut()
            .push((config.clone(), answer.clone()));
        answer
    }

    fn helper(
        &self,
        helper: &Helper,
        env: &dyn Fn(&str) -> Option<OsString>,
        path: Option<&OsStr>,
    ) -> Option<PathBuf> {
        sorcerer_leyline_deps::find_helper(helper, env, path).ok()
    }

    fn setup_copy(
        &self,
        home: &Path,
        language: &'static Language,
        config: &DepsConfig,
        recipe: &SetupConfig,
    ) -> SetupCopy {
        let folder =
            sorcerer_leyline_deps::copy_dir(home, language.name, &config.indexer, &recipe.version);
        let installed = if sorcerer_leyline_deps::installed(home, language, config, recipe) {
            CopyState::Installed
        } else {
            CopyState::NotInstalled
        };
        SetupCopy { folder, installed }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use sorcerer_leyline_deps::FoundBy;
    use sorcerer_leyline_deps::domain::config::config_of;
    use sorcerer_leyline_lang::domain::registry::all;

    use super::*;

    fn config() -> DepsConfig {
        all()
            .iter()
            .find_map(config_of)
            .expect("a language has an indexer")
            .clone()
    }

    fn found(version: &str) -> Found {
        Found {
            program: PathBuf::from("pretend-indexer"),
            version: version.to_string(),
            helpers: Vec::new(),
            by: FoundBy::Path,
        }
    }

    /// Indexers that answer `answer` and count how often they are asked.
    fn counting(
        answer: impl Fn(&DepsConfig) -> Answer + 'static,
    ) -> (FoundIndexers, Rc<Cell<usize>>) {
        let count = Rc::new(Cell::new(0));
        let seen = Rc::clone(&count);
        let indexers = FoundIndexers::asking_with(move |config| {
            seen.set(seen.get() + 1);
            answer(config)
        });
        (indexers, count)
    }

    #[test]
    fn the_same_config_is_asked_once() {
        let (indexers, count) = counting(|_| Ok(found("fake 1.0")));
        let config = config();
        let first = indexers.find(&config);
        let second = indexers.find(&config);
        assert_eq!(count.get(), 1);
        assert_eq!(first, Ok(found("fake 1.0")));
        assert_eq!(second, first);
    }

    #[test]
    fn an_unavailable_answer_is_remembered_too() {
        let (indexers, count) = counting(|config| {
            Err(Unavailable::Unusable {
                program: config.program.clone(),
                program_env: config.program_env.clone(),
            })
        });
        let config = config();
        let first = indexers.find(&config);
        let second = indexers.find(&config);
        assert_eq!(count.get(), 1);
        assert!(
            matches!(first, Err(Unavailable::Unusable { .. })),
            "{first:?}"
        );
        assert_eq!(second, first);
    }

    #[test]
    fn another_config_is_asked_for_itself() {
        let (indexers, count) = counting(|config| Ok(found(&config.indexer)));
        let first_config = config();
        let other_program = DepsConfig {
            indexer: "other-indexer".to_string(),
            ..config()
        };
        let first = indexers.find(&first_config);
        let other = indexers.find(&other_program);
        assert_eq!(count.get(), 2);
        assert_ne!(first, other);
        assert_eq!(indexers.find(&first_config), first);
        assert_eq!(indexers.find(&other_program), other);
        assert_eq!(count.get(), 2);
    }
}
