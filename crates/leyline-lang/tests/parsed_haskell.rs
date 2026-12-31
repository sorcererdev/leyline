//! One parse of a Haskell file: module renames and module names.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Budget, Hash, Ready, Renames, module_names, parse_file};

fn hs() -> &'static Ready {
    testing::ready("haskell")
}

/// The shapes of every definition, by name.
fn shapes(src: &str) -> Vec<(String, Hash)> {
    let p = parse_file(hs(), src.as_bytes(), Budget::unlimited()).unwrap();
    p.defs()
        .defs
        .iter()
        .map(|d| (d.name.clone(), d.shape))
        .collect()
}

fn shapes_under(src: &str, renames: &Renames) -> Vec<(String, Hash)> {
    let p = parse_file(hs(), src.as_bytes(), Budget::unlimited()).unwrap();
    p.defs()
        .defs
        .iter()
        .enumerate()
        .map(|(i, d)| (d.name.clone(), p.shape_under(i, renames).unwrap().unwrap()))
        .collect()
}

#[test]
fn a_haskell_module_rename_rewrites_imports_and_qualified_uses() {
    let old = "import Olifant.Server.Draft\nf = Olifant.Server.Draft.run\n";
    let new = "import Olifant.Server.Conjure\nf = Olifant.Server.Conjure.run\n";
    let renames = Renames {
        names: Default::default(),
        modules: vec![(
            "Olifant.Server.Draft".to_string(),
            "Olifant.Server.Conjure".to_string(),
        )],
    };
    // Both the module (its import) and `f` (its qualified use) are explained.
    assert_eq!(shapes_under(old, &renames), shapes(new));
    let (before, after) = (shapes(old), shapes(new));
    assert_ne!(before[0].1, after[0].1);
    assert_ne!(before[1].1, after[1].1);
    // Fewer components, in both forms.
    let renames = Renames {
        names: Default::default(),
        modules: vec![("Olifant.Server".to_string(), "O".to_string())],
    };
    assert_eq!(
        shapes_under(old, &renames),
        shapes("import O.Draft\nf = O.Draft.run\n")
    );
    // A different module is untouched.
    let other = "import Olifant.ServerX\nf = Olifant.ServerX.run\n";
    assert_eq!(shapes_under(other, &renames), shapes(other));
}

#[test]
fn haskell_module_names() {
    assert_eq!(
        module_names(hs().language(), "src/Olifant/Server/Draft.hs"),
        [
            "src.Olifant.Server.Draft",
            "Olifant.Server.Draft",
            "Server.Draft",
            "Draft"
        ]
    );
}

fn names(pairs: &[(&str, &str)]) -> Renames {
    Renames {
        names: pairs
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        modules: Vec::new(),
    }
}

#[test]
fn sort_keys_are_computed_under_the_renames() {
    // Imports are sorted: renamed, `Zed` sorts after `Alpha` no more.
    let renames = Renames {
        names: Default::default(),
        modules: vec![("Zed".to_string(), "Aardvark".to_string())],
    };
    let old = "import Zed\nimport Alpha\n";
    assert_eq!(
        shapes_under(old, &renames),
        shapes("import Aardvark\nimport Alpha\n")
    );
    // And the names an import lists.
    let old = "import M (b, a)\n";
    assert_eq!(
        shapes_under(old, &names(&[("b", "_z")])),
        shapes("import M (_z, a)\n")
    );
}

#[test]
fn names_rename_a_qualified_uses_identifier_and_an_attached_pragma_stays_self() {
    let old = "{-# INLINE f #-}\nf = Data.List.sort g\n";
    let new = "{-# INLINE h #-}\nh = Data.List.sortOn k\n";
    let renames = names(&[("f", "h"), ("sort", "sortOn"), ("g", "k")]);
    let (under, after) = (shapes_under(old, &renames), shapes(new));
    assert_eq!(under[1].1, after[1].1);
}
