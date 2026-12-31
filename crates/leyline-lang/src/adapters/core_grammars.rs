//! The grammars the core (sorcerer-core) gives: each a shared library, loaded into the
//! process at the first file of its language. Only the grammar comes from the core; the
//! rules a language is read with (`languages/<name>/`) stay this crate's, and are compiled
//! against the grammar here.
//!
//! The only file of the workspace's `src` that names the core.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use sorcerer_core::adapters::env::MapEnv;
use sorcerer_core::adapters::grammar::{GrammarCache, library_path, load};
use sorcerer_core::adapters::platform::dirs::user_dir_vars;
use sorcerer_core::domain::language::{GrammarSource, Language as CoreLanguage, Languages};

use crate::domain::ready::Ready;
use crate::domain::registry::{Language, all};
use crate::ports::grammars::{Grammars, NoGrammar};

/// The variable that names a folder to load grammars from, and only from.
const FOLDER_VARIABLE: &str = "LEYLINE_GRAMMARS";

/// The grammars of the core: from a folder named by `LEYLINE_GRAMMARS`, which is never
/// fetched into, or else the core's own way, from the user's cache, fetched into it on
/// first use. Each registered language is made ready once for the value, by whichever
/// thread asks first, and kept while the process runs.
///
/// Making one does nothing that can fail and touches nothing: the core's languages are
/// assembled, the cache asked and the library loaded at the first [`Grammars::ready`]
/// that needs them, and what fails there is that language's [`NoGrammar`]. A command
/// that parses nothing runs with no grammar on the machine.
pub struct CoreGrammars {
    from: Place,
    /// Said with a language's name before the core fetches its grammar.
    note: Box<dyn Fn(&str) + Send + Sync>,
    /// The languages the core ships, alone.
    shipped: OnceLock<Result<Languages, String>>,
    /// One slot a registered language, in the order of [`all`].
    slots: OnceLock<Vec<Slot>>,
}

/// Where the libraries are.
enum Place {
    /// `LEYLINE_GRAMMARS`: only a library already in the folder is loaded.
    Folder(PathBuf, GrammarCache),
    /// The user's cache, which the core fetches into.
    UserCache(GrammarCache),
}

/// A language's ready value, once made; the lock is held while it is made, so that two
/// threads asking at once make it once.
#[derive(Default)]
struct Slot {
    ready: OnceLock<&'static Ready>,
    making: Mutex<()>,
}

/// Where a language's grammar library is, and whether it is there. Nothing is fetched to
/// tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrammarState {
    There(PathBuf),
    NotThere(PathBuf),
}

impl CoreGrammars {
    /// The grammars as the environment says: `LEYLINE_GRAMMARS` set and not empty is
    /// that folder ([`CoreGrammars::in_folder`]), else the user's cache, which the core
    /// fetches into. `var` is read here, once; `note` is said with a language's name
    /// before the core fetches its grammar.
    pub fn from_environment(
        var: &dyn Fn(&str) -> Option<OsString>,
        note: Box<dyn Fn(&str) + Send + Sync>,
    ) -> CoreGrammars {
        match var(FOLDER_VARIABLE).filter(|v| !v.is_empty()) {
            Some(dir) => CoreGrammars::in_folder(PathBuf::from(dir)),
            None => CoreGrammars::with(Place::UserCache(user_cache(var)), note),
        }
    }

    /// The grammars in `dir`, a folder laid out as the core's cache: only a library that
    /// is there is loaded, and nothing is fetched or built into it. A grammar that is not
    /// there is the language's [`NoGrammar`]: `<dir> has no <language> grammar`.
    pub fn in_folder(dir: PathBuf) -> CoreGrammars {
        let cache = GrammarCache::at(dir.clone());
        CoreGrammars::with(Place::Folder(dir, cache), Box::new(|_| {}))
    }

    fn with(from: Place, note: Box<dyn Fn(&str) + Send + Sync>) -> CoreGrammars {
        CoreGrammars {
            from,
            note,
            shipped: OnceLock::new(),
            slots: OnceLock::new(),
        }
    }

    /// Where `language`'s grammar library is, and whether it is on the disk. Fetches
    /// nothing. Fails as [`Grammars::ready`] would before it looks: no cache folder, or a
    /// language the core does not ship.
    pub fn state(&self, language: &Language) -> Result<GrammarState, NoGrammar> {
        let (_, library) = self.library(language)?;
        Ok(if library.is_file() {
            GrammarState::There(library)
        } else {
            GrammarState::NotThere(library)
        })
    }

