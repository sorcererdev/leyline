//! A query asked of many files is compiled once for the language: alone in its test
//! binary, so that no other test compiles a query while this one counts.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Budget, parse_file};

#[test]
fn a_query_asked_of_many_files_is_compiled_once() {
    let lang = testing::ready("python");
    let query = "(identifier) @name (string) @text";
    let before = lang.queries_compiled();
    let sources: Vec<String> = (0..50)
        .map(|i| format!("x{i} = \"a\"\n\n\ndef f{i}(y):\n    return y\n"))
        .collect();
    for source in &sources {
        let parsed = parse_file(lang, source.as_bytes(), Budget::unlimited()).unwrap();
        // One run for several captures gives what one run per capture gives.
        let both = parsed.captures(query, &["text", "name", "absent"]).unwrap();
        assert_eq!(both[0], parsed.captured(query, "text").unwrap());
        assert_eq!(both[1], parsed.captured(query, "name").unwrap());
        assert_eq!(both[2], parsed.captured(query, "absent").unwrap());
        assert!(!both[0].is_empty() && !both[1].is_empty(), "{source}");
        assert!(both[2].is_empty());
    }
    assert_eq!(lang.queries_compiled(), before + 1);
}
