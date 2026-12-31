//! Pinned hashes: one small fixed source file per language and every definition's
//! `(name, kind, shape, skeleton, tree, size)` written out in full.
//!
//! Hashes depend on `language.toml`, `tags.scm`, the grammar crate's version and the
//! generic walker, but only the hand-edited `normalization_version` invalidates stores.
//! This test ties the two: any change that moves a hash of these files fails here, and
//! the fix is to bump the version (so old stores are rebuilt) and update the list.

use sorcerer_leyline_lang::adapters::testing;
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

const TYPESCRIPT: &str = r#"// The till.
import { cents } from "./money";

/** What a refund owes. */
export interface Refund {
  id: string;
  amount: number;
}

export type Status = "open" | "closed";

export enum Kind {
  Card,
  Cash,
}

const LIMIT = 10;

export function total(a: number): number;
export function total(a: number, b = 2): number {
  return a + b; // trailing comment
}

export const describe = async ({ id }: Refund) => `refund ${id}: ${cents(LIMIT)}`;

export default class Till {
  open = false;

  @logged()
  ring(amount: number): void {
    this.open = amount > 0 && /x+/g.test(String(amount));
  }

  static get rate() {
    return 0.5;
  }
}

namespace Ledger {
  export const opened = 1;
}
"#;

const TYPESCRIPT_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "9ba818a8fd316b17413a64841031703ba93d544a8d8faf4ead9cb8e1e54ee540",
        "d253b7c4abf9a43e2f8c706a1cd2611cedfe0684d2c03392dad2063cb5414d5d",
        "1dd040afa5dbc3ac99ea6001303d2af9e12e367bb73f914b75b0095bc7b9c32d",
        17,
    ),
    (
        "Refund",
        "interface",
        "b52c6a49585a203834d4d4b742edb0721e0f825bea3ad5ec45570efb9ce9a181",
        "f00002bef6cf1fb9ee9c264e7c3fdb01f4de266ba95611c953b5afdf1bb664d7",
        "07a028815a5b2eb8108981fc6a31fb0fd2ee9e770a5c1783c9511a0a12694f91",
        13,
    ),
    (
        "Status",
        "type",
        "77148afa92a8db169b96911027c17d2722a0beb3af3a74c279354d8e4f9648e4",
        "0e43f226845bfc3a70cd150c996497e2182195ec38cf38839811162583607c2b",
        "814c0ef0c0b04c37caccf2b4b7d75ec67a6d9d45e396d330141ff47a0f3e43b0",
        12,
    ),
    (
        "Kind",
        "enum",
        "dedfda96b8e3f4aa5c1c656911aa11b94ce5386afb374486a0145c8e829d434c",
        "935353a200f605ac119bd335cae98d731af48a01963406450504f012b05f76fb",
        "eed8f87d3840b040710f4676eaf88d3e2020c57acca2c1d8eb250dda4dad6235",
        9,
    ),
    (
        "LIMIT",
        "variable",
        "ef7b76c0a2f58ca62a900ede140b4b973588ed783956e53b561bfd2fb5bcb70d",
        "6f16115250f6f01813c545015f1686895c5dca22b6a99f8af37468e7ad8e740e",
        "6f2a9b989b7a9ffaab67b222539125c688846b9a98aa8c559f22b73e1a8b5e93",
        5,
    ),
    (
        "total",
        "function",
        "23e298ffc1ef333384e47005316b456eb23776202b917a2d045b10f612016beb",
        "a97962b142c1e6a3ec1ee49260f195e8a9c4306a921c15a96e2a182fe5f2ed61",
        "0f63f0d51f56ab699e2e99de03cb13b0c6943b4ba19268757673e83c77fc9025",
        32,
    ),
    (
        "describe",
        "function",
        "fa904988e5592f69b0dc07fe6d6fa9366a18a7867fc3830cb9c92940d1c7b8f7",
        "cf9bd68288103a9ae311d96c9400da61a80f762d6bf06b6b1affbc7f82532482",
        "a0294a9e99bca64dee3fa3b2cf954f228f6ec7057971f5a4582a31791b533209",
        27,
    ),
    (
        "Till",
        "class",
        "f7ead737deabab791c64d7e15d58c2f8e9fdeeff4dc69e89d6cf4735ecabcc01",
        "803dfeaa40f0e84b18019a8485df59502b94da5d17b6eb7a0327c81ec0031ad2",
        "c83a0c23c6012c19b97437e83408e4694894da6c74fdbd802417e8a0fb99ce78",
        10,
    ),
    (
        "Till.open",
        "field",
        "23fe0ee9c574826db0e74aac411b3f8605bfca9c2ddd7a0096b58ee4210edd5e",
        "599a63986488faaa29bfda795ba5c16ce02607a7e2074db54498a8656f5879ec",
        "9739247a4bb12ad8eab65f6008da479e8cc948cbf83aa015fc5c3e8c6b9fefab",
        3,
    ),
    (
        "Till.ring",
        "method",
        "5b1ffb62608d860ffb9847706d5263d9044ef6e74d10d0fe16756b9727324dd0",
        "0cf3bf4e56bc7462adf501834a2a85e39370b1f0cea42f9314cfa87ca240fbc2",
        "de754dbda832c310a09ba22c34e0efd0ce21b5a13932d2707f0e0358df1e1aa9",
        35,
    ),
    (
        "Till.rate",
        "method",
        "4cee2d3435ffa246647d9ff7b70c32cd07f0e6582c62a5fcd94ccd1a025ab40a",
        "e689db812d3b4f09cd8acde441976e9c98ad30b8213e47b8b792e8438c6419a0",
        "19146c4f1079a5d2fc896f51d0ad403a5f400d2ca81996d517b2b6ea2015f8b4",
        10,
    ),
    (
        "Ledger",
        "namespace",
        "52894c1c793f7c3cbdc25a1933abb2e089db9a7d09a3630c5c97d8e8c2b85fdb",
        "94ea548bab617a03a8aab9b9dc0db18b568e7fa29f7db1cb0b72343145598b85",
        "fbc640f98455b2b3d354f35805135b8a739a5c7e3d5d86a24ef0411752298c5a",
        5,
    ),
    (
        "Ledger.opened",
        "variable",
        "7670e00ca1698b0def236316af0f7596f018867a0eae9c287156fd5ff0414c38",
        "bda2c086d392a9965f44f519a4fc1e40ba92647808397212275f110939a319a1",
        "ec83d3e2c33f4f2d410b6e88be1bac0af99fa5ab88795e440214eb94ba40ac18",
        6,
    ),
];

