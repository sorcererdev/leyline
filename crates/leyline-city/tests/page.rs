//! The page: one file that carries the description and names no other origin.

mod common;

use common::{def, input, item, module};
use sorcerer_leyline_city::{describe, live_page, page};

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

/// What the page `leyline city` writes holds none of: it names no other origin and uses
/// no network.
const NO_OTHER_ORIGIN: [&str; 14] = [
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
];

/// The page's text without the name of the kind of line `import`, in the only forms
/// the page may write it: a whole quoted string, and the whole text of an element.
/// Everything else that holds the word is still refused.
fn without_the_kind_import(text: &str) -> String {
    text.replace("\"import\"", "\"\"").replace(">import<", "><")
}

/// Whether `text` holds `banned`, the name of the kind `import` left aside.
fn holds(text: &str, banned: &str) -> bool {
    without_the_kind_import(text).contains(banned)
}

#[test]
fn the_page_names_no_other_origin() {
    let defs = vec![module("a.py", 1)];
    let text = page(&describe(&input(defs.clone(), defs, Vec::new())));
    for banned in NO_OTHER_ORIGIN {
        assert!(!holds(&text, banned), "the page holds {banned}");
    }
    let template =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/page.html")).unwrap();
    assert_eq!(
        template.lines().filter(|l| *l == "/*DESCRIPTION*/").count(),
        1
    );
}

#[test]
fn the_guard_still_refuses_an_import_that_loads() {
    let refused = |text: &str| NO_OTHER_ORIGIN.iter().any(|banned| holds(text, banned));
    for text in [
        "import(\"x\")",
        "import x from \"y\"",
        "@import \"a.css\"",
        "importScripts(\"x\")",
        "kind('import')",
        "// import",
    ] {
        assert!(refused(text), "the guard lets {text} be");
    }
    for text in [
        "<option value=\"import\">import</option>",
        "kind(\"import\")",
    ] {
        assert!(!refused(text), "the guard refuses {text}");
    }
}

/// The text of the page as it is written in the crate, before any description is put in.
fn template() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/page.html")).unwrap()
}

#[test]
fn the_page_writes_the_word_import_in_its_two_places_only() {
    let text = template();
    // The control's option, its value and its text, and the key of the columns: three
    // times, on two lines, each whole line as written here.
    assert_eq!(text.matches("import").count(), 3);
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("import")).collect();
    assert_eq!(
        lines,
        [
            "<option value=\"import\">import</option>",
            "  var COLUMN = { \"uses\": 0, \"call\": 1, \"inherits\": 2, \"other\": 3, \"import\": 4 };"
        ]
    );
}

#[test]
fn the_page_has_its_hook() {
    let text = template();
    for name in [
        "leylineCity",
        "select",
        "selected",
        "lit",
        "drawn",
        "firstDrawMs",
    ] {
        assert!(text.contains(name), "the page lacks {name}");
    }
    assert!(text.contains("window.leylineCity"));
}

#[test]
fn the_sentences_are_outside_what_scrolls() {
    let text = template();
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("the page lacks {what}"))
    };
    let head = at("id=\"head\"");
    let sentences = at("id=\"sentences\"");
    let scroll = at("id=\"scroll\"");
    assert!(head < sentences, "the sentences come before the head");
    assert!(sentences < scroll, "the sentences are inside what scrolls");
    let closed = text[head..]
        .find("</header>")
        .map(|i| head + i)
        .expect("the head is closed");
    assert!(
        closed < scroll,
        "the head is not closed before what scrolls"
    );
    let rule = at("#head {");
    let body = &text[rule..rule + text[rule..].find('}').expect("the rule ends")];
    assert!(body.contains("flex: none"), "the rule of the head: {body}");
}

#[test]
fn the_page_writes_no_line_of_its_own() {
    let text = template();
    for line in [
        "not settled",
        "files not known",
        "cannot speak for",
        "inputs changed",
        "not complete",
        "was not asked for",
    ] {
        assert!(!text.contains(line), "the page writes {line}");
    }
}

#[test]
fn the_page_never_sets_inner_html() {
    let text = template();
    for banned in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
    ] {
        assert!(!text.contains(banned), "the page holds {banned}");
    }
}

