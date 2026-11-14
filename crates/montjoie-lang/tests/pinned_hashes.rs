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
        "883bfb8d76d7609eb84c7fe5179758ff00cadb88c14c6ddda8acef56b276fbdc",
        "4411c70f00f68c3afe5e64d2fbc07c5de74195f55982567f504a44bb039f83b2",
    ),
    (
        "ring",
        "function",
        "67048185261de27c2aab20f7af7fdf12547283f0f0696eb0209b7ed329750d7b",
        "007fdda785cce4e4188fb1863fa4566f2061f6e27c3d95cc8e9de7b78676204a",
    ),
    (
        "greeting",
        "function",
        "4c7c6dff760107562d6d3704fff95c399d87eacb5b0e1f3acef0a1bbf9ab8249",
        "5191246fea8c83eea984f41256b43c5976c9cc94d3d2cdb4a190eaf6a0918535",
    ),
    (
        "Till",
        "type",
        "c268f0a5b4618a9a8103190e7384e117a7d4df80d9e8aa60e5e31e9d07df7a9e",
        "4e0ebfbdcf946a1c59196e5dfae59c1976290815ebdd045826cccf06da9241d6",
    ),
    (
        "Priced",
        "class",
        "3d7d42030f49e9ceac0dcd8cf47867beb29173effde1ed5d715fa08786734313",
        "b69ae90497af512709396ff78a260ee04ae7872f21c576138bde61ac90e83f23",
    ),
    (
        "Priced.price",
        "function",
        "6afe458c7e1baf7574e8813f9781f011f43c62d5048c2521fe3ccf7edad3abd5",
        "78fdccc49e175623ea52e4b19665ef7179458f11af1400063381a162c71a3aaa",
    ),
    (
        "Priced Till",
        "instance",
        "6ed8ee3255a5ef14e939c749cb3a672e548bef2afc8e9d1114d858a4b9930ad6",
        "d04afa23b0af17b614489a8e045c305e2658877c464d7b376fd6f3efe7645ae9",
    ),
    (
        "Priced Till.price",
        "function",
        "a7a857078b63e3a166c788a8cd7735cca42d478acdc87317e926c407b6fa5032",
        "9423eb353007533a823b8429016d574102ab5bea6062c2aae96385014d520356",
    ),
    (
        "<+>",
        "function",
        "d93ec398cc5f2dcf1af2865ac08a008734cafdd88138278610d56e46f7f25d98",
        "727b006131f7d243c72ccf104ab2effa85cea58726c44d41ba4436a80a716e35",
    ),
    (
        "plus",
        "function",
        "bb8541e82de71098d43dafc911d25aa07d5a20ac6b09729a9d5839d451a337aa",
        "4b21b68cf9bf0206ed7cb7d6e9b0818881795071585a3b78f5f9ec9f2e8c000b",
    ),
    (
        "classify",
        "function",
        "39f710752d27cfe259d8afe64f213b06e4195e3a5d1124da499222ce575109a1",
        "669b53e6bea5c06015973830e3f681a5c661518b3cc12dafeb579b1704153baa",
    ),
];

fn check(language: &str, source: &str, pinned: &[Pinned]) {
    let lang = montjoie_lang::by_name(language).unwrap();
    assert_eq!(
        lang.config.normalization_version, 1,
        "this list was written for normalization_version 1 of {language}"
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
    check("python", PYTHON, PYTHON_PINNED);
}

#[test]
fn haskell_hashes_are_pinned() {
    check("haskell", HASKELL, HASKELL_PINNED);
}
