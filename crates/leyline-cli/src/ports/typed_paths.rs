//! A PATH as a person typed it, made a path of the repository's tree.

use crate::error::Error;

/// A PATH as typed, made a path from the repository's root. Where it is relative to, and
/// whether it is inside the working tree, are the adapter's to find out.
pub(crate) trait TypedPaths {
    /// `typed` as a `/`-separated path from the root of the repository, empty for the
    /// root itself: `./src/` typed at the root gives `src`, and `util.py` typed in `src/`
    /// gives `src/util.py`. [`Error::PathOutside`] when it is not inside the working tree.
    fn path_from_root(&self, typed: &str) -> Result<String, Error>;
}
