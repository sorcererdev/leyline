//! The code the description carries for each change: which text, which lines, and how
//! two texts are compared. Every expected value below was worked out by hand from the
//! rules.

mod common;

use std::collections::BTreeSet;

use common::{SHOP, input, item, numbered, one_file, placed, shop, sources, whole, with_sources};
use sorcerer_leyline_city::{Code, Def, Input, Line, Mark, code_bytes, code_paths, describe};

/// `SHOP` as it is, at `path`.
fn plain_shop(path: &str) -> Vec<Def> {
    shop(path, SHOP, "class Shop:", "return 1")
}

fn code_of(data: &Input) -> Vec<Code> {
    describe(data).code.expect("the input has sources")
}

/// A line as its mark, its two numbers and its text.
type Row<'a> = (Option<Mark>, Option<u32>, Option<u32>, &'a str);

fn rows(code: &Code) -> Vec<Row<'_>> {
    code.lines
        .iter()
        .map(|line| (line.mark, line.a, line.b, line.text.as_str()))
        .collect()
}

fn texts(lines: &[&Line]) -> String {
    lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `SHOP` with `Shop.open` added at `B`, or `Shop`, or the module.
fn shop_added(address: &str) -> Input {
    let data = input(
        vec![],
        plain_shop("shop.py"),
        vec![item(address, "added", None)],
    );
    with_sources(data, sources(&[], &[("shop.py", SHOP)]))
}

const SHOP_7: &str = "import os

class Shop:
    def open(self):
        return 7

    def close(self):
        return 2
";

/// `Shop.open` returns 1 at `A` and 7 at `B`.
fn body_changed() -> Input {
    let data = input(
        plain_shop("shop.py"),
        shop("shop.py", SHOP_7, "class Shop:", "return 7"),
        vec![item("shop.py:Shop.open", "body_changed", None)],
    );
    with_sources(data, sources(&[("shop.py", SHOP)], &[("shop.py", SHOP_7)]))
}

const OLD: &str = "# old
import os

class Shop:
    def open(self):
        return 0

    def close(self):
        return 2
";

/// `Shop.open` was in `old.py`, where it returned 0.
fn read_at_from() -> Input {
    let data = input(
        shop("old.py", OLD, "class Shop:", "return 0"),
        plain_shop("shop.py"),
        vec![item(
            "shop.py:Shop.open",
            "references_updated",
            Some("old.py:Shop.open"),
        )],
    );
    with_sources(data, sources(&[("old.py", OLD)], &[("shop.py", SHOP)]))
}

const SHOP_BASE: &str = "import os

class Shop(Base):
    def open(self):
        return 7

    def close(self):
        return 2
";

/// A line of `Shop`'s own changed, and the body of `Shop.open` too.
fn holder_changed() -> Input {
    let data = input(
        plain_shop("shop.py"),
        shop("shop.py", SHOP_BASE, "class Shop(Base):", "return 7"),
        vec![
            item("shop.py:Shop", "body_changed", None),
            item("shop.py:Shop.open", "body_changed", None),
        ],
    );
    with_sources(
        data,
        sources(&[("shop.py", SHOP)], &[("shop.py", SHOP_BASE)]),
    )
}

/// Every fixture above with an entry of two texts.
fn compared() -> Vec<Input> {
    vec![body_changed(), read_at_from(), holder_changed()]
}

#[test]
fn a_definition_s_lines_keep_their_indentation() {
    let data = shop_added("shop.py:Shop.open");
    let code = code_of(&data);
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(4), "    def open(self):"),
            (None, None, Some(5), "        return 1"),
        ]
    );
    assert!(code[0].folds.is_empty());
    let value = serde_json::to_value(&code[0].lines[0]).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"b": 4, "text": "    def open(self):"})
    );
}

