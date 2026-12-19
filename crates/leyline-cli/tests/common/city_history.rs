//! The history `tests/city.rs` and `tests/live.rs` describe: two commits in two
//! languages, and the text of each definition they hold.

use super::history::History;

pub const PY_KEEP: &str = "def keep(x):\n    y = x + 1\n    return y * 2\n";
pub const PY_EDIT: &str = "def edit_me(a, b):\n    return a + b\n";
pub const PY_EDIT_2: &str = "def edit_me(a, b):\n    total = a + b\n    return total * 3\n";
pub const PY_GONE: &str = "def gone(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
pub const PY_NEW: &str = "def brand_new(path):\n    with open(path) as handle:\n        lines = handle.read().splitlines()\n    return [line.strip() for line in lines if line]\n";
pub const PY_RENAME_ME: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 2\n    return total + len(items)\n";
pub const PY_FIRST: &str = "def first(a):\n    return a * 11 + 3\n";
pub const PY_SECOND: &str = "def second(b):\n    return b - 7 * b\n";
pub const RS_ONE: &str = "pub fn one(x: u32) -> u32 {\n    let y = x + 1;\n    y * 2\n}\n";
pub const RS_TWO: &str = "pub fn two(x: u32) -> u32 {\n    let y = x + 2;\n    y * 3\n}\n";
pub const RS_THREE: &str = "pub fn three(x: u32) -> u32 {\n    x * x + 5\n}\n";

/// Two commits in two languages: a function added, one removed, one edited, one
/// renamed, two reordered.
pub fn history() -> History {
    let mut h = History::new();
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\n{PY_EDIT}\n\n{PY_GONE}\n\n{PY_RENAME_ME}"),
    )
    .write("src/order.py", format!("{PY_FIRST}\n\n{PY_SECOND}"))
    .write("src/lib.rs", format!("{RS_ONE}\n{RS_TWO}"))
    .write("tests/t.py", PY_KEEP);
    h.commit("one");
    h.write(
        "src/a.py",
        format!(
            "{PY_KEEP}\n\n{PY_EDIT_2}\n\n{}\n\n{PY_NEW}",
            PY_RENAME_ME.replace("rename_me", "renamed")
        ),
    )
    .write("src/order.py", format!("{PY_SECOND}\n\n{PY_FIRST}"))
    .write("src/lib.rs", format!("{RS_TWO}\n{RS_ONE}\n{RS_THREE}"))
    .write("tests/t.py", format!("{PY_KEEP}\n\n{PY_EDIT_2}"));
    h.commit("two");
    h
}
