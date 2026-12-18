//! A Rust history of four commits: a rename, an edit and two moves.

use super::history::History;

/// The trait impl whose method's address has a path in the trait and spaces.
const RUST_DISPLAY_FOO: &str = "\
impl fmt::Display for Foo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, \"{}x{}\", self.width, self.height)
    }
}
";

/// A second `fmt`, so that the bare name matches two definitions.
const RUST_DISPLAY_BAR: &str = "\
impl fmt::Display for Bar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, \"bar of {}\", self.width + self.height)
    }
}
";

const RUST_AREA: &str = "    pub fn area(&self) -> u32 {
        let total = self.width * self.height;
        if total > 100 { total - 1 } else { total + 1 }
    }
";

const RUST_SCALE: &str = "\
pub fn scale(foo: &Foo, by: u32) -> Foo {
    let width = foo.width * by;
    let height = foo.height * by;
    Foo::new(width, height)
}
";

const RUST_CLAMP: &str = "\
pub fn clamp_value(value: u32, low: u32, high: u32) -> u32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}
";

const RUST_TWICE: &str = "pub fn twice(x: u32) -> u32 {\n    x * 2\n}\n";

/// `src/shapes.rs`: `area` in `impl Foo` or in `impl Bar`, `display` the Display impl
/// of `Foo`, `scale` the function `scale` under its name of the moment, and
/// `clamp_value` at the end when `clamp`.
fn rust_shapes(area_in_bar: bool, display: &str, scale: &str, clamp: bool) -> String {
    let (foo_area, bar_area) = if area_in_bar {
        (String::new(), format!("\n{RUST_AREA}"))
    } else {
        (format!("\n{RUST_AREA}"), String::new())
    };
    let mut s = format!(
        "use std::fmt;\n\n\
         pub struct Foo {{\n    pub width: u32,\n    pub height: u32,\n}}\n\n\
         impl Foo {{\n    pub fn new(width: u32, height: u32) -> Foo {{\n        \
         Foo {{ width, height }}\n    }}\n{foo_area}}}\n\n\
         pub struct Bar {{\n    pub width: u32,\n    pub height: u32,\n}}\n\n\
         impl Bar {{\n    pub fn label(&self) -> String {{\n        \
         format!(\"bar {{}}\", self.width + self.height)\n    }}\n{bar_area}}}\n\n\
         {display}\n{RUST_DISPLAY_BAR}\n{scale}"
    );
    if clamp {
        s.push_str(&format!("\n{RUST_CLAMP}"));
    }
    s
}

/// A Rust history of four commits: `c0` creates `src/shapes.rs` and `src/util.rs`;
/// `c1` renames `scale` to `resize` and edits the body of
/// `src/shapes.rs:impl fmt::Display for Foo.fmt`; `c2` moves `clamp_value` from
/// `src/util.rs` to `src/shapes.rs`; `c3` moves `area` from `impl Foo` to `impl Bar`
/// in the same file.
pub fn rust_history() -> History {
    let display_edited = RUST_DISPLAY_FOO.replace("{}x{}", "{} by {}");
    let resize = RUST_SCALE.replace("scale", "resize");
    let mut h = History::new();
    h.write(
        "src/shapes.rs",
        rust_shapes(false, RUST_DISPLAY_FOO, RUST_SCALE, false),
    )
    .write("src/util.rs", format!("{RUST_CLAMP}\n{RUST_TWICE}"));
    h.commit("create");
    h.write(
        "src/shapes.rs",
        rust_shapes(false, &display_edited, &resize, false),
    );
    h.commit("rename scale, edit fmt");
    h.write(
        "src/shapes.rs",
        rust_shapes(false, &display_edited, &resize, true),
    )
    .write("src/util.rs", RUST_TWICE);
    h.commit("move clamp_value to another file");
    h.write(
        "src/shapes.rs",
        rust_shapes(true, &display_edited, &resize, true),
    );
    h.commit("move area to another impl block");
    h
}
