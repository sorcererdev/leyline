//! What `doctor` says of a grammar in the tests' folder, where every test starts the
//! program (see `program.rs`): every language's library is there, at a path of this
//! machine's, asked of the grammars' adapter as `doctor` asks it.

use std::path::PathBuf;

use serde_json::{Value, json};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{CoreGrammars, GrammarState, by_name};

/// Where `language`'s library is in the tests' folder; panics if it is not there.
pub fn tests_grammar(language: &str) -> PathBuf {
    let folder = testing::grammars_folder();
    let grammars = CoreGrammars::in_folder(folder.clone());
    let registered = by_name(language).unwrap_or_else(|| panic!("no language {language}"));
    match grammars.state(registered) {
        Ok(GrammarState::There(library)) => library,
        other => panic!("{language}: no grammar in {}: {other:?}", folder.display()),
    }
}

/// `doctor`'s line for `language`'s grammar in the tests' folder.
pub fn grammar_there_line(language: &str) -> String {
    format!("  grammar: there ({})\n", tests_grammar(language).display())
}

/// `doctor --json`'s `grammar` of `language` in the tests' folder.
pub fn grammar_there_json(language: &str) -> Value {
    json!({
        "state": "there",
        "path": tests_grammar(language).display().to_string(),
        "why": null
    })
}
