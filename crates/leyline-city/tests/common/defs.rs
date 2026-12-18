//! Definitions built by hand: modules, functions, placed ones, and the text of a shop.

use sorcerer_leyline_city::Def;

/// A definition from its address, its parent and its size. A module has no parent.
pub fn def(address: &str, parent: Option<&str>, size: u32) -> Def {
    let path = address.split(':').next().unwrap().to_string();
    let own = match parent {
        None => String::new(),
        Some(_) => {
            let qualified = address.split_once(':').unwrap().1;
            qualified.rsplit('.').next().unwrap().to_string()
        }
    };
    let shape = format!(
        "{:064x}",
        address
            .bytes()
            .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
    );
    Def {
        address: address.to_string(),
        parent: parent.map(str::to_string),
        own,
        path,
        kind: if parent.is_none() {
            "module"
        } else {
            "function"
        }
        .to_string(),
        language: "py".to_string(),
        shape,
        size,
        start_byte: 0,
        end_byte: 0,
        start_line: 0,
        end_line: 0,
    }
}

/// A definition of `source` with its four places: its bytes begin at the first `first`
/// in `source` and end after the first `last` from there. `first` and `last` are the
/// texts its first and last line hold.
pub fn placed(address: &str, parent: Option<&str>, source: &str, first: &str, last: &str) -> Def {
    let start = source.find(first).unwrap();
    let end = start + source[start..].find(last).unwrap() + last.len();
    let line = |at: usize| 1 + source[..at].matches('\n').count() as u32;
    Def {
        start_byte: start as u32,
        end_byte: end as u32,
        start_line: line(start),
        end_line: line(end),
        ..def(address, parent, 10)
    }
}

/// A module whose bytes are the whole of `source`. Its last line is counted as the
/// engine counts it: a final line feed ends the last line and starts none.
pub fn whole(path: &str, source: &str) -> Def {
    let unterminated = usize::from(!source.ends_with('\n'));
    Def {
        start_byte: 0,
        end_byte: source.len() as u32,
        start_line: 1,
        end_line: (source.matches('\n').count() + unterminated).max(1) as u32,
        ..module(path, 10)
    }
}

pub fn module(path: &str, size: u32) -> Def {
    def(path, None, size)
}

pub const SHOP: &str = "import os

class Shop:
    def open(self):
        return 1

    def close(self):
        return 2
";

/// The definitions of a file whose text is `SHOP` or one like it: the module, `Shop`,
/// `Shop.open` and `Shop.close`. `first` is the text of `Shop`'s first line and `body`
/// the text of the last line of `Shop.open`.
pub fn shop(path: &str, source: &str, first: &str, body: &str) -> Vec<Def> {
    let class = format!("{path}:Shop");
    vec![
        placed(
            path,
            None,
            source,
            source.lines().next().unwrap(),
            "return 2",
        ),
        placed(&class, Some(path), source, first, "return 2"),
        placed(
            &format!("{class}.open"),
            Some(&class),
            source,
            "def open(self):",
            body,
        ),
        placed(
            &format!("{class}.close"),
            Some(&class),
            source,
            "def close(self):",
            "return 2",
        ),
    ]
}
