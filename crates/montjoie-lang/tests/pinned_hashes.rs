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
        "be383f1df8f4ae08388177c9120c59267db68b4e1db24573f90c49ce20cac2b1",
        "cc268cad2c5c4cd58176d90c29c354f52858de8354bc11d589577df72a4fa2a4",
    ),
    (
        "ring",
        "function",
        "bf2b5a826d2a51daf2fa61972f945a056926a4f34524b4608de1920963421999",
        "4d8e5b532212a4396d3fd69e4889db48801b7b7d235739fa3ae4d06ebb8ac1e0",
    ),
    (
        "greeting",
        "function",
        "da182c1758d5a0de73ae87d4f2cde730319913f2cd177d28a5d79eb05720153f",
        "f56b91ba7289e4b0e02fba9a996f5dbf8f8f82107820e5b8979ce4afdb74859d",
    ),
    (
        "Till",
        "type",
        "466c70afc320994a3697331689357db6bae3acacec2266dd2119402861ceed8a",
        "3a4c1671f9860783785ef8ad5a85a1e3a3047bc7558d9531b8198915269f3512",
    ),
    (
        "Priced",
        "class",
        "57d671557c4a1777b39e71414b54a565c84e3620a0ce94959c5248b730f41d2f",
        "a205aa5ea2adc079719c432212fe2f5302cd19a7d16f64e23138b41fc0123085",
    ),
    (
        "Priced.price",
        "function",
        "6bfefcef6814b6b0bc9ec5c634a1b5d22881fa3b3697403588e2aa7d8cb496d4",
        "c1a53e5e1c970a36a50937050f6cd130519e9bf687f53c0122ae15975a7ccc34",
    ),
    (
        "Priced Till",
        "instance",
        "7a1354f1bea2dc2ac69ea2d98060a856544942ea3dee3bd95e9640a42f8bd0b0",
        "1761581c0b66dae0feb00b2e68f464e29346c761dff55d00b7bb9572d65c2a30",
    ),
    (
        "Priced Till.price",
        "function",
        "bb58414f0a3c4ef411294dbcc30cacd8ae1a4569ebe82bd75b83a3d9478d79c6",
        "9a4969daf9c6ef3bc197907f361ae8f2af04a9c92da2540fd5d2f415a340a854",
    ),
    (
        "<+>",
        "function",
        "45786ef04cd8cf190318038506599c58638d3e34645eddc829d57e152e665aac",
        "9d67236807f2e054fdc02c7c0838fb85d0f01dd00596c299898790820fea9e48",
    ),
    (
        "plus",
        "function",
        "d1752f06c2552eba6efddb177ee60947e4e747672040cd95446dc29679207dad",
        "ae1b66c967aa533443279c40d208f03ab715537450f4325c2edf0ee60a68e9e4",
    ),
    (
        "classify",
        "function",
        "13e3e4e0e8f951caa7f03d3f7e3bd65eaa863b837f4270dc079ffe1482e7df9e",
        "03a67d16f43ae75a8b8d9890de31dbb2891a722cd6768f55fc95dcb7af22a3df",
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
    check("haskell", 2, HASKELL, HASKELL_PINNED);
}
