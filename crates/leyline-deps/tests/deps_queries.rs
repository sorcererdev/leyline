//! Every registered language's `deps.toml` queries compile for its grammar. No command
//! checks them all, since a language's queries are checked only when its files are
//! parsed: so a broken file fails the suite here.

use sorcerer_leyline_deps::{check_queries, config_of};
use sorcerer_leyline_lang::adapters::testing;

#[test]
fn every_language_s_deps_queries_compile_for_its_grammar() {
    let mut checked = 0;
    for language in sorcerer_leyline_lang::all() {
        let Some(config) = config_of(language) else {
            continue;
        };
        // A panic here names `languages/<name>/deps.toml: <key>: …`.
        check_queries(testing::ready(language.name));
        checked += usize::from(config.exports.is_some())
            + usize::from(config.bases.is_some())
            + usize::from(language.calls_scm().is_some());
    }
    assert!(checked > 0, "no language gives a query to check");
}