#[test]
fn a_holder_has_its_own_lines() {
    let code = code_of(&shop_added("shop.py:Shop"));
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(3), "class Shop:"),
            (None, None, Some(4), "    def open(self):"),
            (None, None, Some(6), ""),
            (None, None, Some(7), "    def close(self):"),
        ]
    );

    let code = code_of(&shop_added("shop.py"));
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(1), "import os"),
            (None, None, Some(2), ""),
            (None, None, Some(3), "class Shop:"),
        ]
    );
}

#[test]
fn a_removed_definition_has_its_text_at_a() {
    let data = input(
        plain_shop("shop.py"),
        vec![],
        vec![item("shop.py:Shop.close", "removed", None)],
    );
    let code = code_of(&with_sources(data, sources(&[("shop.py", SHOP)], &[])));
    assert_eq!(
        rows(&code[0]),
        [
            (None, Some(7), None, "    def close(self):"),
            (None, Some(8), None, "        return 2"),
        ]
    );
}

#[test]
fn a_changed_body_is_compared() {
    let code = code_of(&body_changed());
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Kept), Some(4), Some(4), "    def open(self):"),
            (Some(Mark::Removed), Some(5), None, "        return 1"),
            (Some(Mark::Added), None, Some(5), "        return 7"),
        ]
    );
    let value = serde_json::to_value(&code[0].lines[1]).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"mark": "removed", "a": 5, "text": "        return 1"})
    );
}

#[test]
fn the_text_at_a_is_read_at_from() {
    let code = code_of(&read_at_from());
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Kept), Some(5), Some(4), "    def open(self):"),
            (Some(Mark::Removed), Some(6), None, "        return 0"),
            (Some(Mark::Added), None, Some(5), "        return 1"),
        ]
    );
}

#[test]
fn a_moved_definition_has_one_text() {
    let one_text = [
        (None, None, Some(4), "    def open(self):"),
        (None, None, Some(5), "        return 1"),
    ];

    let data = input(
        plain_shop("shop.py"),
        plain_shop("store.py"),
        vec![item(
            "store.py:Shop.open",
            "moved",
            Some("shop.py:Shop.open"),
        )],
    );
    let data = with_sources(data, sources(&[("shop.py", SHOP)], &[("store.py", SHOP)]));
    assert_eq!(rows(&code_of(&data)[0]), one_text);

    let data = input(
        plain_shop("shop.py"),
        plain_shop("shop.py"),
        vec![item(
            "shop.py:Shop.open",
            "reordered",
            Some("shop.py:Shop.open"),
        )],
    );
    let data = with_sources(data, sources(&[("shop.py", SHOP)], &[("shop.py", SHOP)]));
    assert_eq!(rows(&code_of(&data)[0]), one_text);
}

#[test]
fn a_change_inside_a_member_is_not_its_holder_s() {
    let code = code_of(&holder_changed());
    assert_eq!(code.len(), 2);
    assert!(
        code[0]
            .lines
            .iter()
            .all(|line| !line.text.contains("return"))
    );
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Removed), Some(3), None, "class Shop:"),
            (Some(Mark::Added), None, Some(3), "class Shop(Base):"),
            (Some(Mark::Kept), Some(4), Some(4), "    def open(self):"),
            (Some(Mark::Kept), Some(6), Some(6), ""),
            (Some(Mark::Kept), Some(7), Some(7), "    def close(self):"),
        ]
    );
}

const SHOP_MODE: &str = "import os

class Shop:
    def open(self, mode):
        return 1

    def close(self):
        return 2
";

