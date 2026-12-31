//! Python's normalisation rules: formatting differences hash the same, real changes
//! do not. Each row is a definition name and two sources that both define it.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Idents, Ready, analyze, normalized_text};

fn py() -> &'static Ready {
    testing::ready("python")
}

/// The `shape` of definition `name` in `src`, and its normalised text.
fn shape(name: &str, src: &str) -> (sorcerer_leyline_lang::Hash, String) {
    let file = analyze(py(), src.as_bytes());
    let i = file
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let text = normalized_text(py(), src.as_bytes(), i, Idents::Keep).unwrap();
    (file.defs[i].shape, text)
}

const EQUAL: &[(&str, &str, &str)] = &[
    (
        "f",
        "def f():\n    \"\"\"Old words.\"\"\"\n    return 1\n",
        "def f():\n    \"\"\"New words.\"\"\"\n    return 1\n",
    ),
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return \"a\"\n",
    ),
    (
        "f",
        "def f():\n    return F'{x}'\n",
        "def f():\n    return f\"{x}\"\n",
    ),
    (
        "f",
        "def f():\n    return g(a, b)\n",
        "def f():\n    return g(\n        a,\n        b,\n    )\n",
    ),
    (
        "f",
        "def f():\n    return (a + b)\n",
        "def f():\n    return a + b\n",
    ),
    (
        "f",
        "def f():\n    return a, b\n",
        "def f():\n    return (\n        a,\n        b,\n    )\n",
    ),
    (
        "f",
        "def f():\n    for (a, b) in c:\n        pass\n",
        "def f():\n    for a, b in c:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    return 0XFF + 1E5\n",
        "def f():\n    return 0xff + 1e5\n",
    ),
    ("C", "class C():\n    x = 1\n", "class C:\n    x = 1\n"),
    ("", "\"\"\"Module words.\"\"\"\nimport os\n", "import os\n"),
    ("", "from a import (b, c)\n", "from a import b, c\n"),
    // Added after Task 4's review.
    ("X", "X = 1 + \\\n    2\n", "X = 1 + 2\n"),
    (
        "f",
        "def f():\n    return f'{x == y}'\n",
        "def f():\n    return f\"{x == y}\"\n",
    ),
    // Near misses of the rules that must still be equal.
    (
        "f",
        "def f():\n    return a,\n",
        "def f():\n    return (a,)\n",
    ),
    (
        "f",
        "def f():\n    return x[a, b]\n",
        "def f():\n    return x[\n        a,\n        b,\n    ]\n",
    ),
    ("f", "def f():\n    a, = b\n", "def f():\n    (a,) = b\n"),
    (
        "f",
        "def f():\n    if (n := g()):\n        pass\n",
        "def f():\n    if n := g():\n        pass\n",
    ),
    (
        "f",
        "def f():\n    while (n := g()):\n        pass\n",
        "def f():\n    while n := g():\n        pass\n",
    ),
    // Found by the formatter test.
    (
        "f",
        "def f():\n    for (a) in b:\n        pass\n",
        "def f():\n    for a in b:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    a = 1; b = 2\n",
        "def f():\n    a = 1\n    b = 2\n",
    ),
    // Fix round 1.
    (
        "f",
        "def f():\n    return f'{(x:=1)}'\n",
        "def f():\n    return f\"{(x:=1)}\"\n",
    ),
    (
        "f",
        "def f():\n    if (a):\n        pass\n",
        "def f():\n    if a:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    if b:\n        pass\n    elif (a):\n        pass\n",
        "def f():\n    if b:\n        pass\n    elif a:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    if b:\n        pass\n    elif (n := g()):\n        pass\n",
        "def f():\n    if b:\n        pass\n    elif n := g():\n        pass\n",
    ),
];

