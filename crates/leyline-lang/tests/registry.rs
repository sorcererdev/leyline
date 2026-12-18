#[test]
fn python_is_registered() {
    let py = sorcerer_leyline_lang::by_name("python").unwrap();
    assert_eq!(py.config.normalization_version, 1);
    assert_eq!(
        sorcerer_leyline_lang::all()
            .iter()
            .map(|l| l.name)
            .collect::<Vec<_>>(),
        [
            "haskell",
            "javascript",
            "json",
            "markdown",
            "python",
            "rust",
            "toml",
            "tsx",
            "typescript"
        ]
    );
}

#[test]
fn paths_map_to_languages() {
    let lang = |p| sorcerer_leyline_lang::for_path(p).map(|l| l.name);
    assert_eq!(lang("src/app/models.py"), Some("python"));
    assert_eq!(lang("models.py"), Some("python"));
    assert_eq!(lang("README.md"), Some("markdown"));
    assert_eq!(lang("README.txt"), None);
    assert_eq!(lang(".venv/lib/site.py"), None);
    assert_eq!(lang("a/node_modules/b/c.py"), None);
    assert_eq!(lang("src/main.rs"), Some("rust"));
    // Rust leaves out no directory by name: the engine reads committed trees only.
    assert_eq!(lang("target/debug/build/x/out/gen.rs"), Some("rust"));
    assert_eq!(lang("src/target/mod.rs"), Some("rust"));
    assert_eq!(lang("lib/money.ts"), Some("typescript"));
    assert_eq!(lang("app/page.tsx"), Some("tsx"));
    assert_eq!(lang("next.config.mjs"), Some("javascript"));
    assert_eq!(lang("node_modules/next/index.d.ts"), None);
    assert_eq!(lang("Cargo.toml"), Some("toml"));
    assert_eq!(lang("web/package.json"), Some("json"));
    assert_eq!(lang("web/node_modules/next/package.json"), None);
    assert_eq!(lang("web/package-lock.json"), None);
    assert_eq!(lang("node_modules/x/Cargo.toml"), None);
}

#[test]
fn unknown_config_keys_are_rejected() {
    assert!(
        toml::from_str::<sorcerer_leyline_lang::LanguageConfig>("name = 'x'\nbogus = 1").is_err()
    );
}