#[test]
fn a_change_to_a_member_s_first_line_is_its_holder_s_too() {
    // The first line of `Shop.open` is among `Shop`'s own lines, so `Shop`'s entry shows
    // it changed, and so does `Shop.open`'s.
    let at_b = vec![
        placed("shop.py", None, SHOP_MODE, "import os", "return 2"),
        placed(
            "shop.py:Shop",
            Some("shop.py"),
            SHOP_MODE,
            "class Shop:",
            "return 2",
        ),
        placed(
            "shop.py:Shop.open",
            Some("shop.py:Shop"),
            SHOP_MODE,
            "def open(self, mode):",
            "return 1",
        ),
        placed(
            "shop.py:Shop.close",
            Some("shop.py:Shop"),
            SHOP_MODE,
            "def close(self):",
            "return 2",
        ),
    ];
    let data = input(
        plain_shop("shop.py"),
        at_b,
        vec![
            item("shop.py:Shop", "body_changed", None),
            item("shop.py:Shop.open", "body_changed", None),
        ],
    );
    let data = with_sources(
        data,
        sources(&[("shop.py", SHOP)], &[("shop.py", SHOP_MODE)]),
    );
    let code = code_of(&data);
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Kept), Some(3), Some(3), "class Shop:"),
            (Some(Mark::Removed), Some(4), None, "    def open(self):"),
            (
                Some(Mark::Added),
                None,
                Some(4),
                "    def open(self, mode):"
            ),
            (Some(Mark::Kept), Some(6), Some(6), ""),
            (Some(Mark::Kept), Some(7), Some(7), "    def close(self):"),
        ]
    );
    assert_eq!(
        rows(&code[1]),
        [
            (Some(Mark::Removed), Some(4), None, "    def open(self):"),
            (
                Some(Mark::Added),
                None,
                Some(4),
                "    def open(self, mode):"
            ),
            (Some(Mark::Kept), Some(5), Some(5), "        return 1"),
        ]
    );
}

#[test]
fn kept_and_added_give_b_kept_and_removed_give_a() {
    for data in compared() {
        let code = code_of(&data);
        for (i, entry) in code.iter().enumerate() {
            let it = &data.items[i];
            // The own text of each end, as an entry of one text gives it.
            let mut at_b = data.clone();
            at_b.items = vec![item(&it.address, "added", None)];
            let mut at_a = data.clone();
            let at = it.from.as_deref().unwrap_or(&it.address);
            at_a.items = vec![item(at, "removed", None)];
            let own = |one: &Input| texts(&code_of(one)[0].lines.iter().collect::<Vec<_>>());

            let with_b: Vec<&Line> = entry.lines.iter().filter(|l| l.b.is_some()).collect();
            let with_a: Vec<&Line> = entry.lines.iter().filter(|l| l.a.is_some()).collect();
            assert_eq!(texts(&with_b), own(&at_b), "{}", it.address);
            assert_eq!(texts(&with_a), own(&at_a), "{}", it.address);
            assert!(entry.lines.iter().all(|line| line.mark.is_some()));
        }
    }
}

#[test]
fn carriage_returns_and_a_missing_last_line_feed_are_kept() {
    let text = "first\r\n  second\r\nthird";
    let data = input(
        vec![],
        vec![whole("a.txt", text)],
        vec![item("a.txt", "added", None)],
    );
    let code = code_of(&with_sources(data, sources(&[], &[("a.txt", text)])));
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(1), "first\r"),
            (None, None, Some(2), "  second\r"),
            (None, None, Some(3), "third"),
        ]
    );
    assert_eq!(texts(&code[0].lines.iter().collect::<Vec<_>>()), text);

    // The same with a final line feed: it ends the last line, and the carriage returns
    // stay.
    let text = "first\r\n  second\r\nthird\r\n";
    let code = code_of(&one_file(text));
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(1), "first\r"),
            (None, None, Some(2), "  second\r"),
            (None, None, Some(3), "third\r"),
        ]
    );
    let joined = texts(&code[0].lines.iter().collect::<Vec<_>>());
    assert_eq!(joined + "\n", text);
}

#[test]
fn a_final_line_feed_makes_no_line() {
    // `SHOP` ends in a line feed, and the module's bytes run to the end of the file.
    assert!(SHOP.ends_with('\n'));
    let mut defs = plain_shop("shop.py");
    defs[0] = whole("shop.py", SHOP);
    assert_eq!(defs[0].end_line, 8);
    let data = input(vec![], defs, vec![item("shop.py", "added", None)]);
    let code = code_of(&with_sources(data, sources(&[], &[("shop.py", SHOP)])));
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(1), "import os"),
            (None, None, Some(2), ""),
            (None, None, Some(3), "class Shop:"),
        ]
    );

    // With nothing held, the last line is the file's last line.
    let code = code_of(&one_file(SHOP));
    let last = code[0].lines.last().unwrap();
    assert_eq!((last.b, last.text.as_str()), (Some(8), "        return 2"));
    assert_eq!(code[0].lines.len(), 8);
}

