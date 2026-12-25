//! A cached definition, as the store finds it.

/// A cached definition, as [`Store::defs_like`](crate::ports::store::Store::defs_like) finds it: where it is, and its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holder {
    pub blob: Vec<u8>,
    pub language: String,
    /// Its index among its blob's definitions.
    pub index: u32,
    pub name: String,
}