    /// The folder named by `LEYLINE_GRAMMARS`, the only one grammars are loaded from;
    /// None for the user's cache, which the core fetches into.
    pub fn folder(&self) -> Option<&Path> {
        match &self.from {
            Place::Folder(dir, _) => Some(dir),
            Place::UserCache(_) => None,
        }
    }

    fn cache(&self) -> &GrammarCache {
        match &self.from {
            Place::Folder(_, cache) | Place::UserCache(cache) => cache,
        }
    }

    /// The core's language of `language`'s name, and where its library is in the cache.
    fn library(&self, language: &Language) -> Result<(&CoreLanguage, PathBuf), NoGrammar> {
        let no = |why: String| NoGrammar {
            language: language.name,
            why,
        };
        let shipped = self
            .shipped
            .get_or_init(assemble_shipped)
            .as_ref()
            .map_err(|why| no(why.clone()))?;
        let theirs = shipped
            .get(language.name)
            .ok_or_else(|| no("the core does not ship it".to_string()))?;
        let library = library_path(self.cache(), language.name, &theirs.grammar)
            .map_err(|e| no(one_line(&e.to_string())))?;
        Ok((theirs, library))
    }

    /// `language` with its grammar, made now: the library loaded (fetched first in the
    /// user's cache, never in a folder) and the language's rules checked against it.
    fn make(&self, language: &'static Language) -> Result<Ready, NoGrammar> {
        let no = |why: String| NoGrammar {
            language: language.name,
            why,
        };
        let (theirs, library) = self.library(language)?;
        let source = match &self.from {
            Place::Folder(dir, _) => {
                if !library.is_file() {
                    return Err(no(format!(
                        "{} has no {} grammar",
                        dir.display(),
                        language.name
                    )));
                }
                unfetchable(&theirs.grammar).ok_or_else(|| {
                    no(format!(
                        "the core's {} grammar is not pinned to a git revision",
                        language.name
                    ))
                })?
            }
            Place::UserCache(_) => {
                note_unless_there(&library, language.name, &*self.note);
                theirs.grammar.clone()
            }
        };
        let (grammar, _) = load(
            self.cache(),
            language.name,
            &source,
            theirs.grammar_origin(),
        )
        .map_err(|e| no(one_line(&e.to_string())))?;
        Ok(Ready::make(language, grammar))
    }
}

impl Grammars for CoreGrammars {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        let registered = all();
        let index = registered
            .iter()
            .position(|l| std::ptr::eq(l, language))
            .ok_or_else(|| NoGrammar {
                language: language.name,
                why: "it is not a registered language".to_string(),
            })?;
        let slots = self
            .slots
            .get_or_init(|| registered.iter().map(|_| Slot::default()).collect());
        let slot = &slots[index];
        if let Some(ready) = slot.ready.get() {
            return Ok(ready);
        }
        let _making = slot.making.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ready) = slot.ready.get() {
            return Ok(ready);
        }
        // One allocation a language a value of this adapter is leaked, so that the
        // language ready lives as long as the process, as every caller holds it.
        let ready: &'static Ready = Box::leak(Box::new(self.make(language)?));
        Ok(slot.ready.get_or_init(|| ready))
    }
}

/// The user's cache, as the core finds it, from the variables it is read from on this
/// system (`var` is read now, and not kept). It may name no folder; that is said when a
/// grammar is asked for.
fn user_cache(var: &dyn Fn(&str) -> Option<OsString>) -> GrammarCache {
    let env = user_dir_vars(Path::new(""))
        .into_iter()
        .fold(MapEnv::default(), |env, (name, _)| {
            match var(name).and_then(|v| v.into_string().ok()) {
                Some(value) if !value.is_empty() => env.var_set(name, &value),
                _ => env,
            }
        });
    GrammarCache::user(&env)
}

/// The core's shipped languages alone: assembled over an empty folder of the adapter's
/// own, so that no repository's `.sorcerer/languages` can choose a grammar. The folder is
/// removed once they are read; the languages keep nothing of it. (Kept while the adapter
/// lived, it would be left behind by the command line, whose adapter is never dropped.)
fn assemble_shipped() -> Result<Languages, String> {
    let empty = tempfile::tempdir()
        .map_err(|e| format!("no empty folder could be made to read the core's languages: {e}"))?;
    let languages = Languages::assemble(empty.path(), &[]).map_err(|e| one_line(&e.to_string()))?;
    drop(empty);
    Ok(languages)
}