const TSX: &str = r#"import { Refund } from "./till";

type Props = { refund: Refund };

/** A refund, summed up. */
export const RefundSummary = ({ refund }: Props) => {
  return (
    <section className="refund">
      <h2>Refund {refund.id}</h2>
      {refund.amount > 0 ? <p>{refund.amount}</p> : null}
    </section>
  );
};

export default function Page() {
  return <RefundSummary refund={{ id: "r1", amount: 5 }} />;
}
"#;

const TSX_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "02e4b570d191ccc5544a2b7f4ca011906c57528f3c382c17a7cc143a0178fc0a",
        "53ad734e8cbfc560623395a3b323f0f967d285b3d5724ed6d155656e3ac4915c",
        "e58111732b195be64b78ceef3ce0f5b6bd0a507998068986c828513e45623286",
        12,
    ),
    (
        "Props",
        "type",
        "7168633bc26fdec76ab53163d7ce5d4e4e92c29d2006617d7380252be3370436",
        "8b0a542c691d098282f2cb428cdcc4377c6bcef2a33fd57a95fbedc59169dafb",
        "d2b57ec6a57f0fc5f43bfc84cad396775af52f305fcc539e07a80c2a30d98757",
        9,
    ),
    (
        "RefundSummary",
        "function",
        "9bc8a1a1da162a5caca0270fae6e6bfeb0dae1fb868675e908a67d79120154f0",
        "c63ac56c22dfba0e9a36f828b10ae5c3bb3e57a35d352aabace57e298dfa76cb",
        "2ac9eb366160dd253a1765c057c60a12789bc4a5b29bd246a4ee706dca9af57a",
        63,
    ),
    (
        "Page",
        "function",
        "78d37d7500e00f5a85ee936049b13b10e98c1baca1953cb4d61fdf3ca0c9cb23",
        "949aa8d71429d6a95d771646df1de3b427b30594bb015004bc19a46d76cc92a7",
        "81decb4a4bea9a5ac1c3644dfd4412f11756bc4dffb88b63a5b6084201440fda",
        28,
    ),
];

const JAVASCRIPT: &str = r#"#!/usr/bin/env node
"use strict";

const path = require("path");

/** Handles a request. */
module.exports = function handler(req, res) {
  res.end(path.join("a", req.url));
};

export function Card({ title }) {
  return <div className="card">{title}</div>;
}

export default {
  routes() {
    return ["/", `/x/${1e3}`];
  },
  name: "shop",
};

