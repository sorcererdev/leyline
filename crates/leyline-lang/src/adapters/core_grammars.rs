//! The grammars the core (sorcerer-core) gives: each a shared library, loaded into the
//! process at the first file of its language. Only the grammar comes from the core; the
//! rules a language is read with (`languages/<name>/`) stay this crate's, and are compiled
//! against the grammar here.
//!
//! The only file of the workspace's product code that names the core. The testkit's
//! program `leyline-test-grammars`, which builds the tests' grammars, names it too.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use sorcerer_core::Error as CoreError;
use sorcerer_core::adapters::env::MapEnv;
use sorcerer_core::adapters::grammar::{GrammarCache, library_path, load};
use sorcerer_core::adapters::platform::dirs::user_dir_vars;
use sorcerer_core::domain::language::{GrammarSource, Language as CoreLanguage, Languages};

use crate::domain::ready::Ready;
use crate::domain::registry::{Language, all};
use crate::ports::grammars::{Grammars, NoGrammar};

/// The variable that names a folder to load grammars from, and only from.
const FOLDER_VARIABLE: &str = "LEYLINE_GRAMMARS";

/// Git's variables that point a git command at a repository other than the folder it is
/// run in: the list `git rev-parse --local-env-vars` prints, which git itself clears
/// before it runs a command in another repository. Git exports some of them to a hook
/// (`GIT_DIR`, `GIT_INDEX_FILE`), and the core starts `git -C <folder> init`, `fetch` and
/// `checkout` with the process's environment when it builds a grammar from source (in
/// its `grammar.rs`), so that with one of them set those commands act on the user's
/// repository instead of the folder. Each of them can change those commands: the
/// repository, its objects, index, shallow file and configuration are where these say,
/// so none is left out.
const GIT_REPOSITORY_VARIABLES: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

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
    /// Said with a language's name before the core fetches its grammar: once a language
    /// for the value.
    note: Box<dyn Fn(&str) + Send + Sync>,
    /// The languages the core ships, alone, once they could be assembled. A failure is
    /// not kept: the next ask tries again.
    shipped: OnceLock<Languages>,
    /// One slot a registered language, in the order of [`all`].
    slots: OnceLock<Vec<Slot>>,
}