/// Says `note` with the language's name when its library is not at `library`, before the
/// core is asked to fetch it; whether it was there.
fn note_unless_there(library: &Path, language: &str, note: &dyn Fn(&str)) -> bool {
    let there = library.is_file();
    if !there {
        note(language);
    }
    there
}

/// The same pinned grammar with no address to fetch it from: its library has the same
/// path in a cache (the path holds the revision, not the address), and should the file go
/// between looking and loading, the core refuses the empty address before it writes or
/// fetches anything. `None` for a grammar that is not a git pin, which would be compiled.
fn unfetchable(source: &GrammarSource) -> Option<GrammarSource> {
    match source {
        GrammarSource::Git { rev, dir, .. } => Some(GrammarSource::Git {
            url: String::new(),
            rev: rev.clone(),
            dir: dir.clone(),
        }),
        GrammarSource::Local(_) => None,
    }
}

/// The core's error on one line: its lines trimmed and joined by a space.
fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use sorcerer_core::adapters::grammar::{GrammarCache, library_path, load};
    use sorcerer_core::domain::language::{GrammarOrigin, GrammarSource};

    use super::{CoreGrammars, note_unless_there, one_line, unfetchable};
    use crate::adapters::testing;
    use crate::domain::registry::{TEST_GRAMMAR, by_name, for_test};
    use crate::ports::grammars::Grammars;

    #[test]
    fn the_note_is_said_only_for_a_library_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("lib");
        let said = RefCell::new(Vec::new());
        let note = |language: &str| said.borrow_mut().push(language.to_string());
        assert!(!note_unless_there(&library, "synthetic", &note));
        assert_eq!(*said.borrow(), ["synthetic"]);
        std::fs::write(&library, b"").unwrap();
        assert!(note_unless_there(&library, "synthetic", &note));
        assert_eq!(*said.borrow(), ["synthetic"], "nothing more is said");
    }

    /// A folder hands the core a pin with no address: the library's path is the same,
    /// and should the core be asked for a library that is not there, it refuses before it
    /// writes or fetches anything.
    #[test]
    fn a_folder_never_hands_the_core_a_source_it_could_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let cache = GrammarCache::at(dir.path().to_path_buf());
        let pinned = GrammarSource::Git {
            url: "https://example.invalid/grammar".to_string(),
            rev: "0123456789abcdef0123456789abcdef01234567".to_string(),
            dir: Some("sub".to_string()),
        };
        let bare = unfetchable(&pinned).unwrap();
        assert!(matches!(&bare, GrammarSource::Git { url, .. } if url.is_empty()));
        assert_eq!(
            library_path(&cache, "synthetic", &bare).unwrap(),
            library_path(&cache, "synthetic", &pinned).unwrap()
        );
        let refused = load(&cache, "synthetic", &bare, GrammarOrigin::Shipped).err();
        assert!(refused.is_some());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert_eq!(unfetchable(&GrammarSource::Local(dir.path().into())), None);
    }

    #[test]
    fn an_error_of_the_core_is_one_line() {
        assert_eq!(
            one_line("grammar x did not compile: a\n  b\n\nc\n"),
            "grammar x did not compile: a b c"
        );
    }

    #[test]
    fn a_language_that_is_not_registered_has_no_grammar() {
        let config = "name = \"synthetic\"\nfiles = [\"*.syn\"]\nignore = []\n\
                      normalization_version = 1\nidentifiers = [\"identifier\"]\n\
                      comments = [\"comment\"]\ncontainers = []\n\
                      transparent = [\"module\"]\nwiden_to = []\nmerge_adjacent = []\n\
                      keep_name = []\n";
        let made: &'static crate::Ready = Box::leak(Box::new(for_test(
            "synthetic",
            testing::ready(TEST_GRAMMAR),
            config,
            "",
        )));
        let grammars = CoreGrammars::in_folder(testing::grammars_folder());
        let no = grammars.ready(made.language()).err().unwrap();
        assert_eq!(no.language, "synthetic");
        assert_eq!(no.why, "it is not a registered language");
        // The registered language of the grammar it was made with is had.
        assert!(grammars.ready(by_name(TEST_GRAMMAR).unwrap()).is_ok());
    }
}
