//! Haskell's normalisation rules: formatting differences hash the same, real changes
//! do not. Each row is a definition name and source, then another name and source.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, Ready, analyze, normalized_text};

fn hs() -> &'static Ready {
    testing::ready("haskell")
}

/// The `shape` of definition `name` in `src`, and its normalised text.
fn shape(name: &str, src: &str) -> (Hash, String) {
    let file = analyze(hs(), src.as_bytes());
    let i = file
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let text = normalized_text(hs(), src.as_bytes(), i, Idents::Keep).unwrap();
    (file.defs[i].shape, text)
}

// (name in the first source, first source, name in the second source, second source)
const EQUAL: &[(&str, &str, &str, &str)] = &[
    // renaming a function renames its signature and every equation
    (
        "ring",
        "ring :: Int -> Int\nring 0 = 0\nring n = n + 1\n",
        "charge",
        "charge :: Int -> Int\ncharge 0 = 0\ncharge n = n + 1\n",
    ),
    (
        "<+>",
        "(<+>) :: Int -> Int -> Int\na <+> b = a + b\n",
        "<->",
        "(<->) :: Int -> Int -> Int\na <-> b = a + b\n",
    ),
    (
        "f",
        "-- | Old.\nf :: Int\nf = 1\n",
        "f",
        "-- | New.\nf :: Int\nf = 1 -- one\n",
    ),
    (
        "f",
        "f x = g x\n  where\n    g y = y\n",
        "f",
        "f x = g x\n    where\n        g y = y\n",
    ),
    // An equation written with a backtick operator is part of the function.
    (
        "plus",
        "plus :: Int -> Int -> Int\na `plus` b = a + b\n",
        "add",
        "add :: Int -> Int -> Int\na `add` b = a + b\n",
    ),
    // Explicit braces and semicolons are layout: the tree already holds the blocks.
    (
        "f",
        "f n = do { putStr \"a\"; print n }\n",
        "f",
        "f n = do\n  putStr \"a\"\n  print n\n",
    ),
    (
        "f",
        "f n = do { putStr \"a\"; print n }\n",
        "f",
        "f n = do putStr \"a\"; print n\n",
    ),
    (
        "f",
        "f x = case x of { Just y -> y ; Nothing -> 0 }\n",
        "f",
        "f x = case x of\n  Just y -> y\n  Nothing -> 0\n",
    ),
    (
        "f",
        "f = let { a = 1; b = 2 } in a + b\n",
        "f",
        "f =\n  let a = 1\n      b = 2\n   in a + b\n",
    ),
    // Parentheses around a context's constraint, or its type, group nothing.
    (
        "f",
        "f :: Eq a => a -> Bool\nf _ = True\n",
        "f",
        "f :: (Eq a) => a -> Bool\nf _ = True\n",
    ),
    (
        "f",
        "f :: Eq a => (a -> a)\nf = id\n",
        "f",
        "f :: Eq a => a -> a\nf = id\n",
    ),
    (
        "Show (Box a)",
        "instance Show a => Show (Box a) where\n  show _ = \"\"\n",
        "Show (Box a)",
        "instance (Show a) => Show (Box a) where\n  show _ = \"\"\n",
    ),
    // A derived class in parentheses.
    (
        "T",
        "data T = T deriving Show\n",
        "T",
        "data T = T\n  deriving (Show)\n",
    ),
    // The order of imports, and of the names an import lists, does nothing.
    (
        "",
        "import B\nimport qualified A as Q\nimport A (f)\n",
        "",
        "import A (f)\nimport qualified A as Q\nimport B\n",
    ),
    (
        "",
        "import A (b, a, (<+>))\nimport C hiding (y, x)\n",
        "",
        "import A\n  ( (<+>),\n    a,\n    b,\n  )\nimport C hiding (x, y)\n",
    ),
    (
        "",
        "import A (T (b, a), U(..))\n",
        "",
        "import A (T (a, b), U (..))\n",
    ),
    // A trailing comma in an import or export list.
    (
        "",
        "module M (a, b) where\nimport A (c, d)\n",
        "",
        "module M\n  ( a,\n    b,\n  )\nwhere\n\nimport A\n  ( c,\n    d,\n  )\n",
    ),
    // `where` before an empty class, instance or data body.
    ("C", "class C a where\n", "C", "class C a\n"),
    (
        "Show T",
        "instance Show T where\n",
        "Show T",
        "instance Show T\n",
    ),
    ("G", "data G where\n", "G", "data G\n"),
    // Spacing around `*` is layout.
    ("f", "f a b = a * b\n", "f", "f a b = a*b\n"),
    ("f", "f = ( * )\n", "f", "f = (*)\n"),
    // A pragma's name is the function's own name: renaming renames it too.
    (
        "f",
        "f :: Int\n{-# INLINE f #-}\nf = 1\n",
        "g",
        "g :: Int\n{-# INLINE g #-}\ng = 1\n",
    ),
    // A pragma naming a function is part of the function, wherever beside it it sits:
    // the module holds one hole for it either way.
    (
        "",
        "{-# INLINE f #-}\nf :: Int\nf = 1\ng = 2\n",
        "",
        "f :: Int\n{-# INLINE f #-}\nf = 1\ng = 2\n",
    ),
];

