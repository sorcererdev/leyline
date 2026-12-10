//! Pinned hashes: one small fixed source file per language and every definition's
//! `(name, kind, shape, skeleton, tree, size)` written out in full.
//!
//! Hashes depend on `language.toml`, `tags.scm`, the grammar crate's version and the
//! generic walker, but only the hand-edited `normalization_version` invalidates stores.
//! This test ties the two: any change that moves a hash of these files fails here, and
//! the fix is to bump the version (so old stores are rebuilt) and update the list.

use sorcerer_leyline_lang::analyze;

type Pinned = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u32,
);
type Row = (String, String, String, String, String, u32);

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
        "1baaa39c54ac657754209a79af6e2a4cc7bab740452918996fb06fcf5a30b8b2",
        8,
    ),
    (
        "LIMIT",
        "constant",
        "9dd08388c23eda91d9280fbf3f65c442485dbdb1ed570482d6a4249da497e7a7",
        "7ec807d09562098798ce5b2b337c3b61c7143165114260dc7b90e032b8ad50ff",
        "3b838614caf41a00ab79edba2c69d20f5d2413eedf6c014c63e9560934b92463",
        3,
    ),
    (
        "GREETING",
        "constant",
        "1ec76e4e506d893ea568ee7abd1a5ace332e4c5deb8bdf75d8977cc3f11b57d2",
        "6e1ab28173a51b80832d6ddf9b7f8dfa00cf0e1a41153f429b669903d65f7542",
        "969874267babcee170dce2c580d298f3abd908c27c030d28f4a9bb52ec80716a",
        11,
    ),
    (
        "top",
        "function",
        "cb1659292e1149f417200b87f93e535e0506f4f190c2c0774b15983bc3de4e54",
        "62ceff34bb499b59ab94e675b4c774fbe7314b9f229c469020dc742df2693a04",
        "1164ed52d2eabbb0be640092d55217c1947a5fa547db7b02d38637047305d243",
        15,
    ),
    (
        "decorated",
        "function",
        "f0bf357f840e62c8d894e9ae181b8c7bf400e82dc3aee4a8eb1edd115aa5afc8",
        "4b9a42ca6ef94c5fba9e0150eab5a233533b71fbd3d13f5f6ae7a51e321cef51",
        "640ab760182e25210f5c1ec339f2b5657c09b9696d87bffba4be12215c670ce6",
        25,
    ),
    (
        "Shop",
        "class",
        "afe705d90a9e59966495226444de8d79f10866be1030ed0e17fb4dba1369312f",
        "468f0952a8fd594dd4b1fb8e916d3a0f68298406b59398c5d5c681b11b69b530",
        "49de689d535a7f0a186be10d3c334cb297944a7961295cb79a4079ec77095f2a",
        13,
    ),
    (
        "Shop.__init__",
        "function",
        "ca60e73a566ac191f1c1b5a0e7c2414c6cec4dba3c05185c2ecc748599031fe2",
        "63de98fdd3d55f390f7b8f45dd2069e8e2b9f2c46140b8c2cd9ddf3de3ab8d31",
        "23a7f32545e317e6e1d94b781c0e7dc8378ea30e8304a113d9266ee056c2de2d",
        10,
    ),
    (
        "Shop.label",
        "function",
        "8040e77d525c3b6c4894282fac073911c731abe40fe8867fcfe630e0cee37a1f",
        "a1e60285315ad15a6aada6cceefea57e1dba6adeb027d0490449bf783d06a0dc",
        "fbaba235e44f513ca317e6e315996ae8311773865b4f2db865c2c4255cb0dc86",
        14,
    ),
    (
        "Shop.Till",
        "class",
        "3272a093bd337f98e65b25bc4a6f22eef4118e65082533a54fe675d3da926aa7",
        "303d4929691e2aed4bf0546463bd5684918852028e4a89b39ebffcc169858a69",
        "cb1996f64b5770b6c25fca88e4c75c67989ef51e5f8bf08e57b583d09df8c2e1",
        4,
    ),
    (
        "Shop.Till.ring",
        "function",
        "ea1a4a9305ac254e6c477af28929206b874ab7eb44302e65edeb5aa9a862bf02",
        "13f6c98c3a7d0f898adb22939eefb96b6e58c8c7b147b3f96c16a475b304c356",
        "3fe318baa2cd363e225fb8aa4be7ba7f2d450c685d1786366a78fd818a021469",
        16,
    ),
    (
        "top#2",
        "function",
        "7b8a64c56def3125bffe8a096d3666bdbb5708160dd2cbe89c28564dd87c48d4",
        "d77abe7be7e7e68f0d6fd60aca446a1925308ef88c0444e3dd0873ed79cce292",
        "a91fbcae6af47358b2fa41e2c5ecfc9cd22746fb7f3bcf004138d6fa31fd36f4",
        5,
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
        "87f5aabd4fd6fb254eb3afb3ab308a3b91f6201c6dfbf24f75769fe5536a4b44",
        40,
    ),
    (
        "ring",
        "function",
        "b2f8ffae5b2a31012e1379af5aa9c81a713b58f7c2f37e5abf2f9ce6fb0fd1fb",
        "b300d0bdcaaf98cfb2d43723dbda3ffc33d8750670c2215e1f57a153d4ffbb5e",
        "6f366c53977bc0c4f9cea831d32e129dc4beebf82f557a8f7ddd899b385154a4",
        24,
    ),
    (
        "greeting",
        "function",
        "378e2280571297ee430fec136a8082d4d1927ec7c1f9c350c1bd50e61743b5a0",
        "862f730df7da6c2f86bad0901f1c419bf8bfe70e9311ee7bc411900afa4a0afe",
        "0b1e2583d21f3a2cb3077635c6aa84f5412ac2a779a074a2361c41ab083a159e",
        6,
    ),
    (
        "Till",
        "type",
        "04a332290eabbb6ed09b220a3e4ced06245ecbf8a813ab03b69d958f2f323594",
        "ffcc957acc84df38e679c2b548adf8ac9e0e43c87939c96deeba4e995d8c7081",
        "1e052bde9375b65fc1af9380d43794d006151a27c36e5a2971a7d311449ef042",
        17,
    ),
    (
        "Priced",
        "class",
        "713e5d86e0cdbd56535520af7e5c8fc56f56bdcbf085278931c64b106859c3ca",
        "a3d511f15ddfe749b592ed4b4f9dab69fc7b06bf83e4108031788674ed72bafe",
        "f18ae3161bd7e584d27445661eed2fdcf3c8fc843052c3871f933456403be0cf",
        4,
    ),
    (
        "Priced.price",
        "function",
        "8fc96ed4cb03ff99ca15df4ea1fc126a62fb9efc54bfa95dd56a45e02b4611f0",
        "abbcbaf3d4e227cf98c8e975ad802c639693754392ca08a83daefa266b9f3871",
        "491699065d1eef6eebd81b5733372c758306ec0f494868002bb307cda1c88c84",
        9,
    ),
    (
        "Priced Till",
        "instance",
        "84a7bb6c1cd1dfac4465fa83843f3c129ee0048de78869328d935a737b48cadf",
        "49356f66cb926cfd546be056f789f585c619b01790fa8c4e7dc958f5204ee987",
        "dd5d862a5ba8708c5972aa770008283f01aab1e1a929f7a31896fa3f7e757fe1",
        4,
    ),
    (
        "Priced Till.price",
        "function",
        "50ceff2179cef2cc66704ba7db603947eaadd7683af989c042c396e2f89df1fa",
        "ad55a32de05eaf88741e17490ed92eff2c962fd5ea454ff2fc670d2352040080",
        "f5be106b35a7a194a9d1b48bb0161d3851dc5ef067b91a3c1475fe52e1baf9e5",
        3,
    ),
    (
        "<+>",
        "function",
        "6c984b5850c1830470a03575328c2ceff119be808d60d38b802bea334bc76c4f",
        "116d37c753fe9f8b3ed1d869ae48b312067ec54133a0df3957c7bd66d6caae39",
        "55291b72f78a04f85741a6a8bafe7b0bb972c046b5a1d73c9191a05511e7a07a",
        14,
    ),
    (
        "plus",
        "function",
        "364844f971072fe42559bc41c44b38d13d8e2d0e0693254391a3edc944ab1d6f",
        "e34a344aefe7cda0dba1ba2748c02dca34b19994676748ceb2dada870dcdb810",
        "1822a980c659f5793d72b587a33050b9978bc7d6b6aa75743e9f26fe81184fd8",
        16,
    ),
    (
        "classify",
        "function",
        "e64edf441630eeebb0e030d76c167523ce8dd509a5774b7edc6b5f5e9554142f",
        "42c893f5183da05d044c52ecee6a1387b8d196d1584806e79c007fbaa8e9eaf0",
        "da8a19f76e712cefa6053b7e1b4bc3bec21bba5fbef1abeab815e1ebbd1fea8f",
        25,
    ),
];