#[test]
fn two_final_line_feeds_keep_one_empty_line() {
    let code = code_of(&one_file("x\n\n"));
    assert_eq!(
        rows(&code[0]),
        [(None, None, Some(1), "x"), (None, None, Some(2), "")]
    );
}

#[test]
fn a_final_line_feed_alone_marks_no_line() {
    let code = code_of(&two_texts("x\ny", "x\ny\n"));
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Kept), Some(1), Some(1), "x"),
            (Some(Mark::Kept), Some(2), Some(2), "y"),
        ]
    );
}

#[test]
fn held_definitions_on_one_line() {
    let one = "struct S { fn a() {} fn b() {} }";
    let defs = vec![
        placed("one.rs", None, one, one, one),
        placed("one.rs:S", Some("one.rs"), one, one, one),
        placed(
            "one.rs:S.a",
            Some("one.rs:S"),
            one,
            "fn a() {}",
            "fn a() {}",
        ),
        placed(
            "one.rs:S.b",
            Some("one.rs:S"),
            one,
            "fn b() {}",
            "fn b() {}",
        ),
    ];
    let items = vec![
        item("one.rs:S", "added", None),
        item("one.rs", "added", None),
    ];
    let data = with_sources(input(vec![], defs, items), sources(&[], &[("one.rs", one)]));
    for entry in code_of(&data) {
        assert_eq!(rows(&entry), [(None, None, Some(1), one)]);
    }

    let two = "struct T { fn a() {
    x
    y
} fn b() {}
} // T";
    let defs = vec![
        placed("two.rs", None, two, "struct T", "} // T"),
        placed("two.rs:T", Some("two.rs"), two, "struct T", "} // T"),
        placed("two.rs:T.a", Some("two.rs:T"), two, "fn a() {", "}"),
        placed(
            "two.rs:T.b",
            Some("two.rs:T"),
            two,
            "fn b() {}",
            "fn b() {}",
        ),
    ];
    assert_eq!((defs[2].start_line, defs[2].end_line), (1, 4));
    let items = vec![
        item("two.rs:T", "added", None),
        item("two.rs:T.a", "added", None),
    ];
    let data = with_sources(input(vec![], defs, items), sources(&[], &[("two.rs", two)]));
    let code = code_of(&data);
    assert_eq!(
        rows(&code[0]),
        [
            (None, None, Some(1), "struct T { fn a() {"),
            (None, None, Some(4), "} fn b() {}"),
            (None, None, Some(5), "} // T"),
        ]
    );
    assert_eq!(
        rows(&code[1]),
        [
            (None, None, Some(1), "fn a() {"),
            (None, None, Some(2), "    x"),
            (None, None, Some(3), "    y"),
            (None, None, Some(4), "}"),
        ]
    );
}

/// A file whose text is `a` at `A` and `b` at `B`, its module changed.
fn two_texts(a: &str, b: &str) -> Input {
    let data = input(
        vec![whole("c.txt", a)],
        vec![whole("c.txt", b)],
        vec![item("c.txt", "body_changed", None)],
    );
    with_sources(data, sources(&[("c.txt", a)], &[("c.txt", b)]))
}

#[test]
fn compare_is_fixed() {
    // Line numbers are the indices of the comparison plus one.
    let code = code_of(&two_texts("x\ny\nz", "x\nq\nz"));
    assert_eq!(
        rows(&code[0]),
        [
            (Some(Mark::Kept), Some(1), Some(1), "x"),
            (Some(Mark::Removed), Some(2), None, "y"),
            (Some(Mark::Added), None, Some(2), "q"),
            (Some(Mark::Kept), Some(3), Some(3), "z"),
        ]
    );

    let data = two_texts("a\na", "a");
    let first = code_of(&data);
    assert_eq!(
        rows(&first[0]),
        [
            (Some(Mark::Kept), Some(1), Some(1), "a"),
            (Some(Mark::Removed), Some(2), None, "a"),
        ]
    );
    assert_eq!(first, code_of(&data));
}