const DIFFERENT: &[(&str, &str, &str, &str)] = &[
    // Each spelling of a pragma naming a function is in the function's hash.
    (
        "f",
        "f :: Int\n{-# INLINE CONLIKE [1] f #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# inline f #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# INLINEABLE f #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# NOTINLINE f #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# INLINE f#-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# SPECIALIZE f:: Int #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    (
        "f#",
        "f# :: Int\n{-# INLINE f# #-}\nf# = 1\n",
        "f#",
        "f# :: Int\nf# = 1\n",
    ),
    (
        "f#",
        "f# :: Int\n{-# INLINE f##-}\nf# = 1\n",
        "f#",
        "f# :: Int\nf# = 1\n",
    ),
    (
        "f",
        "f :: Int -> Int\n{-# SPECIALIZE f :: Int -> Int #-}\nf = id\n",
        "f",
        "f :: Int -> Int\n{-# SPECIALIZE f :: Integer -> Integer #-}\nf = id\n",
    ),
    (
        "f",
        "f :: Int\n{-# INLINE f #-}\nf = 1\n",
        "f",
        "f :: Int\n{-# NOINLINE f #-}\nf = 1\n",
    ),
    (
        "f",
        "f :: Int\n{-# INLINE f #-}\nf = 1\n",
        "f",
        "f :: Int\nf = 1\n",
    ),
    ("f", "f a b = a * b\n", "f", "f a b = a + b\n"),
    // `*` and operators starting with `#` are operator nodes with a child token; each is
    // written with it, so they differ from each other and from other operators.
    ("f", "f a b = a * b\n", "f", "f a b = a ** b\n"),
    ("f", "f a b = a * b\n", "f", "f a b = a # b\n"),
    ("f", "f a b = a # b\n", "f", "f a b = a ## b\n"),
    ("f", "f = (*)\n", "f", "f = (#)\n"),
    ("f", "f a b = a * b\n", "f", "f a b = b * a\n"),
    (
        "f",
        "f x = g x\n  where\n    g y = y\n",
        "f",
        "f x = g x\n  where\n    g y = y + 1\n",
    ),
    (
        "f",
        "f :: Int -> Int\nf x = x\n",
        "f",
        "f :: Integer -> Integer\nf x = x\n",
    ),
    (
        "f",
        "f (Just x) = x\nf Nothing = 0\n",
        "f",
        "f Nothing = 0\nf (Just x) = x\n",
    ),
    ("T", "data T = A | B\n", "T", "data T = A | C\n"),
    // A backtick equation's body is part of the function.
    (
        "plus",
        "plus :: Int -> Int -> Int\na `plus` b = a + b\n",
        "plus",
        "plus :: Int -> Int -> Int\na `plus` b = a - b\n",
    ),
    // Export order is kept: only an import's `T (a, b)` list is sorted.
    ("", "module M (b, a) where\n", "", "module M (a, b) where\n"),
    // Dropping braces and semicolons: the statements and alternatives stay apart,
    // in order, and a record keeps its kind.
    ("f", "f = do { a; b }\n", "f", "f = do { a b }\n"),
    (
        "f",
        "f x = case x of { A -> b; _ -> c }\n",
        "f",
        "f x = case x of { _ -> c; A -> b }\n",
    ),
    ("f", "f = R {}\n", "f", "f = R\n"),
    ("f", "f (R {}) = 1\n", "f", "f R = 1\n"),
    // Unwrapping a context's parentheses: those deeper in its type are kept.
    (
        "f",
        "f :: Eq a => (a -> a) -> a\nf = undefined\n",
        "f",
        "f :: Eq a => a -> a -> a\nf = undefined\n",
    ),
    (
        "f",
        "f :: (Eq a, Show a) => a\nf = undefined\n",
        "f",
        "f :: (Eq a) => a\nf = undefined\n",
    ),
    // Unwrapping a derived class: the deriving strategy is kept.
    (
        "T",
        "newtype T = T Int deriving newtype (Num)\n",
        "T",
        "newtype T = T Int deriving (Num)\n",
    ),
    // Sorting imports: names do not move between imports, `hiding` is kept, and a
    // CPP directive ends a run.
    (
        "",
        "import A (a)\nimport B (b)\n",
        "",
        "import A (b)\nimport B (a)\n",
    ),
    ("", "import A (b)\n", "", "import A hiding (b)\n"),
    (
        "",
        "import A\n#if X\nimport B\n#endif\n",
        "",
        "import B\n#if X\nimport A\n#endif\n",
    ),
    (
        "",
        "import A (T (a))\nimport B (b)\n",
        "",
        "import A (T, a)\nimport B (b)\n",
    ),
    // Commas are dropped only in import and export lists: tuple sections differ.
    ("f", "f = (, a)\n", "f", "f = (a ,)\n"),
    ("f", "f = (, a, )\n", "f", "f = (a, , )\n"),
    // `where` is dropped only in a class, instance or data declaration: an empty
    // closed type family is not an open one.
    ("", "type family F a where\n", "", "type family F a\n"),
    // Braces that are not layout: an inferred type variable.
    (
        "f",
        "f :: forall {a} b. a -> b\nf = undefined\n",
        "f",
        "f :: forall a b. a -> b\nf = undefined\n",
    ),
    // Traps no rule may merge.
    ("f", "f = (+ 1)\n", "f", "f = (1 +)\n"),
    ("f", "f = (- 1)\n", "f", "f = subtract 1\n"),
    ("f", "f = g (-1)\n", "f", "f = g - 1\n"),
    ("f", "f = (+)\n", "f", "f = (+ 0)\n"),
    ("f", "f = a `g` b\n", "f", "f = g b a\n"),
    ("f", "f = g . h\n", "f", "f = g $ h\n"),
    ("f", "f = \"a\\\\n\"\n", "f", "f = \"a\\n\"\n"),
    ("f", "f = \"a\\\n  \\b\"\n", "f", "f = \"a b\"\n"),
    ("f", "f = 'a'\n", "f", "f = \"a\"\n"),
    (
        "f",
        "f = let y = g in y\n",
        "f",
        "f = y\n  where\n    y = g\n",
    ),
    (
        "f",
        "f x\n  | a = 1\n  | b = 2\n",
        "f",
        "f x\n  | b = 2\n  | a = 1\n",
    ),
    (
        "T",
        "data T = T { a :: Int, b :: Bool }\n",
        "T",
        "data T = T { b :: Bool, a :: Int }\n",
    ),
    (
        "f",
        "f = g\n  where\n    {-# NOINLINE g #-}\n    g = 1\n",
        "f",
        "f = g\n  where\n    g = 1\n",
    ),
    (
        "",
        "{-# LANGUAGE Strict #-}\nmodule M where\n",
        "",
        "module M where\n",
    ),
    (
        "f",
        "f x = case x of\n#if A\n  1 -> 2\n#endif\n  _ -> 3\n",
        "f",
        "f x = case x of\n  1 -> 2\n  _ -> 3\n",
    ),
    ("f", "f = do\n  a\n  b\n", "f", "f = do\n  a\n   b\n"),
];

#[test]
fn equal_rows_have_equal_shape() {
    let mut failures = Vec::new();
    for (na, a, nb, b) in EQUAL {
        let (ha, ta) = shape(na, a);
        let (hb, tb) = shape(nb, b);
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
    for (na, a, nb, b) in DIFFERENT {
        let (ha, ta) = shape(na, a);
        let (hb, tb) = shape(nb, b);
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

#[test]
fn an_operator_with_a_child_token_is_written_whole() {
    let (_, t) = shape("f", "f a b = a * b # c\n");
    assert!(t.contains(r#"(operator "*")"#), "{t}");
    assert!(t.contains(r##"(operator "#")"##), "{t}");
    let opens = t.matches('(').count() - t.matches("\"(\"").count();
    let closes = t.matches(')').count() - t.matches("\")\"").count();
    assert_eq!(opens, closes, "unbalanced: {t}");
}
