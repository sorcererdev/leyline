//! Which folder one is: by its path, and by what the system keeps when it is moved.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sorcerer_leyline_platform::files::{identity_of, os_str_of};

/// A folder, as it was when it was last looked at.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub(super) struct Place {
    /// A canonical path.
    pub path: KeptPath,
    /// [`identity_of`] in hex. `None` where the system does not say it.
    pub identity: Option<String>,
}

impl Place {
    /// `path` is a canonical one.
    pub fn of(path: &Path) -> Place {
        Place {
            path: KeptPath::of(path),
            identity: identity_of(path).map(|identity| format!("{identity:032x}")),
        }
    }

    /// The same folder, also when it was moved since or has a second path.
    pub fn is_surely(&self, other: &Place) -> bool {
        self.identity.is_some() && self.identity == other.identity
    }

    /// The same folder as far as the system can say. Where it cannot, the path counts.
    pub fn is(&self, other: &Place) -> bool {
        self.is_surely(other) || self.path == other.path && !self.is_surely_not(other)
    }

    /// Two folders, though one may be where the other was.
    pub fn is_surely_not(&self, other: &Place) -> bool {
        match (&self.identity, &other.identity) {
            (Some(one), Some(two)) => one != two,
            _ => false,
        }
    }
}

/// A path as JSON can hold it: a text, or its bytes where it is none.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(untagged)]
pub(super) enum KeptPath {
    Text(String),
    Bytes(Vec<u8>),
}

impl KeptPath {
    pub fn of(path: &Path) -> KeptPath {
        match path.to_str() {
            Some(text) => KeptPath::Text(text.to_string()),
            None => KeptPath::Bytes(path.as_os_str().as_encoded_bytes().to_vec()),
        }
    }

    /// `None` for one that this system cannot have.
    pub fn on_the_disk(&self) -> Option<PathBuf> {
        match self {
            KeptPath::Text(text) => Some(PathBuf::from(text)),
            KeptPath::Bytes(bytes) => os_str_of(bytes).map(PathBuf::from),
        }
    }

    /// 32 hex characters of its BLAKE3: a path can hold a line's end, and a mark no names of
    /// folders.
    pub fn mark(&self) -> String {
        let bytes = match self {
            KeptPath::Text(text) => text.as_bytes(),
            KeptPath::Bytes(bytes) => bytes,
        };
        blake3::hash(bytes).to_hex()[..32].to_string()
    }
}
