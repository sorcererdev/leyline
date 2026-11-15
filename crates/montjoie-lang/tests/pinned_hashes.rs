//! Pinned hashes: one small fixed source file per language and every definition's
//! `(name, kind, shape, skeleton)` written out in full.
//!
//! Hashes depend on `language.toml`, `tags.scm`, the grammar crate's version and the
//! generic walker, but only the hand-edited `normalization_version` invalidates stores.
//! This test ties the two: any change that moves a hash of these files fails here, and
//! the fix is to bump the version (so old stores are rebuilt) and update the list.

use montjoie_lang::analyze;

type Pinned = (&'static str, &'static str, &'static str, &'static str);

const PYTHON: &str = r#""""A module docstring."""
import os

# Limits.
LIMIT = 10
GREETING = 'tab\there "quoted" \x41 \N{BULLET}\n'

def top(a, b=2, *args, **kw):
    """Add things."""
    return a + b  # trailing comment

@staticmethod
@cache(size=3)
def decorated(x):
    return f"{x!r:>{LIMIT}} and {x = }"

class Shop(Base, metaclass=Meta):
    rate = 2

    def __init__(self, name):
        self.name = name

    @property
    def label(self):
        return rb'raw\d' + b"\xff"

    class Till:
        def ring(self, *, amount):
            return [a for (a) in amount if a]

def top(a):
    pass
"#;

const PYTHON_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "5a4dd2e76342c728812f087e77d5cadc0cfe6e1aef9f409fe705ca6b8eeb93b7",
        "521cc21fc459b4603979c6aceb540aa9caadbb076fafcbfa906d32f2ecfa7864",
    ),
    (
        "LIMIT",
        "constant",
        "9dd08388c23eda91d9280fbf3f65c442485dbdb1ed570482d6a4249da497e7a7",
        "7ec807d09562098798ce5b2b337c3b61c7143165114260dc7b90e032b8ad50ff",
    ),
    (
        "GREETING",
        "constant",
        "1ec76e4e506d893ea568ee7abd1a5ace332e4c5deb8bdf75d8977cc3f11b57d2",
        "6e1ab28173a51b80832d6ddf9b7f8dfa00cf0e1a41153f429b669903d65f7542",
    ),
    (
        "top",
        "function",
        "cb1659292e1149f417200b87f93e535e0506f4f190c2c0774b15983bc3de4e54",
        "62ceff34bb499b59ab94e675b4c774fbe7314b9f229c469020dc742df2693a04",
    ),
    (
        "decorated",
        "function",
        "f0bf357f840e62c8d894e9ae181b8c7bf400e82dc3aee4a8eb1edd115aa5afc8",
        "4b9a42ca6ef94c5fba9e0150eab5a233533b71fbd3d13f5f6ae7a51e321cef51",
    ),
    (
        "Shop",
        "class",
        "afe705d90a9e59966495226444de8d79f10866be1030ed0e17fb4dba1369312f",
        "468f0952a8fd594dd4b1fb8e916d3a0f68298406b59398c5d5c681b11b69b530",
    ),
    (
        "Shop.__init__",
        "function",
        "ca60e73a566ac191f1c1b5a0e7c2414c6cec4dba3c05185c2ecc748599031fe2",
        "63de98fdd3d55f390f7b8f45dd2069e8e2b9f2c46140b8c2cd9ddf3de3ab8d31",
    ),
    (
        "Shop.label",
        "function",
        "8040e77d525c3b6c4894282fac073911c731abe40fe8867fcfe630e0cee37a1f",
        "a1e60285315ad15a6aada6cceefea57e1dba6adeb027d0490449bf783d06a0dc",
    ),
    (
        "Shop.Till",
        "class",
        "3272a093bd337f98e65b25bc4a6f22eef4118e65082533a54fe675d3da926aa7",
        "303d4929691e2aed4bf0546463bd5684918852028e4a89b39ebffcc169858a69",
    ),
    (
        "Shop.Till.ring",
        "function",
        "ea1a4a9305ac254e6c477af28929206b874ab7eb44302e65edeb5aa9a862bf02",
        "13f6c98c3a7d0f898adb22939eefb96b6e58c8c7b147b3f96c16a475b304c356",
    ),
    (
        "top#2",
        "function",
        "7b8a64c56def3125bffe8a096d3666bdbb5708160dd2cbe89c28564dd87c48d4",
        "d77abe7be7e7e68f0d6fd60aca446a1925308ef88c0444e3dd0873ed79cce292",
    ),
];

const HASKELL: &str = r#"{-# LANGUAGE LambdaCase #-}
module Shop.Till (ring, Till (..), Priced (..)) where

import Data.List (sort, nub)
import qualified Data.Map as M