class Till {
  #total = 0;
  ring(n) {
    this.#total += n;
  }
}
"#;

const JAVASCRIPT_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "973d4fe597271269c61f3d164eb6ce88c084622b6689e25f88b72fc875a6e91b",
        "7ddab32560b8cc97e2539c3665b0630d50e327bb060e58f8bbbed0948e26ebcf",
        "74e435f2a2283ef5e29b64b98003af211cdf7be9b0686ae54dcd048cc7fe38d9",
        10,
    ),
    (
        "path",
        "variable",
        "76d99ac0250566992887081d56b0c4076f67f27ded28cdbd8e02fe37789fadef",
        "8d7d76b935fc6e22c280ef31910cff2c864c46dc3297d818f03d665b4c7d61eb",
        "b0526d500d47ad0c407c9719fca550922017a0d4cfa693070cb5fb6681455a1d",
        10,
    ),
    (
        "handler",
        "function",
        "2fc274c48625457087dfa1188668195a67116df8572cc3f8a0a3f4942c0e21ef",
        "bf39aa6286d0edc3b26692bc3b2d9f5b56f6cac66f32e98066d4ed768b875b1f",
        "4768a7d0f3c6834428cc029d34ea196f815df2076b96e2a78b1468d0306593e7",
        32,
    ),
    (
        "Card",
        "function",
        "f4bd57031c3e8550f6ab192186e6cf3253f4fc2ae6df920862966be13fb2bbf8",
        "6ac03db0d1e6b5aaab46cad6acbc20de14139e402cc4b90f4c2cbff2936b4d75",
        "08d5074860c33aeb242171dd73bf091666f75547d43a84dc6577c0f61164bb98",
        26,
    ),
    (
        "default",
        "object",
        "81a0dea34121759da8620622c01d64ae6e98409d78f73baa3db844ba2adc63a0",
        "20fbac0c9d3d6ce4f4bbb962d17462cafe835008c3ca5ec5e49adff62550a1ba",
        "9a0bc00baefa94877b8418c56d739da15cf6c55761923a2baeffd4a64959bdc3",
        13,
    ),
    (
        "default.routes",
        "method",
        "33ba7dd8b78e7350366d59e521879778ce82474be7bcd5806f1bce97b2c79aaf",
        "446d29ade6af3e9b7976da4c04d6b40855c91eb17061a22b4e859824573da7d2",
        "b4d60e8f1c2c35ad559daf81e9d769739dfb1a8addcdb29c1f8584a24e66fc92",
        19,
    ),
    (
        "Till",
        "class",
        "6e8ca8b8bb520c77d752fb2934de326bb95bba6281d7be3d842261e24e5bd377",
        "67f0fcb51ae2d68fec77f931439fe173e7125fb8d71790c1167b5c2b4d7b4834",
        "78c784a39eda4a2bfae7d7e036841b5fd0f9cc7ce564f765a43f5bfdef2f5470",
        7,
    ),
    (
        "Till.#total",
        "field",
        "36d1aae1ca43b4460119db45bd4b4838fd74ca4b3e3ae7a544f7753ba48200c0",
        "02d220d3f003daf983602b69cfe4c67a62c48fd25d8eb8db6276c401ef8b8f6e",
        "7c9d03e502e7f9aa485400cb35be3e59b96c67d0ddce0d7afc24db0ada3c809b",
        3,
    ),
    (
        "Till.ring",
        "method",
        "0eb79d669b284588d8374f84b01891f10eccd29c649ed92c6cccc55875f54044",
        "51913e33c9c5fb7f83cada2e9ea54d76356bd4862320903867e344c9c8bb2aeb",
        "8fec4078879433de9fe293a2a64f16ca97edfedc373d654154df2ae8efa17213",
        12,
    ),
];

const TOML: &str = r#"# The shop's settings.
name = "shop"
site.title = 'Shop'

[server]
port = 4000 # the default
limits = { body_kb = 64, "per ip" = 10 }

[server.limits]
max_body_kb = 64

["refund rules"]
rate = 0.15
applies_to = ["opened", "unopened"]
note = """
  Kept as written.
"""

[[mirror]]
url = "https://a.example"

[[mirror]]
url = "https://b.example"
"#;