#[test]
fn code_is_beside_changes() {
    let mut data = body_changed();
    data.items
        .push(item("shop.py:Shop.close", "reordered", None));
    let description = describe(&data);
    let code = description.code.as_ref().unwrap();
    assert_eq!(code.len(), description.changes.len());
    assert!(
        code[0]
            .lines
            .iter()
            .any(|line| line.text == "        return 7")
    );
    assert_eq!(
        rows(&code[1]),
        [
            (None, None, Some(7), "    def close(self):"),
            (None, None, Some(8), "        return 2"),
        ]
    );

    data.sources = None;
    let description = describe(&data);
    assert_eq!(description.code, None);
    let value = serde_json::to_value(&description).unwrap();
    assert!(value.get("code").is_none());
}

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

#[test]
fn code_paths_names_each_end() {
    let paths = code_paths(&shop_added("shop.py:Shop.open"));
    assert_eq!((paths.a, paths.b), (set(&[]), set(&["shop.py"])));

    let paths = code_paths(&body_changed());
    assert_eq!((paths.a, paths.b), (set(&["shop.py"]), set(&["shop.py"])));

    let paths = code_paths(&read_at_from());
    assert_eq!((paths.a, paths.b), (set(&["old.py"]), set(&["shop.py"])));

    let data = input(
        plain_shop("shop.py"),
        plain_shop("store.py"),
        vec![
            item("store.py:Shop.open", "moved", Some("shop.py:Shop.open")),
            item("shop.py:Shop.close", "removed", None),
        ],
    );
    let paths = code_paths(&data);
    assert_eq!((paths.a, paths.b), (set(&["shop.py"]), set(&["store.py"])));
}

#[test]
#[should_panic(expected = "shop.py")]
fn a_file_missing_from_sources_is_the_caller_s_fault() {
    let mut data = shop_added("shop.py:Shop.open");
    data.sources = Some(sources(&[], &[]));
    describe(&data);
}

#[test]
#[should_panic(expected = "shop.py:Shop.open")]
fn bytes_outside_the_file_are_the_caller_s_fault() {
    let mut data = shop_added("shop.py:Shop.open");
    data.sources = Some(sources(&[], &[("shop.py", "import os\n")]));
    describe(&data);
}

/// Whether the line at `index` lies inside one of `folds`.
fn folded(folds: &[[u32; 2]], index: usize) -> bool {
    folds
        .iter()
        .any(|&[first, after]| (first as usize..after as usize).contains(&index))
}

#[test]
fn sixty_lines_are_not_folded() {
    let code = code_of(&one_file(&numbered(60, &[])));
    assert_eq!(code[0].lines.len(), 60);
    assert_eq!(code[0].folds, Vec::<[u32; 2]>::new());
}

#[test]
fn a_long_text_keeps_its_head_and_tail() {
    let code = code_of(&one_file(&numbered(61, &[])));
    assert_eq!(code[0].lines.len(), 61);
    assert_eq!(code[0].folds, [[40, 51]]);

    let code = code_of(&one_file(&numbered(200, &[])));
    assert_eq!(code[0].lines.len(), 200);
    assert_eq!(code[0].folds, [[40, 190]]);
}

