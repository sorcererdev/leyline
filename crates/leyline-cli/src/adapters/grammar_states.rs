//! The grammars' states as the process's one grammars value tells them.

use sorcerer_leyline_lang::{CoreGrammars, GrammarState, Language};

use crate::domain::reports::doctor::GrammarFound;
use crate::ports::grammar_states::GrammarStates;

/// The core's grammars tell where a library is and whether it is there, fetching
/// nothing; a library not there is said with the folder named by `LEYLINE_GRAMMARS`,
/// when one is.
impl GrammarStates for CoreGrammars {
    fn state(&self, language: &'static Language) -> GrammarFound {
        match CoreGrammars::state(self, language) {
            Ok(GrammarState::There(path)) => GrammarFound::There(path),
            Ok(GrammarState::NotThere(path)) => GrammarFound::Absent {
                path,
                only_in: self.folder().map(|dir| dir.to_path_buf()),
            },
            Err(no) => GrammarFound::Unknown(no.why),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sorcerer_leyline_lang::adapters::testing;
    use sorcerer_leyline_lang::{CoreGrammars, all};

    use super::*;

    #[test]
    fn a_library_in_the_folder_is_there() {
        let grammars = CoreGrammars::in_folder(testing::grammars_folder());
        for language in all() {
            let GrammarFound::There(path) = GrammarStates::state(&grammars, language) else {
                panic!("{}: not there", language.name);
            };
            assert!(path.is_file(), "{}", path.display());
        }
    }

    #[test]
    fn a_library_not_in_the_folder_is_absent_and_names_the_folder() {
        let empty = tempfile::tempdir().unwrap();
        let grammars = CoreGrammars::in_folder(empty.path().to_path_buf());
        for language in all() {
            let GrammarFound::Absent { path, only_in } = GrammarStates::state(&grammars, language)
            else {
                panic!("{}: not absent", language.name);
            };
            assert_eq!(path.parent(), Some(empty.path()));
            assert_eq!(only_in.as_deref(), Some(empty.path()));
        }
        assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
    }

    /// With no variable at all there is no cache folder: the state is not known, and why
    /// is said. Only the state is asked, which fetches nothing.
    #[test]
    fn no_cache_folder_is_not_known() {
        let grammars = CoreGrammars::from_environment(
            &|_| None,
            Box::new(|language| panic!("the {language} grammar was noted as fetched")),
        );
        assert_eq!(grammars.folder(), None::<&Path>);
        for language in all() {
            let GrammarFound::Unknown(why) = GrammarStates::state(&grammars, language) else {
                panic!("{}: known", language.name);
            };
            assert!(why.contains("no place for the grammar cache"), "{why}");
        }
    }
}