const TOML_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "bebea37c14288e145ee309c302debf55a7dec860227c7898ecf290bf3ebbc85b",
        "8c7a0d568b98b70d5bf8f80b072106f2622ded8d1a67d225f64a1c6e8b8e85a6",
        "b629e95fa7fbdaecfd734aff9ce4194b02e0acce5e43ac6a61bcec3e18541620",
        7,
    ),
    (
        "name",
        "key",
        "d903a79a6e7d633a9d47877f2eab02f1ca102e41bb190422cf7db6d4ebd02789",
        "76e07a7dd25f7c2ae66c7936086eadef188f7d4fd290f247a6b35226474e9307",
        "951b2c82f0c2c531658d21b943df5f917ecee29fd1f2e808e1862aec7488c1e7",
        5,
    ),
    (
        "site.title",
        "key",
        "87fe3a7ac7035e85bfaaebaa7cb6743465aec0dc0c89183dcabe91f418d9392a",
        "75b4ac444f6a89be566df03af6616801e17926e4afa5bc9b791b0101b16a8cda",
        "3f7586057bf7beb09f1d56fc1e8ee366b46cf79a5c6e8d2cd919091dd2aeb6c0",
        5,
    ),
    (
        "server",
        "table",
        "cf79c6d5117903d42ad3b5998e91e6ef1888dd2f2f47e5f9136826f14810b44c",
        "756d310b784ed94376589e9fd5a2c93fc073cb286e47b7f078dee85f59e7f04d",
        "46f86194bd593a13ce6a53c14fe6b192e846fbe4c1212518e87b627e4767d6f0",
        19,
    ),
    (
        "server.limits",
        "table",
        "f22841ab58fb87696b648586e19815d764532b4f2e60fa711f8b957dfe3572d6",
        "1f69615877ca89bd04390c72cac1c5d1f44dd921363d9d847633e32ded3924bc",
        "a7cdd07d2ac5d2b282d87fd9a701d049c6daead915e22e28062189f2c38d021d",
        6,
    ),
    (
        "refund rules",
        "table",
        "bd9d738af3969f146211221fc78a96bbb53e55bed7df6b7e5ee6557c23f6259a",
        "7a4bcb4b92410bf2e4309bc24ce792004f5048dc1c20d83590b630bca7785bb6",
        "ac38fd03884d74c4ea17498a14df9456b3703131c1951450d05da38c09080af5",
        21,
    ),
    (
        "mirror",
        "table",
        "18c247edb3f73914b5d67c468cee30b1307205917223fac87c27d7a08fd17f25",
        "713196fc73d72ba140e7f6c8f29a69c0eac9eab627177d6adf7c6a837b966b9e",
        "0a7faee847fd2e6ea94b349b786b2df2e96fc1fb3db94fce9975ad9ab16f0eb2",
        8,
    ),
    (
        "mirror#2",
        "table",
        "f16c97ce50c5ba9c2bff491e606322b264005572d6353903c573278fb3576a3e",
        "6c23b38e85f2735600d7c47f2664f1645598a7149f49af37555c89ea70707f94",
        "270f8979b5ea99cf722c9fd75679cab89053c205a2b851aa4f25a42e9fd760b2",
        8,
    ),
];

const JSON: &str = r#"{
  "orders": [
    { "id": 1, "lines": [{ "sku": "COFFEE-1KG", "qty": 2 }], "opened": true },
    { "id": 2, "lines": [], "opened": false, "note": null }
  ],
  "rate": 0.15,
  "a\"b": "tab\there é  two spaces",
  "": "an empty key is no part",
  "rate": -1e3
}
"#;

const JSON_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "877bf8e3df372979a00bc581843b35f2e8b6f0216a180b3170730224f8eab05b",
        "b60413de80f8c65af4327cd5eda73cdce959393eb553efa6adb089be8268c795",
        "d158bc23d1f40dd220b4abf1d8f293085be6845c855d8ccd28e0cf7dc8a2dd7e",
        16,
    ),
    (
        "orders",
        "key",
        "59d152954c6a7d083dc00b776106a754eeebe2430e67d4f0bca9b8ed79bb9de0",
        "d5d94ad2d50299a6aa6d91baac79d9e1575f8744e86c059299462d4f39c87e9e",
        "1677031b0f794c1f500f0c287dc0210488b28e6ed502b50b8e699b72152c580f",
        66,
    ),
    (
        "rate",
        "key",
        "afc0094368651f4214cffe22edfbcfb5429704f1853789d0e7bac681638d5a3f",
        "0d1a2f2acc9d58799b7942443d32b8b28ef29a43db1fe36f07361f7175a61173",
        "3535bf083c0e748e7111603266de2ef781e8d41343309580fe5ae9d5a1b217a6",
        3,
    ),
    (
        "a\\\"b",
        "key",
        "71880b7a722dedb9e3fbc27ac4ebf23adc833ffe922bb531d8c713672a47178b",
        "ef4ab303c555fe5c9783196f9b6061838e9923c1efad9831b7f412c0cda850cd",
        "0456c85e52563c7646d4e0739baf80ffe5dc0c67d0f04bbaa2656156f768a211",
        7,
    ),
    (
        "rate#2",
        "key",
        "5b8393ac8fae096c1d6dd6fa5450797222978da3141c61d0892af8ad57cb8da7",
        "da9262d4a0309fafd91353f6367fb19b6afc6edc3ea3fa29ccca0b6771bf0d4e",
        "cb00606a80d7ba1116540a910446a3de84f296a07e10f2882c8c0a7d8c16e952",
        3,
    ),
];

