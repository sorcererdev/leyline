//! The page: one file that carries the description and names no other origin.

mod common;

use common::{def, input, item, module};
use sorcerer_leyline_city::{describe, page};

const OPEN: &str = "<script type=\"application/json\" id=\"city-description\">";

/// The text of the element that carries the description, parsed as the page parses it.
fn read_back(page: &str) -> serde_json::Value {
    let start = page.find(OPEN).expect("the element is there") + OPEN.len();
    let rest = &page[start..];
    let end = rest.find("</script>").expect("the element is closed");
    serde_json::from_str(&rest[..end]).expect("its text is JSON")
}

#[test]
fn the_description_is_read_back_whole() {
    let awkward = [
        "a.py:f<T>",
        "a.py:g>h",
        "a.py:a&b",
        "a.py:q\"r",
        "a.py:s't",
        "a.py:l\u{2028}m",
        "a.py:</script>",
        "a.py:/*DESCRIPTION*/",
    ];
    let mut defs = vec![module("a.py", 1)];
    let mut items = Vec::new();
    for address in awkward {
        defs.push(def(address, Some("a.py"), 10));
        items.push(item(address, "body_changed", None));
    }
    let description = describe(&input(defs.clone(), defs, items));
    let text = page(&description);
    assert_eq!(
        read_back(&text),
        serde_json::to_value(&description).unwrap()
    );
    // The only `</script>` of the page are the closing tags of its own elements.
    assert_eq!(
        text.matches("</script>").count(),
        text.matches("<script").count()
    );
    assert!(text.contains("\\u003c/script>"));
    // The line that stood for the description is gone, and appears nowhere twice.
    assert!(!text.lines().any(|line| line == "/*DESCRIPTION*/"));
}

#[test]
fn the_page_names_no_other_origin() {
    let defs = vec![module("a.py", 1)];
    let text = page(&describe(&input(defs.clone(), defs, Vec::new())));
    for banned in [
        "http:",
        "https:",
        "src=",
        "fetch(",
        "import",
        "@import",
        "url(",
        "<link",
        "XMLHttpRequest",
        "WebSocket",
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
    ] {
        assert!(!text.contains(banned), "the page holds {banned}");
    }
    let template =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/page.html")).unwrap();
    assert_eq!(
        template.lines().filter(|l| *l == "/*DESCRIPTION*/").count(),
        1
    );
}
