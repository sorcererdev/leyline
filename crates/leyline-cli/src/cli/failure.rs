//! What a command reports besides its output: the words and exit code of a failure.

use crate::cli::render;

/// What a command reports besides its output.
pub(crate) struct Failure {
    pub(crate) code: u8,
    pub(crate) message: String,
}

impl Failure {
    /// Exit code 1 with `leyline: ` and the error's text, made safe by [`render::clean`].
    pub(crate) fn error(e: impl std::fmt::Display) -> Failure {
        Failure {
            code: 1,
            message: format!("leyline: {}", render::clean(&e.to_string())),
        }
    }
}

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(e: E) -> Failure {
        Failure::error(e)
    }
}