#[test]
fn the_page_holds_every_colour_of_the_plan() {
    let text = template().to_lowercase();
    let light = [
        "#257de0", "#f47230", "#00b894", "#9c9c9c", "#d9d9d9", "#f5dc8a", "#ffffff", "#f2f2f2",
        "#191919", "#666666",
    ];
    let dark = [
        "#338ced", "#e76624", "#00a888", "#666666", "#3a3a3a", "#6b5a1e", "#191919", "#242424",
        "#efefef", "#9c9c9c",
    ];
    for colour in light.iter().chain(&dark) {
        assert!(text.contains(colour), "the page lacks {colour}");
    }
}

#[test]
fn the_page_says_every_kind_in_words() {
    let text = template();
    for words in [
        "added",
        "removed",
        "changed",
        "identifiers changed",
        "references updated",
        "reordered",
        "moved",
    ] {
        assert!(
            text.contains(&format!("\"{words}\"")),
            "the page does not say \"{words}\""
        );
    }
}

#[test]
fn the_label_is_text() {
    let text = template();
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("the page lacks {what}"))
    };
    let hover = at("id=\"hover\"");
    assert!(at("id=\"map\"") < hover, "the label is before the map");
    assert!(hover < at("id=\"panel\""), "the label is outside the map");
}

#[test]
fn the_label_wraps_and_is_never_cut() {
    let text = template();
    let rule = text
        .find("#hover {")
        .expect("the page has a rule for the label");
    let body = &text[rule..rule + text[rule..].find('}').expect("the rule ends")];
    assert!(
        body.contains("overflow-wrap"),
        "the rule of the label: {body}"
    );
    assert!(!body.contains("nowrap"), "the rule of the label: {body}");
    assert!(!body.contains("ellipsis"), "the rule of the label: {body}");
}

/// The body of the style rule that begins `start`, up to its `}`.
fn rule(text: &str, start: &str) -> String {
    let at = text
        .find(start)
        .unwrap_or_else(|| panic!("the page has no rule {start}"));
    text[at..at + text[at..].find('}').expect("the rule ends")].to_string()
}

#[test]
fn the_code_scrolls_by_itself() {
    let text = template();
    let code = rule(&text, "#code {");
    assert!(
        code.contains("overflow: auto"),
        "the rule of the code: {code}"
    );
    assert!(code.contains("max-height"), "the rule of the code: {code}");
    let scroll = rule(&text, "#scroll {");
    assert!(
        scroll.contains("min-height"),
        "the rule of the list: {scroll}"
    );
}

#[test]
fn the_label_of_no_code_is_written_once() {
    let text = template();
    let label = "Code is on this page only for definitions that changed.";
    assert_eq!(text.matches(label).count(), 1, "the label of call 7");
}

#[test]
fn the_selection_keeps_to_its_box() {
    let text = template();
    // In a short window the selection scrolls rather than paint over the list.
    let selection = rule(&text, "#selection {");
    assert!(
        selection.contains("overflow: auto"),
        "the rule of the selection: {selection}"
    );
    // The users' list grows to a few entries' height, then scrolls by itself.
    let users = rule(&text, "#users {");
    assert!(
        users.contains("max-height"),
        "the rule of the users: {users}"
    );
    assert!(
        users.contains("overflow-y: auto"),
        "the rule of the users: {users}"
    );
}

#[test]
fn the_code_keeps_a_floor() {
    let text = template();
    assert!(!text.contains(":has("), "the page leans on :has()");
    // Code of fewer than four rows never shrinks: it keeps its whole height.
    let code = rule(&text, "#code {");
    assert!(
        code.contains("flex: 0 0 auto"),
        "the rule of the code: {code}"
    );
    // Longer code shrinks, but not below four rows.
    let long = rule(&text, "#code.long {");
    assert!(
        long.contains("flex-shrink: 1"),
        "the rule of long code: {long}"
    );
    assert!(
        long.contains("min-height: 6em"),
        "the rule of long code: {long}"
    );
}

#[test]
fn the_list_s_minimum_counts_its_padding() {
    let text = template();
    let scroll = rule(&text, "#scroll {");
    assert!(
        scroll.contains("box-sizing: border-box"),
        "the rule of the list: {scroll}"
    );
    assert!(
        scroll.contains("min-height: 140px"),
        "the rule of the list: {scroll}"
    );
}