/// Where the libraries are.
enum Place {
    /// `LEYLINE_GRAMMARS`: only a library already in the folder is loaded.
    Folder(PathBuf, GrammarCache),
    /// The user's cache, which the core fetches into; with the first of git's
    /// [`GIT_REPOSITORY_VARIABLES`] that was set, when one was, in which case the core
    /// may download a grammar but is never let build one from source.
    UserCache(GrammarCache, Option<&'static str>),
    /// `LEYLINE_GRAMMARS` is a relative path, which would be read from the directory
    /// leyline runs in, normally the repository being read: refused, and why. Nothing is
    /// looked up, loaded or fetched.
    Refused(String),
}

/// A language's ready value, once made; the lock is held while it is made, so that two
/// threads asking at once make it once.
#[derive(Default)]
struct Slot {
    ready: OnceLock<&'static Ready>,
    making: Mutex<()>,
    /// Whether the note that the grammar is being fetched was said.
    noted: AtomicBool,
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
    /// that folder ([`CoreGrammars::in_folder`]), refused when it is not an absolute path;
    /// else the user's cache, which the core fetches into. `var` is read here, once;
    /// `note` is said with a language's name before the core fetches its grammar.
    pub fn from_environment(
        var: &dyn Fn(&str) -> Option<OsString>,
        note: Box<dyn Fn(&str) + Send + Sync>,
    ) -> CoreGrammars {
        match var(FOLDER_VARIABLE).filter(|v| !v.is_empty()) {
            Some(dir) if Path::new(&dir).is_absolute() => {
                CoreGrammars::in_folder(PathBuf::from(dir))
            }
            Some(relative) => CoreGrammars::with(
                Place::Refused(format!(
                    "{FOLDER_VARIABLE} must be an absolute path, and it is \"{}\"",
                    relative.to_string_lossy()
                )),
                Box::new(|_| {}),
            ),
            None => CoreGrammars::with(
                Place::UserCache(user_cache(var), git_variable_set(var)),
                note,
            ),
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
    /// nothing. Fails as [`Grammars::ready`] would before it looks: a refused variable, no
    /// cache folder, or a language the core does not ship.
    pub fn state(&self, language: &Language) -> Result<GrammarState, NoGrammar> {
        let (_, _, library) = self.library(language)?;
        Ok(if library.is_file() {
            GrammarState::There(library)
        } else {
            GrammarState::NotThere(library)
        })
    }

    /// The folder named by `LEYLINE_GRAMMARS`, the only one grammars are loaded from;
    /// None for the user's cache, which the core fetches into, and for a refused value.
    pub fn folder(&self) -> Option<&Path> {
        match &self.from {
            Place::Folder(dir, _) => Some(dir),
            Place::UserCache(..) | Place::Refused(_) => None,
        }
    }

    /// The languages the core ships, assembled at the first need; a failure is said and
    /// not kept, so that the next ask tries again.
    fn shipped(&self) -> Result<&Languages, String> {
        if let Some(shipped) = self.shipped.get() {
            return Ok(shipped);
        }
        let assembled = assemble_shipped()?;
        Ok(self.shipped.get_or_init(|| assembled))
    }

    /// The core's language of `language`'s name, the cache, and where its library is in
    /// the cache. A refused variable fails first, before anything is looked up.
    fn library(
        &self,
        language: &Language,
    ) -> Result<(&CoreLanguage, &GrammarCache, PathBuf), NoGrammar> {
        let no = |why: String| NoGrammar {
            language: language.name,
            why,
        };
        let cache = match &self.from {
            Place::Refused(why) => return Err(no(why.clone())),
            Place::Folder(_, cache) | Place::UserCache(cache, _) => cache,
        };
        let theirs = self
            .shipped()
            .map_err(no)?
            .get(language.name)
            .ok_or_else(|| no("the core does not ship it".to_string()))?;
        let library = library_path(cache, language.name, &theirs.grammar)
            .map_err(|e| no(one_line(&e.to_string())))?;
        Ok((theirs, cache, library))
    }

    /// `language` with its grammar, made now: the library loaded (fetched first in the
    /// user's cache, never in a folder) and the language's rules checked against it.
    /// `noted` is the language's flag of [`note_once_unless_there`].
    fn make(&self, language: &'static Language, noted: &AtomicBool) -> Result<Ready, NoGrammar> {
        let no = |why: String| NoGrammar {
            language: language.name,
            why,
        };
        let (theirs, cache, library) = self.library(language)?;
        let (source, git_variable) = match &self.from {
            Place::Refused(why) => return Err(no(why.clone())),
            Place::Folder(dir, _) => {
                if !library.is_file() {
                    return Err(no(format!(
                        "{} has no {} grammar",
                        dir.display(),
                        language.name
                    )));
                }
                let source = unfetchable(&theirs.grammar).ok_or_else(|| {
                    no(format!(
                        "the core's {} grammar is not pinned to a git revision",
                        language.name
                    ))
                })?;
                (source, None)
            }
            Place::UserCache(_, git_variable) => {
                note_once_unless_there(noted, &library, language.name, &*self.note);
                (
                    source_in_user_cache(&theirs.grammar, *git_variable),
                    *git_variable,
                )
            }
        };
        let (grammar, _) = load(cache, language.name, &source, theirs.grammar_origin())
            .map_err(|e| no(why_not_had(&e, git_variable)))?;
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
        let ready: &'static Ready = Box::leak(Box::new(self.make(language, &slot.noted)?));
        Ok(slot.ready.get_or_init(|| ready))
    }
}

/// The user's cache, as the core finds it, from the variables it is read from on this
/// system (`var` is read now, and not kept). A value that is not an absolute path is
/// left out, as if it were not set (the XDG rule), so that no relative value can put the
/// cache in the directory leyline runs in. It may name no folder; that is said when a
/// grammar is asked for.
fn user_cache(var: &dyn Fn(&str) -> Option<OsString>) -> GrammarCache {
    let env = user_dir_vars(Path::new(""))
        .into_iter()
        .fold(MapEnv::default(), |env, (name, _)| {
            match var(name).and_then(|v| v.into_string().ok()) {
                Some(value) if Path::new(&value).is_absolute() => env.var_set(name, &value),
                _ => env,
            }
        });
    GrammarCache::user(&env)
}

/// The first of git's [`GIT_REPOSITORY_VARIABLES`] that is set and not empty, as `var`
/// says.
fn git_variable_set(var: &dyn Fn(&str) -> Option<OsString>) -> Option<&'static str> {
    GIT_REPOSITORY_VARIABLES
        .into_iter()
        .find(|name| var(name).is_some_and(|value| !value.is_empty()))
}

/// What the core is handed for a grammar in the user's cache: its pin as it is, which the
/// core downloads, or else fetches with git and builds; with one of git's repository
/// variables set, the same pin with no address ([`unfetchable`]), so that only the
/// download is tried and the core never starts `git`.
fn source_in_user_cache(pinned: &GrammarSource, git_variable: Option<&str>) -> GrammarSource {
    match git_variable {
        Some(_) => unfetchable(pinned).unwrap_or_else(|| pinned.clone()),
        None => pinned.clone(),
    }
}

/// Why the core could not give a grammar, as the [`NoGrammar`] says it. With one of git's
/// repository variables set ([`source_in_user_cache`]) and a failure the build from source
/// could have mended, it says why that build was not tried and what helps. The core's
/// refusal of the empty address says nothing to a user, so it is said as what it means:
/// no library that loads here could be downloaded.
fn why_not_had(error: &CoreError, git_variable: Option<&str>) -> String {
    let theirs = one_line(&error.to_string());
    match (git_variable, error) {
        (Some(name), CoreError::GrammarFetch { .. }) => format!(
            "no prebuilt library that loads here could be downloaded, and {}",
            not_built(name)
        ),
        (Some(name), CoreError::NoGrammar { .. }) => format!("{theirs}; and {}", not_built(name)),
        _ => theirs,
    }
}

/// That the build from source was not tried because git's variable `name` is set, and
/// what helps.
fn not_built(name: &str) -> String {
    format!(
        "the build from source was not tried because git's variable {name} is set: run the \
         command once outside the git hook or alias that set it, or set {FOLDER_VARIABLE} to \
         a folder that holds the grammar"
    )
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
/// core is asked to fetch it, unless `noted` says it was said already for the language;
/// whether the library was there. Two asks at once say it once.
fn note_once_unless_there(
    noted: &AtomicBool,
    library: &Path,
    language: &str,
    note: &dyn Fn(&str),
) -> bool {
    let there = library.is_file();
    if !there && !noted.swap(true, Ordering::SeqCst) {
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
    use std::ffi::OsString;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use sorcerer_core::Error as CoreError;
    use sorcerer_core::adapters::grammar::{GrammarCache, library_path, load};
    use sorcerer_core::adapters::platform::dirs::user_dir_vars;
    use sorcerer_core::domain::language::{GrammarOrigin, GrammarSource};

    use super::{
        CoreGrammars, GIT_REPOSITORY_VARIABLES, GrammarState, Place, git_variable_set,
        note_once_unless_there, one_line, source_in_user_cache, unfetchable, why_not_had,
    };
    use crate::adapters::testing;
    use crate::domain::registry::{TEST_GRAMMAR, all, by_name, for_test};
    use crate::ports::grammars::Grammars;

    /// A note that fails the test: nothing here is fetched.
    fn no_note() -> Box<dyn Fn(&str) + Send + Sync> {
        Box::new(|language| panic!("the {language} grammar was noted as fetched"))
    }

    #[test]
    fn the_note_is_said_only_for_a_library_not_there() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("lib");
        let said = RefCell::new(Vec::new());
        let note = |language: &str| said.borrow_mut().push(language.to_string());
        let there = AtomicBool::new(false);
        std::fs::write(&library, b"").unwrap();
        assert!(note_once_unless_there(&there, &library, "synthetic", &note));
        assert_eq!(*said.borrow(), Vec::<String>::new(), "nothing is said");
        std::fs::remove_file(&library).unwrap();
        assert!(!note_once_unless_there(
            &there,
            &library,
            "synthetic",
            &note
        ));
        assert_eq!(*said.borrow(), ["synthetic"]);
    }

    /// The note is said once a language for the value: not again when the language is
    /// asked for again after a failure, and once when eight asks race. The core is not
    /// asked.
    #[test]
    fn the_note_is_said_once_a_language() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("lib");
        let said = Mutex::new(Vec::new());
        let note = |language: &str| said.lock().unwrap().push(language.to_string());
        let noted = AtomicBool::new(false);
        for _ in 0..3 {
            assert!(!note_once_unless_there(
                &noted,
                &library,
                "synthetic",
                &note
            ));
        }
        assert_eq!(
            *said.lock().unwrap(),
            ["synthetic"],
            "said once, asked three times"
        );

        let racing = AtomicBool::new(false);
        let start = std::sync::Barrier::new(8);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    start.wait();
                    note_once_unless_there(&racing, &library, "raced", &note);
                });
            }
        });
        assert_eq!(
            *said.lock().unwrap(),
            ["synthetic", "raced"],
            "eight asks, one note"
        );
    }

    /// A relative `LEYLINE_GRAMMARS` is refused: the adapter is made, and every ask, and
    /// every state, fails saying why, before anything is looked up.
    #[test]
    fn a_relative_folder_is_refused() {
        let var = |name: &str| -> Option<OsString> {
            (name == "LEYLINE_GRAMMARS").then(|| OsString::from("target/test-grammars"))
        };
        let grammars = CoreGrammars::from_environment(&var, no_note());
        let why = "LEYLINE_GRAMMARS must be an absolute path, and it is \"target/test-grammars\"";
        assert_eq!(grammars.folder(), None);
        for language in all() {
            let no = grammars.ready(language).err().unwrap();
            assert_eq!((no.language, no.why.as_str()), (language.name, why));
            let no = grammars.state(language).err().unwrap();
            assert_eq!((no.language, no.why.as_str()), (language.name, why));
        }
        assert!(
            grammars.shipped.get().is_none(),
            "not even the core's languages were looked up"
        );
    }

    /// A relative value of a variable the user's cache is read from is left out, as if
    /// it were not set: the cache is never a relative folder. Which of the variables the
    /// core reads, and whether one has another to fall back on, is the core's and differs
    /// by system; so with each variable made relative in turn, the cache is either under
    /// the home folder the others name, or there is none, which is said; never in the
    /// relative folder. With every value absolute the cache is under the home folder, and
    /// with every value relative there is none.
    #[test]
    fn a_relative_cache_variable_is_left_out() {
        let home = tempfile::tempdir().unwrap();
        let relative = "in-the-repository";
        let language = by_name(TEST_GRAMMAR).unwrap();
        let names: Vec<&str> = user_dir_vars(Path::new(""))
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        // The cache as the variables say, each named one relative and the others `home`:
        // the library's path, or why there is no cache folder.
        let cache_with = |made_relative: &[&str]| {
            let var = |name: &str| -> Option<OsString> {
                if made_relative.contains(&name) {
                    Some(OsString::from(relative))
                } else if names.contains(&name) {
                    Some(home.path().as_os_str().to_os_string())
                } else {
                    None
                }
            };
            match CoreGrammars::from_environment(&var, no_note()).state(language) {
                Ok(GrammarState::There(library) | GrammarState::NotThere(library)) => Ok(library),
                Err(no) => Err(no.why),
            }
        };
        let no_cache_folder =
            |why: &str| why.starts_with("there is no place for the grammar cache");

        let all_absolute = cache_with(&[]).unwrap_or_else(|why| panic!("{why}"));
        assert!(
            all_absolute.starts_with(home.path()),
            "{}",
            all_absolute.display()
        );

        let mut under_home = 0;
        for name in &names {
            match cache_with(&[name]) {
                Ok(library) => {
                    assert!(
                        library.starts_with(home.path()),
                        "{name} relative: {}",
                        library.display()
                    );
                    under_home += 1;
                }
                Err(why) => assert!(no_cache_folder(&why), "{name} relative: {why}"),
            }
        }
        assert!(
            under_home > 0,
            "no variable made relative left a cache under home"
        );

        let why = cache_with(&names)
            .err()
            .unwrap_or_else(|| panic!("a cache with every value relative"));
        assert!(no_cache_folder(&why), "{why}");
        assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    }

    /// The list of git's repository variables is the one git prints, none left out.
    #[test]
    fn every_repository_variable_of_git_is_watched() {
        let printed = "GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_CONFIG GIT_CONFIG_PARAMETERS \
                       GIT_CONFIG_COUNT GIT_OBJECT_DIRECTORY GIT_DIR GIT_WORK_TREE \
                       GIT_IMPLICIT_WORK_TREE GIT_GRAFT_FILE GIT_INDEX_FILE \
                       GIT_NO_REPLACE_OBJECTS GIT_REPLACE_REF_BASE GIT_PREFIX \
                       GIT_SHALLOW_FILE GIT_COMMON_DIR";
        for name in printed.split_whitespace() {
            assert!(GIT_REPOSITORY_VARIABLES.contains(&name), "{name}");
        }
    }

    /// Which of git's variables is set decides what the core is handed: none set (or set
    /// empty), the pin as it is; one set, the pin with no address. The environment is read
    /// once, when the adapter is made; no grammar is asked for.
    #[test]
    fn a_git_variable_keeps_the_core_from_git() {
        assert_eq!(git_variable_set(&|_| None), None);
        assert_eq!(
            git_variable_set(&|_| Some(OsString::new())),
            None,
            "empty is unset"
        );
        for name in GIT_REPOSITORY_VARIABLES {
            let var = |n: &str| (n == name).then(|| OsString::from("/elsewhere/.git"));
            assert_eq!(git_variable_set(&var), Some(name));
        }
        let pinned = GrammarSource::Git {
            url: "https://example.invalid/grammar".to_string(),
            rev: "0123456789abcdef0123456789abcdef01234567".to_string(),
            dir: None,
        };
        assert_eq!(source_in_user_cache(&pinned, None), pinned);
        assert_eq!(
            source_in_user_cache(&pinned, Some("GIT_DIR")),
            unfetchable(&pinned).unwrap()
        );

        let home = tempfile::tempdir().unwrap();
        let names: Vec<&str> = user_dir_vars(Path::new(""))
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        let read = std::cell::Cell::new(0);
        let var = |name: &str| -> Option<OsString> {
            read.set(read.get() + 1);
            if name == "GIT_INDEX_FILE" {
                Some(OsString::from("/repo/.git/worktrees/w/index"))
            } else {
                names
                    .contains(&name)
                    .then(|| home.path().as_os_str().to_os_string())
            }
        };
        let grammars = CoreGrammars::from_environment(&var, no_note());
        let made = read.get();
        assert!(matches!(
            grammars.from,
            Place::UserCache(_, Some("GIT_INDEX_FILE"))
        ));
        let _ = grammars.state(by_name(TEST_GRAMMAR).unwrap());
        assert_eq!(
            read.get(),
            made,
            "the variables are read once, when it is made"
        );
    }

    /// What the `NoGrammar` says when the core could not give a grammar: the core's words,
    /// and, with a git variable set and a failure the build could have mended, why the
    /// build was not tried and what helps.
    #[test]
    fn a_git_variable_is_named_when_the_build_was_not_tried() {
        let not_built = "the build from source was not tried because git's variable GIT_DIR \
                         is set: run the command once outside the git hook or alias that set \
                         it, or set LEYLINE_GRAMMARS to a folder that holds the grammar";
        let refused = CoreError::GrammarFetch {
            name: "synthetic".into(),
            why: " is not an https, ssh, git or file URL".into(),
        };
        assert_eq!(
            why_not_had(&refused, Some("GIT_DIR")),
            format!("no prebuilt library that loads here could be downloaded, and {not_built}")
        );
        let no_compiler = CoreError::NoGrammar {
            name: "synthetic".into(),
            why: "offline".into(),
            hint: "install one".into(),
        };
        assert_eq!(
            why_not_had(&no_compiler, Some("GIT_DIR")),
            format!(
                "couldn't download the synthetic grammar (offline); install a C compiler: \
                 install one; and {not_built}"
            )
        );
        let other = CoreError::GrammarLoad {
            name: "synthetic".into(),
            why: "not a library".into(),
        };
        assert_eq!(
            why_not_had(&other, Some("GIT_DIR")),
            "grammar synthetic could not be loaded: not a library"
        );
        assert_eq!(
            why_not_had(&refused, None),
            "grammar synthetic:  is not an https, ssh, git or file URL"
        );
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
