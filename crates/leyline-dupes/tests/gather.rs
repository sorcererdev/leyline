//! The definitions of a revision, from the store and a parse.

use sorcerer_leyline_dupes::{ALIKE_RUN, GatherError, definitions, join};
use sorcerer_leyline_history::{Options, Repo, index_history, lineages_at};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Budget, Grammars, for_path, parse_file};
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

/// A store for `r` with its history indexed, and the commit at `HEAD`.
fn indexed(
    r: &TestRepo,
    dir: &tempfile::TempDir,
) -> (Repo, SqliteStore, sorcerer_leyline_history::CommitId) {
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let mut store = SqliteStore::open(&dir.path().join("s.db"), &languages).unwrap();
    let repo = Repo::discover(r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    index_history(
        &repo,
        &mut store,
        testing::grammars(),
        std::slice::from_ref(&head),
        &Options::default(),
    )
    .unwrap();
    (repo, store, head)
}

const CLASS: &str = "class Shop:\n    def open(self, hour):\n        self.hour = hour\n        \
                     return \"open at \" + str(hour)\n\n    def close(self):\n        \
                     self.hour = None\n\n\ndef total(items):\n    return sum(i.price for i in items)\n";

#[test]
fn definitions_match_the_store() {
    let r = TestRepo::new();
    r.write("src/shop.py", CLASS);
    // The same blob at two paths, one of them test code.
    r.write("tests/test_shop.py", CLASS);
    r.write("a.py", "def f(x):\n    return x + 1\n");
    r.commit("c");
    let dir = tempfile::tempdir().unwrap();
    let (repo, store, head) = indexed(&r, &dir);
    let options = Options::default();
    let defs = definitions(
        &repo,
        &store,
        testing::grammars(),
        &head,
        &options,
        ALIKE_RUN,
    )
    .unwrap();
    let stored: Vec<_> = lineages_at(&repo, &store, &head, &options)
        .unwrap()
        .into_iter()
        .map(|t| t.def)
        .collect();
    assert_eq!(defs.len(), stored.len());
    let paths = ["a.py", "src/shop.py", "tests/test_shop.py"];
    for (d, s) in defs.iter().zip(&stored) {
        assert_eq!(
            d.address,
            sorcerer_leyline_lang::address(&s.path, &s.def.name)
        );
        assert_eq!(d.kind, s.def.kind);
        assert_eq!(
            paths[d.file as usize], s.path,
            "files are numbered in path order"
        );
        assert_eq!(d.index, s.index);
        assert_eq!(d.parent, s.def.parent);
        assert_eq!(d.tree, s.def.tree);
        assert_eq!(d.skeleton, s.def.skeleton);
        assert_eq!(d.size, u64::from(s.def.size));
        assert_eq!(d.lines, s.def.end_line - s.def.start_line + 1);
        assert_eq!(d.test, s.path.starts_with("tests/"), "{}", d.address);
        // What the parse adds is the parse's.
        let lang = testing::ready(&s.language);
        let source = std::fs::read(r.path().join(&s.path)).unwrap();
        let parsed = parse_file(lang, &source, Budget::unlimited()).unwrap();
        let likeness = parsed
            .likeness(s.index as usize, ALIKE_RUN)
            .unwrap()
            .unwrap();
        assert_eq!(d.frame, likeness.frame);
        assert_eq!(d.runs, likeness.runs);
        assert_eq!(d.identifiers, likeness.identifiers);
        assert_eq!(d.values, likeness.values);
    }
    assert!(defs.iter().any(|d| d.address == "src/shop.py:Shop.open"));
    assert!(
        defs.iter()
            .any(|d| d.address == "tests/test_shop.py:Shop.open" && d.test)
    );
}

#[test]
fn a_parse_that_differs_fails_naming_the_file() {
    let source = CLASS.as_bytes();
    let lang = testing::grammars()
        .ready(for_path("src/shop.py").unwrap())
        .unwrap();
    let parsed = parse_file(lang, source, Budget::unlimited()).unwrap();
    let all = parsed.defs().defs.clone();
    assert!(join("src/shop.py", &all, &parsed, ALIKE_RUN).is_ok());

    let fewer = &all[..all.len() - 1];
    let err = join("src/shop.py", fewer, &parsed, ALIKE_RUN).unwrap_err();
    assert!(
        matches!(&err, GatherError::Differs { path } if path == "src/shop.py"),
        "{err}"
    );
    assert!(err.to_string().contains("src/shop.py"), "{err}");

    let mut renamed = all.clone();
    renamed[1].name = "Other".to_string();
    let err = join("src/shop.py", &renamed, &parsed, ALIKE_RUN).unwrap_err();
    assert!(
        matches!(&err, GatherError::Differs { path } if path == "src/shop.py"),
        "{err}"
    );
}

#[test]
fn a_file_over_its_budget_fails_naming_it() {
    let r = TestRepo::new();
    r.write("b.py", CLASS);
    r.write("a.py", "def f(x):\n    return x + 1\n");
    r.commit("c");
    let dir = tempfile::tempdir().unwrap();
    let (repo, store, head) = indexed(&r, &dir);
    let spent = Options {
        file_budget_seconds: 0.0,
        ..Options::default()
    };
    let err =
        definitions(&repo, &store, testing::grammars(), &head, &spent, ALIKE_RUN).unwrap_err();
    // The first file in path order, whatever the threads did.
    assert!(
        matches!(&err, GatherError::OverBudget { path } if path == "a.py"),
        "{err}"
    );
    assert!(err.to_string().contains("a.py"), "{err}");
}
