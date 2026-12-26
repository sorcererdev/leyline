//! `Hash`, a 32-byte content hash, its hex forms, and the hasher a definition's hashes
//! start from.

/// A 32-byte content hash.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Hash(pub [u8; 32]);

impl Hash {
    /// 64 lowercase hex characters.
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The first 12 hex characters.
    pub fn short(&self) -> String {
        let mut hex = self.to_hex();
        hex.truncate(12);
        hex
    }

    /// `None` unless `s` is exactly 64 hex characters.
    pub fn from_hex(s: &str) -> Option<Hash> {
        let s = s.as_bytes();
        if s.len() != 64 {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (byte, pair) in bytes.iter_mut().zip(s.as_chunks::<2>().0) {
            *byte = (hex_digit(pair[0])? << 4) | hex_digit(pair[1])?;
        }
        Some(Hash(bytes))
    }
}

fn hex_digit(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

impl From<blake3::Hash> for Hash {
    fn from(h: blake3::Hash) -> Hash {
        Hash(*h.as_bytes())
    }
}

/// Which of a definition's three syntactic hashes, its `meaning`, or its frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Flavor {
    Shape,
    Skeleton,
    Tree,
    Meaning,
    Frame,
}

/// A hasher already fed the hash input's header: `montjoie`, the language name, the
/// normalisation version in decimal and the flavor, each followed by a zero byte.
pub(crate) fn hasher(language: &str, norm_version: u32, flavor: Flavor) -> blake3::Hasher {
    let flavor = match flavor {
        Flavor::Shape => "shape",
        Flavor::Skeleton => "skeleton",
        Flavor::Tree => "tree",
        Flavor::Meaning => "meaning",
        Flavor::Frame => "frame",
    };
    let mut h = blake3::Hasher::new();
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    for part in ["montjoie", language, &norm_version.to_string(), flavor] {
        h.update(part.as_bytes());
        h.update(&[0]);
    }
    h
}