-- | Ring up a sale.
ring :: Int -> Int -> Int
{-# INLINE ring #-}
ring 0 _ = 0
ring price qty = total
  where
    total = price * qty -- the sum

greeting :: String
greeting = "tab\there \"quoted\" \x41 \955\n"

data Till = Till { drawer :: Int, label :: Char }
  deriving (Show, Eq)

class Priced a where
  price :: a -> Int
  price _ = 0

instance Priced Till where
  price = drawer

(<+>) :: Int -> Int -> Int
a <+> b = a + b

plus :: Int -> Int -> Int
a `plus` b = a + b

classify :: Maybe Int -> String
classify = \case
  Nothing -> "none"
  Just n | n > 0 -> "positive"
         | otherwise -> "other"
"#;

const HASKELL_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "035589e56db18875766ef4f60212cb8066cbfe2920533c13a4c8695d7df85c0a",
        "bfa681be971f89b68853cb31ce65d9f03359d66c6de368b39c9dc9584da3a9da",
    ),
    (
        "ring",
        "function",
        "d853ecc78505b844f02a71b06689dc2394c1a9e7b41f3dc78d083468090a5efe",
        "b296f1f8761a931a8a783f291c502ba1318624466a0d37f32ecfd036f8b6a81a",
    ),
    (
        "greeting",
        "function",
        "378e2280571297ee430fec136a8082d4d1927ec7c1f9c350c1bd50e61743b5a0",
        "862f730df7da6c2f86bad0901f1c419bf8bfe70e9311ee7bc411900afa4a0afe",
    ),
    (
        "Till",
        "type",
        "04a332290eabbb6ed09b220a3e4ced06245ecbf8a813ab03b69d958f2f323594",
        "ffcc957acc84df38e679c2b548adf8ac9e0e43c87939c96deeba4e995d8c7081",
    ),
    (
        "Priced",
        "class",
        "713e5d86e0cdbd56535520af7e5c8fc56f56bdcbf085278931c64b106859c3ca",
        "a3d511f15ddfe749b592ed4b4f9dab69fc7b06bf83e4108031788674ed72bafe",
    ),
    (
        "Priced.price",
        "function",
        "8fc96ed4cb03ff99ca15df4ea1fc126a62fb9efc54bfa95dd56a45e02b4611f0",
        "abbcbaf3d4e227cf98c8e975ad802c639693754392ca08a83daefa266b9f3871",
    ),
    (
        "Priced Till",
        "instance",
        "84a7bb6c1cd1dfac4465fa83843f3c129ee0048de78869328d935a737b48cadf",
        "49356f66cb926cfd546be056f789f585c619b01790fa8c4e7dc958f5204ee987",
    ),
    (
        "Priced Till.price",
        "function",
        "50ceff2179cef2cc66704ba7db603947eaadd7683af989c042c396e2f89df1fa",
        "ad55a32de05eaf88741e17490ed92eff2c962fd5ea454ff2fc670d2352040080",
    ),
    (
        "<+>",
        "function",
        "6c984b5850c1830470a03575328c2ceff119be808d60d38b802bea334bc76c4f",
        "116d37c753fe9f8b3ed1d869ae48b312067ec54133a0df3957c7bd66d6caae39",
    ),
    (
        "plus",
        "function",
        "364844f971072fe42559bc41c44b38d13d8e2d0e0693254391a3edc944ab1d6f",
        "e34a344aefe7cda0dba1ba2748c02dca34b19994676748ceb2dada870dcdb810",
    ),
    (
        "classify",
        "function",
        "e64edf441630eeebb0e030d76c167523ce8dd509a5774b7edc6b5f5e9554142f",
        "42c893f5183da05d044c52ecee6a1387b8d196d1584806e79c007fbaa8e9eaf0",
    ),
];

fn check(language: &str, version: u32, source: &str, pinned: &[Pinned]) {
    let lang = montjoie_lang::by_name(language).unwrap();
    assert_eq!(
        lang.config.normalization_version, version,
        "this list was written for normalization_version {version} of {language}"
    );
    let defs = analyze(lang, source.as_bytes()).defs;
    assert!(
        defs.iter().all(|d| !d.partial),
        "the {language} fixture must parse without errors"
    );
    let actual: Vec<(String, String, String, String)> = defs
        .into_iter()
        .map(|d| (d.name, d.kind, d.shape.to_hex(), d.skeleton.to_hex()))
        .collect();
    let expected: Vec<(String, String, String, String)> = pinned
        .iter()
        .map(|&(n, k, s, t)| (n.into(), k.into(), s.into(), t.into()))
        .collect();
    if actual != expected {
        let listing: String = actual
            .iter()
            .map(|(n, k, s, t)| format!("    (\n        {n:?},\n        {k:?},\n        {s:?},\n        {t:?},\n    ),\n"))
            .collect();
        panic!(
            "hashes changed: if this is intended, bump `normalization_version` in \
             languages/{language}/language.toml and update this list\n\
             actual:\n{listing}"
        );
    }
}

#[test]
fn python_hashes_are_pinned() {
    check("python", 1, PYTHON, PYTHON_PINNED);
}

#[test]
fn haskell_hashes_are_pinned() {
    check("haskell", 3, HASKELL, HASKELL_PINNED);
}
