//! What a command reports besides its output: the words and exit code of a failure.

use crate::cli::render;
use crate::error::Error;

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

/// Each failure in the words and with the exit code the command line gives it.
impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        match e {
            Error::NotOne { target, found } => not_one(&target, &found),
            Error::PathOutside { path } => Failure::error(path_outside(&path)),
        }
    }
}

/// Exit code 2 with the candidates, without `leyline: `: `no definition matches x`, or
/// `x matches 2 definitions:` and then each address on a line of its own, indented by
/// two spaces.
fn not_one(target: &str, found: &[String]) -> Failure {
    if found.is_empty() {
        return Failure {
            code: 2,
            message: format!("no definition matches {}", render::clean(target)),
        };
    }
    let mut message = format!(
        "{} matches {} definitions:",
        render::clean(target),
        found.len()
    );
    for address in found {
        message.push_str("\n  ");
        message.push_str(&render::clean(address));
    }
    Failure { code: 2, message }
}

/// A path, as typed, that is not inside the working tree.
fn path_outside(path: &str) -> String {
    format!("path is outside the repository: {path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The message and code a failure is given.
    fn said(e: Error) -> (String, u8) {
        let failure = Failure::from(e);
        (failure.message, failure.code)
    }

    /// `show::not_one` built this before: no `leyline: `, code 2.
    #[test]
    fn a_target_that_names_nothing_says_so_with_code_2() {
        let e = Error::NotOne {
            target: "nope\u{1b}".to_string(),
            found: Vec::new(),
        };
        assert_eq!(
            said(e),
            ("no definition matches nope\\u{1b}".to_string(), 2)
        );
    }

    /// `show::not_one` built this before: each address on a line, indented by two.
    #[test]
    fn a_target_that_names_several_lists_them_with_code_2() {
        let e = Error::NotOne {
            target: "run".to_string(),
            found: vec!["a.py:run".to_string(), "b.py:K.run\n".to_string()],
        };
        let expected = "run matches 2 definitions:\n  a.py:run\n  b.py:K.run\\n";
        assert_eq!(said(e), (expected.to_string(), 2));
    }

    /// `defs::repo_path` built this before: `Failure::error` of the path as typed.
    #[test]
    fn a_path_outside_the_repository_is_named_as_typed_with_code_1() {
        let e = Error::PathOutside {
            path: "/elsewhere/x\u{202e}.py".to_string(),
        };
        let expected = "leyline: path is outside the repository: /elsewhere/x\\u{202e}.py";
        assert_eq!(said(e), (expected.to_string(), 1));
    }
}