const MARKDOWN: &str = r#"Intro text before any heading.

# Refunds

A fee of 15%, *always*.

## Restocking fee

- opened: yes
- unopened: no

```toml
rate = 0.15
```

### Unopened orders

Two  spaces stay.

## Refund window

#

Under an empty heading."#;

const MARKDOWN_PINNED: &[Pinned] = &[
    (
        "",
        "module",
        "3b144f56a6e282378a0353d0b562cefa4f2d514cbca89f9ba128d75e79b5a79a",
        "a6e759e4f8b6fdca2a2a946fe4d7466c7b98c89feb5ce0d8a51aaa230c031ac7",
        "9f5393ce88d4e83224b01df25bfa623e80de11a769c01a81a878926826ee518b",
        4,
    ),
    (
        "Refunds",
        "section",
        "544048b5a9d7d8c0012d5455c109894410f12edb1c7bda0392f82e1811774300",
        "bdf9e8d8f47b8a44c08ceeb80316dbc2c74f956641b63cb8f5ff0a00ecff7071",
        "35a933e007b1a474f4ca0d3b100836374817af8a60ed3a5dca73b3b3d45f1f38",
        12,
    ),
    (
        "Refunds.Restocking fee",
        "section",
        "f4d5479e04c85eef6ccd298c12bfbdd6658b31eba9d92581404095a4e987274c",
        "f0afa8a2d845e355e3806a0b59e5c4a14f739a363fe2eeba6d282a0027b853fa",
        "ac73d08a304a68e22b6240d35871ff6b69e38fc2190c0c7214a9a14a06084fe8",
        22,
    ),
    (
        "Refunds.Restocking fee.Unopened orders",
        "section",
        "c8eef048e5470239f8fba0103b7b4c580f6c59f0daa83ec43ee732c39731bd44",
        "9c7b9593bc6bcd963e4b7426cf4f2611b0202b07fbe42bc03f06c4b98f44e1f6",
        "a550b5b638185a0174bd0ed7b6ea6ca5b2ea64ea9b7796677eff24c4b04b30e5",
        4,
    ),
    (
        "Refunds.Refund window",
        "section",
        "838c1d0bf19c198691f08ad73bafce4729de5f6e76df6cdaad8e1f21efb4c89d",
        "53b11e59713eca2780ef0ffa9b7f293aff8de0215607f22e3acee9de3eae9dbe",
        "69dde78388d19c3e9e729bf88d3a53ea581d3f66a4efbd44ec1f1e25e1395ad1",
        2,
    ),
    (
        "#",
        "section",
        "1eb0c16171c05cffbd7aaa80121bea47e93e42df2590e2eeb60fd5e25e33e33a",
        "82b7574bc9acd47dbf44e9be5ef4137833c491bbef945f470baabaa61ffd8c23",
        "f29db7161deed47d0aca053916695f58486525b31f836e1574ec2f178796e21f",
        3,
    ),
];

fn check(language: &str, version: u32, source: &str, pinned: &[Pinned]) {
    let lang = testing::ready(language);
    assert_eq!(
        lang.language().config.normalization_version,
        version,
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

#[test]
fn typescript_hashes_are_pinned() {
    check("typescript", 1, TYPESCRIPT, TYPESCRIPT_PINNED);
}

#[test]
fn tsx_hashes_are_pinned() {
    check("tsx", 1, TSX, TSX_PINNED);
}

#[test]
fn javascript_hashes_are_pinned() {
    check("javascript", 1, JAVASCRIPT, JAVASCRIPT_PINNED);
}

#[test]
fn toml_hashes_are_pinned() {
    check("toml", 1, TOML, TOML_PINNED);
}

#[test]
fn json_hashes_are_pinned() {
    check("json", 1, JSON, JSON_PINNED);
}

#[test]
fn markdown_hashes_are_pinned() {
    check("markdown", 1, MARKDOWN, MARKDOWN_PINNED);
}