const DIFFERENT: &[(&str, &str, &str)] = &[
    (
        "f",
        "def f():\n    return a and b\n",
        "def f():\n    return a or b\n",
    ),
    (
        "f",
        "def f():\n    return a is b\n",
        "def f():\n    return a is not b\n",
    ),
    ("f", "def f():\n    return 1\n", "def f():\n    return 2\n"),
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return 'b'\n",
    ),
    (
        "f",
        "def f():\n    return 'a\\n'\n",
        "def f():\n    return r'a\\n'\n",
    ),
    (
        "f",
        "def f():\n    return 'a'\n",
        "def f():\n    return b'a'\n",
    ),
    (
        "f",
        "def f():\n    return x.save()\n",
        "def f():\n    return x.delete()\n",
    ),
    (
        "f",
        "def f():\n    return (a,)\n",
        "def f():\n    return (a)\n",
    ),
    (
        "f",
        "def f():\n    return g(a, b)\n",
        "def f():\n    return g((a, b))\n",
    ),
    (
        "f",
        "def f():\n    return g(a, b)\n",
        "def f():\n    return g(b, a)\n",
    ),
    (
        "f",
        "def f():\n    return a, b\n",
        "def f():\n    return [a, b]\n",
    ),
    ("f", "def f(a=1):\n    pass\n", "def f(a=2):\n    pass\n"),
    ("f", "def f(a):\n    pass\n", "def f(b):\n    pass\n"),
    ("f", "def f():\n    pass\n", "async def f():\n    pass\n"),
    ("f", "@cache\ndef f():\n    pass\n", "def f():\n    pass\n"),
    (
        "f",
        "def f():\n    return f'{a}'\n",
        "def f():\n    return f'{b}'\n",
    ),
    (
        "f",
        "def f():\n    f'{log()}'\n    return 1\n",
        "def f():\n    return 1\n",
    ),
    (
        "f",
        "def f():\n    while a:\n        break\n",
        "def f():\n    while a:\n        continue\n",
    ),
    ("C", "class C(Base):\n    x = 1\n", "class C:\n    x = 1\n"),
    // Added after Task 4's review: a self-documenting f-string prints its source.
    (
        "f",
        "def f():\n    return f'{ x = }'\n",
        "def f():\n    return f'{x=}'\n",
    ),
    (
        "f",
        "def f():\n    return f'{a+b=}'\n",
        "def f():\n    return f'{a + b=}'\n",
    ),
    (
        "f",
        "def f():\n    return f'{(a)=}'\n",
        "def f():\n    return f'{a=}'\n",
    ),
    // Dropping `,`: a lone trailing comma makes a one-item tuple or sequence pattern.
    (
        "f",
        "def f():\n    return x[a,]\n",
        "def f():\n    return x[a]\n",
    ),
    (
        "f",
        "def f():\n    return x[a:b,]\n",
        "def f():\n    return x[a:b]\n",
    ),
    (
        "f",
        "def f():\n    for a, in b:\n        pass\n",
        "def f():\n    for (a) in b:\n        pass\n",
    ),
    ("f", "def f():\n    a, = b\n", "def f():\n    (a) = b\n"),
    ("f", "def f():\n    (a,) = b\n", "def f():\n    (a) = b\n"),
    (
        "f",
        "def f():\n    match a,:\n        case _:\n            pass\n",
        "def f():\n    match a:\n        case _:\n            pass\n",
    ),
    (
        "f",
        "def f():\n    match x:\n        case (a,):\n            pass\n",
        "def f():\n    match x:\n        case (a):\n            pass\n",
    ),
    (
        "f",
        "def f():\n    match x:\n        case a,:\n            pass\n",
        "def f():\n    match x:\n        case a:\n            pass\n",
    ),
    (
        "f",
        "def f():\n    match x:\n        case a, if b:\n            pass\n",
        "def f():\n    match x:\n        case a if b:\n            pass\n",
    ),
    (
        "f",
        "def f(x: list[int,]):\n    pass\n",
        "def f(x: list[int]):\n    pass\n",
    ),
    (
        "f",
        "def f():\n    return g(x for x in y,)\n",
        "def f():\n    return g(x for x in y)\n",
    ),
    (
        "f",
        "def f():\n    return [x for x in a,]\n",
        "def f():\n    return [x for x in a]\n",
    ),
    // Dropping `(` and `)`, and aliasing `tuple`.
    (
        "f",
        "def f():\n    return [(a, b)]\n",
        "def f():\n    return [a, b]\n",
    ),
    (
        "f",
        "def f():\n    assert (a, b)\n",
        "def f():\n    assert a, b\n",
    ),
    (
        "f",
        "def f():\n    return lambda: (a, b)\n",
        "def f():\n    return lambda: a, b\n",
    ),
    ("f", "def f():\n    return ()\n", "def f():\n    return\n"),
    (
        "f",
        "def f():\n    return C()\n",
        "def f():\n    return C\n",
    ),
    (
        "f",
        "def f():\n    return g(a)(b)\n",
        "def f():\n    return g(a, b)\n",
    ),
    // Unwrapping keeps precedence, and keeps parentheses Python requires.
    (
        "f",
        "def f():\n    return (-a) ** b\n",
        "def f():\n    return -a ** b\n",
    ),
    (
        "f",
        "def f():\n    return (a + b) * c\n",
        "def f():\n    return a + b * c\n",
    ),
    (
        "f",
        "def f():\n    x = (y := 1)\n",
        "def f():\n    x = y := 1\n",
    ),
    (
        "f",
        "def f():\n    return g((*a))\n",
        "def f():\n    return g(*a)\n",
    ),
    (
        "f",
        "def f():\n    while (n := g()) > 0:\n        pass\n",
        "def f():\n    while n := g() > 0:\n        pass\n",
    ),
    // Dropping bare strings: only a lone string with no interpolation does nothing.
    (
        "f",
        "def f():\n    x = 'doc'\n    return 1\n",
        "def f():\n    return 1\n",
    ),
    (
        "f",
        "def f():\n    'a'.strip()\n    return 1\n",
        "def f():\n    return 1\n",
    ),
    (
        "f",
        "def f():\n    t'{log()}'\n    return 1\n",
        "def f():\n    return 1\n",
    ),
    // Leaf text: only the prefix and number letters lose their case.
    (
        "f",
        "def f():\n    return 'A'\n",
        "def f():\n    return 'a'\n",
    ),
    (
        "f",
        "def f():\n    return f'{X}'\n",
        "def f():\n    return f'{x}'\n",
    ),
    (
        "f",
        "def f():\n    return 0xA\n",
        "def f():\n    return 0xB\n",
    ),
    // Unwrapping a for loop's parenthesised target, found by the formatter test.
    (
        "f",
        "def f():\n    for (a,) in b:\n        pass\n",
        "def f():\n    for a in b:\n        pass\n",
    ),
    (
        "C",
        "class C:\n    (a): int = 1\n",
        "class C:\n    a: int = 1\n",
    ),
    // Dropping `;`, found by the formatter test.
    ("f", "def f():\n    a; b\n", "def f():\n    a, b\n"),
    (
        "f",
        "def f():\n    if x: a; b\n",
        "def f():\n    if x: a\n    b\n",
    ),
    // Fix round 1: `:` in an interpolation starts a format spec, so `{x:=1}` is the
    // spec `=1` and `{x:= 1}` the spec `= 1`, though both parse as a walrus.
    (
        "f",
        "def f():\n    return f'{x:=1}'\n",
        "def f():\n    return f'{x:= 1}'\n",
    ),
    (
        "f",
        "def f():\n    return f'{x:=1}'\n",
        "def f():\n    return f'{x :=1}'\n",
    ),
    // The `if` and `elif` unwraps: precedence is kept, and only the condition itself
    // is unwrapped (without the `parent` narrowing, `g((*a))` would become `g(*a)`).
    (
        "f",
        "def f():\n    if (n := g()) > 0:\n        pass\n",
        "def f():\n    if n := g() > 0:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    if g((*a)):\n        pass\n",
        "def f():\n    if g(*a):\n        pass\n",
    ),
    (
        "f",
        "def f():\n    if b:\n        pass\n    elif (n := g()) > 0:\n        pass\n",
        "def f():\n    if b:\n        pass\n    elif n := g() > 0:\n        pass\n",
    ),
    (
        "f",
        "def f():\n    if b:\n        pass\n    elif g((*a)):\n        pass\n",
        "def f():\n    if b:\n        pass\n    elif g(*a):\n        pass\n",
    ),
    ("f", "def f():\n    return a,\n", "def f():\n    return a\n"),
];

#[test]
fn equal_rows_have_equal_shape() {
    let mut failures = Vec::new();
    for (name, a, b) in EQUAL {
        let (ha, ta) = shape(name, a);
        let (hb, tb) = shape(name, b);
        if ha != hb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "EQUAL rows differ:\n{}",
        failures.join("\n")
    );
}

#[test]
fn different_rows_have_different_shape() {
    let mut failures = Vec::new();
    for (name, a, b) in DIFFERENT {
        let (ha, ta) = shape(name, a);
        let (hb, tb) = shape(name, b);
        if ha == hb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "DIFFERENT rows are equal:\n{}",
        failures.join("\n")
    );
}
