//! The core's grammars, as the adapter gives them. Every test here is in the folder mode
//! (`LEYLINE_GRAMMARS`): a grammar is loaded only from the folder, and nothing is fetched or
//! built. The user's cache is only chosen here, never asked for a grammar.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{CoreGrammars, GrammarState, Grammars, Ready, all, analyze, by_name};

/// Every file and folder under `dir`, sorted, with its size: what a run may not change.
fn contents(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            if meta.is_dir() {
                todo.push(entry.path());
            }
            found.push((entry.path(), meta.len()));
        }
    }
    found.sort();
    found
}

/// A note that fails the test: nothing here may be noted, since nothing is fetched.
fn no_note() -> Box<dyn Fn(&str) + Send + Sync> {
    Box::new(|language| panic!("the {language} grammar was noted as fetched"))
}

#[test]
fn a_library_in_the_folder_is_loaded() {
    let folder = testing::grammars_folder();
    let before = contents(&folder);
    let grammars = CoreGrammars::in_folder(folder.clone());
    let python = by_name("python").unwrap();
    let GrammarState::There(library) = grammars.state(python).unwrap() else {
        panic!("the python grammar is not in {}", folder.display());
    };
    assert_eq!(library.parent(), Some(folder.as_path()));
    let ready = grammars.ready(python).unwrap_or_else(|e| panic!("{e}"));
    assert!(std::ptr::eq(ready.language(), python));
    let defs = analyze(ready, b"def total(items):\n    return 0\n").defs;
    let total = defs.iter().find(|d| d.name == "total").unwrap();
    assert_eq!(total.kind, "function");
    assert_eq!(contents(&folder), before, "nothing in the folder changed");
}

#[test]
fn an_empty_folder_fails_and_names_itself() {
    let empty = tempfile::tempdir().unwrap();
    let absent = empty.path().join("absent");
    for dir in [empty.path().to_path_buf(), absent.clone()] {
        let grammars = CoreGrammars::in_folder(dir.clone());
        for language in all() {
            let GrammarState::NotThere(library) = grammars.state(language).unwrap() else {
                panic!("{}: a grammar in an empty folder", language.name);
            };
            assert_eq!(library.parent(), Some(dir.as_path()));
            let no = grammars.ready(language).err().unwrap();
            assert_eq!(no.language, language.name);
            assert_eq!(
                no.why,
                format!("{} has no {} grammar", dir.display(), language.name)
            );
            // Asked again, it is still not there, and still nothing is fetched.
            assert!(grammars.ready(language).is_err());
        }
    }
    assert_eq!(contents(empty.path()), Vec::new(), "nothing was written");
    assert!(!absent.exists(), "the folder named was not made");
}

/// Review Focus 5: a language's data answers with no grammar on the machine.
#[test]
fn data_answers_with_no_grammar() {
    let empty = tempfile::tempdir().unwrap();
    let grammars = CoreGrammars::in_folder(empty.path().to_path_buf());
    for language in all() {
        assert!(grammars.ready(language).is_err(), "{}", language.name);
    }
    assert_eq!(all().len(), 9);
    let python = sorcerer_leyline_lang::for_path("src/app/models.py").unwrap();
    assert!(std::ptr::eq(python, by_name("python").unwrap()));
    assert_ne!(python.data_fingerprint(), [0; 32]);
    assert!(python.deps_toml().is_some());
    assert!(python.setup_toml().is_some());
    assert!(!python.test_paths().is_empty());
    assert!(by_name("json").unwrap().test_paths().is_empty());
    assert_eq!(contents(empty.path()), Vec::new());
}

#[test]
fn eight_threads_get_one_ready_language() {
    let grammars = CoreGrammars::in_folder(testing::grammars_folder());
    let language = by_name("haskell").unwrap();
    let start = std::sync::Barrier::new(8);
    let got: Vec<usize> = std::thread::scope(|s| {
        let asks: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    start.wait();
                    let ready = grammars.ready(language).unwrap();
                    std::ptr::from_ref::<Ready>(ready) as usize
                })
            })
            .collect();
        asks.into_iter().map(|a| a.join().unwrap()).collect()
    });
    assert!(got.iter().all(|p| *p == got[0]), "{got:?}");
    let again = grammars.ready(language).unwrap();
    assert_eq!(std::ptr::from_ref(again) as usize, got[0]);
}

/// The choice alone: which folder a grammar would be loaded from. No grammar is asked for,
/// and nothing is noted.
#[test]
fn the_variable_chooses_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let python = by_name("python").unwrap();
    // Every variable the user's cache folder is read from names `home`, on any system.
    let with = |grammars: Option<&Path>| {
        let home = home.path().to_path_buf();
        let grammars = grammars.map(|g| g.as_os_str().to_os_string());
        move |name: &str| -> Option<OsString> {
            if name == "LEYLINE_GRAMMARS" {
                grammars.clone()
            } else {
                Some(home.clone().into_os_string())
            }
        }
    };
    let folder_of = |grammars: &CoreGrammars| match grammars.state(python).unwrap() {
        GrammarState::There(p) | GrammarState::NotThere(p) => p.parent().unwrap().to_path_buf(),
    };

    let set = CoreGrammars::from_environment(&with(Some(folder.path())), no_note());
    assert_eq!(folder_of(&set), folder.path());
    assert_eq!(set.folder(), Some(folder.path()), "the folder is told");

    let cache = home.path().join("sorcerer").join("grammars");
    let empty = CoreGrammars::from_environment(&with(Some(Path::new(""))), no_note());
    assert_eq!(
        folder_of(&empty),
        cache,
        "an empty variable is the user's cache"
    );
    assert_eq!(
        empty.folder(),
        None,
        "the user's cache is no folder of its own"
    );
    let unset = CoreGrammars::from_environment(&with(None), no_note());
    assert_eq!(folder_of(&unset), cache, "no variable is the user's cache");
    assert_eq!(unset.folder(), None);
    let named = CoreGrammars::in_folder(folder.path().to_path_buf());
    assert_eq!(named.folder(), Some(folder.path()));

    // No variable at all: there is no cache folder, which is said, not guessed.
    let nothing = CoreGrammars::from_environment(&|_| None, no_note());
    assert_eq!(nothing.folder(), None);
    let no = nothing.state(python).err().unwrap();
    assert_eq!(no.language, "python");
    assert!(
        no.why.contains("no place for the grammar cache"),
        "{}",
        no.why
    );
    assert_eq!(contents(folder.path()), Vec::new());
    assert_eq!(contents(home.path()), Vec::new());
}
