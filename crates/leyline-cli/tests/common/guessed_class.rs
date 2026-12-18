//! A Python history whose second commit renames a class, moves it and edits a method.

use sorcerer_leyline_testkit::TestRepo;

const ALPHA: &str = "\
class Alpha:
    def one(self, x):
        total = x * 2 + 1
        if total > 10:
            return total + helper(x)
        return total

    def two(self, y):
        value = y - 3
        while value > 0:
            value = value // 2
        return value

    def three(self, z):
        items = [z, z + 1, z + 2]
        for item in items:
            record(item)
        return len(items)

    def flag(self):
        return True

    def label(self):
        return fmt(self)
";

const FMT: &str = "\
def fmt(thing):
    text = str(thing)
    if len(text) > 20:
        text = text[:20] + \"...\"
    return text.strip()


def show(thing):
    return fmt(thing) + \"!\"
";

/// A history whose second commit renames a class, moves it to another file and edits
/// one of its methods, and renames a function that another of its methods and a
/// function beside it call. The class is linked by its members, as a guess, and so is
/// every member that link carries: `flag` only moved with its container, and `label`
/// had its reference updated as well. Returns the repository and the two commits.
pub fn guessed_class() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("pkg/a.py", ALPHA);
    r.write("pkg/util.py", FMT);
    let c1 = r.commit("first");
    r.mv("pkg/a.py", "lib/b.py");
    r.write(
        "lib/b.py",
        ALPHA
            .replace("Alpha", "Beta")
            .replace("x * 2 + 1", "x * 5 - 7")
            .replace("total + helper(x)", "total - other(x, x)")
            .replace("fmt", "format_thing"),
    );
    r.write("pkg/util.py", FMT.replace("fmt", "format_thing"));
    let c2 = r.commit("rename, move and edit the class; rename fmt");
    (r, c1, c2)
}