#[test]
fn the_number_and_the_sign_stay_in_view() {
    let text = template();
    // The number and the sign stay at the left edge, on the surface, while the text
    // scrolls under them; the number column is as wide as the entry's largest number.
    let no = rule(&text, "#code .no {");
    for part in [
        "position: sticky",
        "left: 0",
        "background: var(--surface)",
        "width: var(--no-width)",
    ] {
        assert!(no.contains(part), "the rule of the number: {no}");
    }
    let sign = rule(&text, "#code .sign {");
    for part in [
        "position: sticky",
        "left: var(--no-width)",
        "background: var(--surface)",
    ] {
        assert!(sign.contains(part), "the rule of the sign: {sign}");
    }
    let code = rule(&text, "#code {");
    assert!(
        code.contains("--no-width: calc(max(4, var(--digits, 4)) * 1ch + 1ch + 7px)"),
        "the rule of the code: {code}"
    );
    // The marks of added and removed lines are on the number, which stays.
    let row = rule(&text, "#code .row {");
    assert!(!row.contains("border-left"), "the rule of a row: {row}");
    let added = rule(&text, "#code .row.added .no {");
    assert!(
        added.contains("border-left-color: var(--added)"),
        "the rule of an added number: {added}"
    );
    let removed = rule(&text, "#code .row.removed .no {");
    assert!(
        removed.contains("border-left: 3px dashed var(--ink)"),
        "the rule of a removed number: {removed}"
    );
}

#[test]
fn every_row_is_as_wide_as_the_widest() {
    let text = template();
    // One column whose minimum is the widest row and which takes the box's free space
    // when it is narrower: every row stretches to it, so each row's number stays in view
    // at any sideways scroll. (A minimum of 100% of the box, as `minmax(100%, max-content)`
    // gave, left the track at the box's width: a track grows to its maximum only into
    // free space.)
    let code = rule(&text, "#code {");
    for part in [
        "display: grid",
        "grid-template-columns: minmax(max-content, 1fr)",
        "container-type: inline-size",
    ] {
        assert!(code.contains(part), "the rule of the code: {code}");
    }
    let row = rule(&text, "#code .row {");
    assert!(!row.contains("max-content"), "the rule of a row: {row}");
    // The fold keeps the box's width and stays at its left edge, so its line reads at
    // any sideways scroll.
    let fold = rule(&text, "#code .fold {");
    for part in [
        "position: sticky",
        "left: 0",
        "justify-self: start",
        "width: 100cqi",
    ] {
        assert!(fold.contains(part), "the rule of a fold: {fold}");
    }
}

#[test]
fn the_panel_takes_its_width_from_one_value() {
    let text = template();
    // The panel's width is the custom property `--panel-width`, 360 pixels when unset; the
    // rule holds no other width of its own, and its border counts within that width.
    let panel = rule(&text, "#panel {");
    let flex = "flex: 0 0 var(--panel-width, 360px)";
    let width = "width: var(--panel-width, 360px)";
    for part in [flex, width, "box-sizing: border-box"] {
        assert!(panel.contains(part), "the rule of the panel: {panel}");
    }
    let rest = panel.replace(flex, "").replace(width, "");
    for fixed in ["360", "width:", "flex:", "flex-basis"] {
        assert!(!rest.contains(fixed), "the rule of the panel: {panel}");
    }
    for constant in ["PANEL_START = 360", "PANEL_LEAST = 280", "MAP_LEAST = 240"] {
        assert!(text.contains(constant), "the page lacks {constant}");
    }
    assert!(text.contains("panelWidth"), "the hook lacks panelWidth");
}

#[test]
fn the_handle_is_between_the_map_and_the_panel() {
    let text = template();
    let at = |what: &str| {
        text.find(what)
            .unwrap_or_else(|| panic!("the page lacks {what}"))
    };
    let map = at("<div id=\"map\">");
    let start = at("<div id=\"panel-handle\"");
    let tag = &text[start..start + text[start..].find('>').expect("the tag ends")];
    assert!(start < at("id=\"panel\""), "the handle is after the panel");
    // Every element opened since the map, the map with them, is closed before the handle.
    let between = &text[map..start];
    assert_eq!(
        between.matches("<div").count(),
        between.matches("</div>").count(),
        "the handle is inside the map"
    );
    for part in [
        "role=\"separator\"",
        "aria-orientation=\"vertical\"",
        "aria-label=\"Panel width\"",
        "tabindex=\"0\"",
    ] {
        assert!(tag.contains(part), "the handle: {tag}");
    }
    let handle = rule(&text, "#panel-handle {");
    for part in ["width: 6px", "cursor: col-resize"] {
        assert!(handle.contains(part), "the rule of the handle: {handle}");
    }
}