const RUST: &str = r##"//! The till.
use std::fmt::{self, Display};

/// The most a sale can be.
pub const LIMIT: u32 = 10;

/// Ring up a sale.
pub fn ring(price: u32, qty: u32) -> u32 {
    price * qty // the sum
}

#[derive(Debug, Clone)]
pub struct Till {
    drawer: u32,
    label: &'static str,
}

impl Till {
    pub fn new(label: &'static str) -> Self {
        Till { drawer: 0, label }
    }
}

impl Display for Till {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.label, self.drawer)?;
        f.write_str(r#"tab\t "quoted""#)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rings() {
        assert_eq!(super::ring(2, 3), 0x6);
    }
}
"##;

const RUST_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "594897190c331bd257e991de66f47c6328dc31818264fe617662b6ad608d8297",
        "90bf84ec372ddc28fdd17d35a94ed3c5d9c5fc8fe17698fe4f3571de36581125",
        "97248ad493a0fd292365b69eea3b1dd1eb4fe6a2d5d8db83049e9d8fae0a8e1a",
        17,
    ),
    (
        "LIMIT",
        "constant",
        "e7b178909d14d5efc8804679ebd832f45a7cde28a11e4ddf0c89bec7dda46123",
        "0fffbb06d44a7735c6ece627dc587c84421711ba549310f409a8a2fb12a19ce4",
        "5ab3aa068093f8b564badb30513b4017fae0790be2f473b0922de8f7f5ba1f61",
        8,
    ),
    (
        "ring",
        "function",
        "0c953aa42beda661132a32e3d7e02814186351f32aac207df22da585d4912de1",
        "18be5777ee64df8830d44814b907adcda99bb9e099b5d0fc3e8f7acac8882a8e",
        "e6409ff941488cbe82dc637d9f863f08c54ae1c28068c1db67481d3be506ba71",
        19,
    ),
    (
        "Till",
        "struct",
        "e5b3518db49a2854a39000c3526f19723f07bb451ef2e145c2bf2bfbe0c67e79",
        "06b10c565de5f3f46d2eec6eaf136251fcec4f873769d5d3f2af2f4c57a7bb6f",
        "83c404f3da0925cf69111fa3dd47d492e4dcb7ad361c18570c230ce81ae0b272",
        25,
    ),
    (
        "impl Till",
        "impl",
        "3eefbfe34f73d7aff7d865b2f3e5b0d4f9897805f442ab9e63dcb76424b1edcf",
        "84152740362a7d4fc71683f0bff4b2b6e41f9d37edbc9c70312ac574515c4bef",
        "2c628a20ab7d4e1f09113d8955e098860fbdaa2f34100816e61a2dd370062be0",
        5,
    ),
    (
        "impl Till.new",
        "function",
        "bc2125f7cafa4889b7d1d50489074920e8ad209a3bc5eb8383eb0db63967bff3",
        "1b6918fd1d6c87fffe2eccfa8b7efad271d4ed8511cc886fe15fea2ac79a6634",
        "7808e00d4bde58f3089ebef1b352e51cca1d52be10c4fbff1c3ab78445ac7c81",
        23,
    ),
    (
        "impl Display for Till",
        "impl",
        "22e21613c0191a0a85ff1161e05a6ad2d8c51c5f1f300a5adfa5ed6e04201dfe",
        "797270314b7b8beba626bee761d75cb2c546eeba7d068409466da906458ce3c3",
        "84e8e9035cc50a7f284a2086cb0e32677fcdd124c666d895e4616d87e285218c",
        7,
    ),
    (
        "impl Display for Till.fmt",
        "function",
        "129810c42a7696bed424a472087ea8231ca2a77763a628d7803c7c6b03d77625",
        "48cb09c7877db4aa6a283c8130563eb2b138fb3713f9529f3e3b96c0da8875bc",
        "663ea38be0fc6f2e1ec2a6545260d215052e71bd7f9d21423965968841ba7c37",
        49,
    ),
    (
        "tests",
        "module",
        "dcebf08be4b44a67d4707a3ba0b342212fa47eb0392771b653ba7d5fcfc87fbe",
        "fdfd9c219e6e4321c026ca1931bc50c5bdf89380652a4c85eef70520c5845b07",
        "c247468f553fc7923ed97582662a8b7d6f5bcb42adeb10ecc25b5a3db2b02f93",
        12,
    ),
    (
        "tests.rings",
        "function",
        "4fc7eed74b8cad26d4851ab3072be1000de345e854c4631d192a0df1b8d17028",
        "55d62bc2487af9e964623c2af408bba81726417aaba15c1edcc3fb2f3b8cb7ef",
        "b726bee121eac27e2e11ba97f6f292d422ab98ecab5811f02942b625b17553d2",
        25,
    ),
];

