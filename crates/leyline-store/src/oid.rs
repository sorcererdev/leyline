//! One representation for git object ids: raw bytes inside, hex at the edges.

/// A git object id as raw bytes (20 for SHA-1, 32 for SHA-256).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Oid(pub Vec<u8>);

impl Oid {
    /// Lowercase hex, two digits per byte.
    pub fn to_hex(&self) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(self.0.len() * 2);
        for b in &self.0 {
            out.push(DIGITS[usize::from(b >> 4)] as char);
            out.push(DIGITS[usize::from(b & 15)] as char);
        }
        out
    }

    /// Parses hex of either case; `None` for an odd length or a non-hex character.
    pub fn from_hex(s: &str) -> Option<Oid> {
        let bytes = s.as_bytes();
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let digit = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        };
        bytes
            .chunks(2)
            .map(|p| Some(digit(p[0])? << 4 | digit(p[1])?))
            .collect::<Option<Vec<u8>>>()
            .map(Oid)
    }

    /// The first 7 hex digits (fewer if the id is shorter).
    pub fn short(&self) -> String {
        let mut hex = self.to_hex();
        hex.truncate(7);
        hex
    }
}

#[cfg(test)]
mod tests {
    use super::Oid;

    #[test]
    fn hex_round_trips() {
        let oid = Oid(vec![0x00, 0xab, 0xff, 0x10]);
        assert_eq!(oid.to_hex(), "00abff10");
        assert_eq!(Oid::from_hex("00ABff10"), Some(oid.clone()));
        assert_eq!(oid.short(), "00abff1");
        assert_eq!(Oid::from_hex("abc"), None);
        assert_eq!(Oid::from_hex("zz"), None);
        assert_eq!(Oid::from_hex(""), Some(Oid(vec![])));
    }

    #[test]
    fn twenty_and_thirty_two_byte_ids_round_trip() {
        for len in [20usize, 32] {
            let oid = Oid((0..len as u8)
                .map(|b| b.wrapping_mul(37).wrapping_add(11))
                .collect());
            let hex = oid.to_hex();
            assert_eq!(hex.len(), len * 2);
            assert_eq!(Oid::from_hex(&hex), Some(oid.clone()));
            assert_eq!(Oid::from_hex(&hex.to_uppercase()), Some(oid.clone()));
            assert_eq!(oid.short().len(), 7);
            assert_eq!(oid.short(), hex[..7]);
        }
    }

    #[test]
    fn from_hex_rejects_odd_length_and_non_hex() {
        assert_eq!(Oid::from_hex("abcde"), None);
        assert_eq!(Oid::from_hex("ab cd"), None);
        assert_eq!(Oid::from_hex("0g"), None);
        assert_eq!(Oid::from_hex("é1"), None);
    }
}