/// The lines of `text` that are exactly `/*LIVE*/`.
fn live_lines(text: &str) -> usize {
    text.lines().filter(|l| *l == "/*LIVE*/").count()
}

#[test]
fn the_written_page_holds_no_line_of_the_live_page() {
    let defs = vec![module("a.py", 1)];
    let description = describe(&input(defs.clone(), defs, Vec::new()));
    let text = page(&description);
    assert_eq!(live_lines(&text), 0);
    assert!(!text.contains("/*LIVE*/"));
    // Only the marker and the line `/*LIVE*/` with its line feed differ from the template.
    let json = serde_json::to_string(&description)
        .unwrap()
        .replace('<', "\\u003c");
    let template = template();
    assert_eq!(
        text.len(),
        template.len() - "/*LIVE*/\n".len() - "/*DESCRIPTION*/".len() + json.len()
    );
    assert_eq!(
        text.replace(&json, "/*DESCRIPTION*/"),
        template.replace("/*LIVE*/\n", "")
    );
}

#[test]
fn the_live_line_stands_in_the_script_after_the_hook() {
    let text = template();
    assert_eq!(live_lines(&text), 1);
    let script = text.rfind("<script>").expect("the page has its script");
    let live = text.find("\n/*LIVE*/\n").expect("the line stands alone") + 1;
    let hook = text.find("window.leylineCity = api").expect("the hook");
    let end = text.rfind("})();").expect("the script's function ends");
    assert!(
        script < hook && hook < live && live < end,
        "the line /*LIVE*/"
    );
}

/// The text of `live.js`, the live page's own script.
fn live_script() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/live.js")).unwrap()
}

#[test]
fn the_live_page_holds_no_description() {
    let text = live_page();
    assert_eq!(read_back(&text), serde_json::Value::Null);
    // The line `/*LIVE*/` is replaced by the text of `live.js`, and nothing else differs
    // from the template but the description's `null`.
    assert_eq!(live_lines(&text), 0);
    let script = live_script();
    assert_eq!(
        text,
        template()
            .replace("/*DESCRIPTION*/", "null")
            .replace("/*LIVE*/", script.trim_end_matches(['\r', '\n']))
    );
}

#[test]
fn the_live_page_names_no_other_origin() {
    let text = live_page();
    for banned in NO_OTHER_ORIGIN.into_iter().filter(|b| *b != "fetch(") {
        assert!(!holds(&text, banned), "the live page holds {banned}");
    }
    for banned in [
        "localStorage",
        "sessionStorage",
        "cookie",
        "console.",
        "open(",
    ] {
        assert!(!text.contains(banned), "the live page holds {banned}");
    }
    // Every request goes to the page's own origin, by a relative address.
    for (call, address) in [
        ("fetch(", "\"answer\" + location.search)"),
        ("EventSource(", "\"events\" + location.search)"),
    ] {
        let at: Vec<usize> = text.match_indices(call).map(|(i, _)| i).collect();
        assert_eq!(at.len(), 1, "{call} once in the live page");
        for i in at {
            let rest = &text[i + call.len()..];
            assert!(
                rest.starts_with(address),
                "{call}{}",
                &rest[..rest.len().min(40)]
            );
        }
    }
    // Its script closes no element and is closed only where the page closes it.
    let script = live_script();
    let lower = script.to_lowercase();
    for banned in ["</script", "<!--", "/*live*/", "/*description*/"] {
        assert!(!lower.contains(banned), "live.js holds {banned}");
    }
    assert_eq!(
        text.matches("</script>").count(),
        text.matches("<script").count()
    );
}

#[test]
fn the_written_page_does_not_follow() {
    let defs = vec![module("a.py", 1)];
    let text = page(&describe(&input(defs.clone(), defs, Vec::new())));
    for banned in ["EventSource", "fetch(", "location.search"] {
        assert!(!text.contains(banned), "the written page holds {banned}");
    }
}

#[test]
fn the_page_can_be_given_a_description() {
    let text = template();
    for name in ["give:", "arrived:", "view:"] {
        assert!(text.contains(name), "the hook lacks {name}");
    }
}

#[test]
fn the_label_of_a_choice_gone_is_the_page_s_own() {
    let text = template();
    let label = "no longer on the map";
    assert_eq!(text.matches(label).count(), 1, "the label of a choice gone");
}