fn check(language: &str, version: u32, source: &str, pinned: &[Pinned]) {
    let lang = sorcerer_leyline_lang::by_name(language).unwrap();
    assert_eq!(
        lang.config.normalization_version, version,
        "this list was written for normalization_version {version} of {language}"
    );
    let defs = analyze(lang, source.as_bytes()).defs;
    assert!(
        defs.iter().all(|d| !d.partial),
        "the {language} fixture must parse without errors"
    );
    let actual: Vec<Row> = defs
        .into_iter()
        .map(|d| {
            (
                d.name,
                d.kind,
                d.shape.to_hex(),
                d.skeleton.to_hex(),
                d.tree.to_hex(),
                d.size,
            )
        })
        .collect();
    let expected: Vec<Row> = pinned
        .iter()
        .map(|&(n, k, s, t, r, z)| (n.into(), k.into(), s.into(), t.into(), r.into(), z))
        .collect();
    if actual != expected {
        let listing: String = actual
            .iter()
            .map(|(n, k, s, t, r, z)| {
                format!(
                    "    (\n        {n:?},\n        {k:?},\n        {s:?},\n        {t:?},\n        {r:?},\n        {z},\n    ),\n"
                )
            })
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

#[test]
fn rust_hashes_are_pinned() {
    check("rust", 1, RUST, RUST_PINNED);
}