#[test]
fn a_long_comparison_folds_only_kept_runs() {
    let code = code_of(&two_texts(&numbered(100, &[]), &numbered(100, &[50])));
    let entry = &code[0];
    // Kept 0 to 49, line 50 removed at 50 and added at 51, kept 52 to 100.
    assert_eq!(entry.lines.len(), 101);
    let changed: Vec<usize> = (0..entry.lines.len())
        .filter(|&i| entry.lines[i].mark != Some(Mark::Kept))
        .collect();
    assert_eq!(changed, [50, 51]);

    let folds = &entry.folds;
    assert!(!folds.is_empty());
    for &i in &changed {
        assert!(!folded(folds, i), "changed line {i} is folded");
    }
    for i in 0..3 {
        assert!(!folded(folds, i), "line {i} is folded");
    }
    for i in 47..=54 {
        assert!(!folded(folds, i), "line {i}, near a change, is folded");
    }
    assert!(folds.iter().all(|&[first, after]| after - first >= 5));
    assert_eq!(*folds, [[3, 47], [55, 101]]);
}

#[test]
fn a_short_kept_run_is_not_folded() {
    let code = code_of(&two_texts(&numbered(100, &[]), &numbered(100, &[40, 51])));
    let entry = &code[0];
    // Line 40 removed at 40 and added at 41; lines 41 to 50 kept at 42 to 51; line 51
    // removed at 52 and added at 53. Of the 10 kept between them, 42 to 44 and 49 to 51
    // are near a change, and the 4 left, 45 to 48, are too few to fold.
    assert_eq!(entry.lines.len(), 102);
    assert_eq!(entry.lines[41].mark, Some(Mark::Added));
    assert_eq!(entry.lines[52].mark, Some(Mark::Removed));
    assert!((42..52).all(|i| entry.lines[i].mark == Some(Mark::Kept)));
    for i in 42..52 {
        assert!(!folded(&entry.folds, i), "line {i} is folded");
    }
    assert_eq!(entry.folds, [[3, 37], [57, 102]]);
}

#[test]
fn a_run_of_exactly_five_kept_lines_is_folded() {
    let code = code_of(&two_texts(&numbered(100, &[]), &numbered(100, &[40, 52])));
    let entry = &code[0];
    // Line 40 removed at 40 and added at 41; lines 41 to 51 kept at 42 to 52; line 52
    // removed at 53 and added at 54. Of the 11 kept between them, 42 to 44 and 50 to 52
    // are near a change, and the 5 left, 45 to 49, are a fold.
    assert_eq!(entry.lines.len(), 102);
    assert_eq!(entry.lines[41].mark, Some(Mark::Added));
    assert_eq!(entry.lines[53].mark, Some(Mark::Removed));
    assert!((42..53).all(|i| entry.lines[i].mark == Some(Mark::Kept)));
    assert_eq!(entry.folds, [[3, 37], [45, 50], [58, 102]]);
}

#[test]
fn a_long_comparison_with_nothing_changed_folds_as_one_text() {
    let code = code_of(&two_texts(&numbered(61, &[]), &numbered(61, &[])));
    assert_eq!(code[0].lines.len(), 61);
    assert!(
        code[0]
            .lines
            .iter()
            .all(|line| line.mark == Some(Mark::Kept))
    );
    assert_eq!(code[0].folds, [[40, 51]]);

    let code = code_of(&two_texts(&numbered(200, &[]), &numbered(200, &[])));
    assert_eq!(code[0].folds, [[40, 190]]);
}

#[test]
fn code_bytes_counts_the_text() {
    // The module of `SHOP`, every line its own: 9 + 0 + 11 + 19 + 16 + 0 + 20 + 16.
    let data = input(
        vec![],
        vec![whole("shop.py", SHOP)],
        vec![item("shop.py", "added", None)],
    );
    let data = with_sources(data, sources(&[], &[("shop.py", SHOP)]));
    assert_eq!(code_bytes(&describe(&data)), 91);
    // The line feeds are not counted.
    assert_eq!(SHOP.len(), 91 + 8);

    // Every entry is counted: "    def open(self):" (19), "        return 1" (16) and
    // "        return 7" (16).
    assert_eq!(code_bytes(&describe(&body_changed())), 51);

    // Two characters of two bytes each.
    assert_eq!(code_bytes(&describe(&one_file("\u{e9}\u{e9}"))), 4);

    let mut data = body_changed();
    data.sources = None;
    assert_eq!(code_bytes(&describe(&data)), 0);
}
