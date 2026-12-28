//! The words of a dependency half that cannot be had (setup design, 6.1): what and why,
//! then one line of what to do. The failure of a command that needs the half says them
//! (`cli/failure.rs`), and so does the line on stderr of a command that goes on without
//! it (`adapters/stderr_notes.rs`): one home for both.

use sorcerer_leyline_deps::domain::unavailable::Unavailable;

use crate::domain::clean::clean;
use crate::domain::deps_request::Without;

/// The words of the failure of a command that needs the half of `language` at
/// `revision` (as written) and cannot have it for `why`: what and why, then one line of
/// what to do, when there is something to do.
pub(crate) fn cannot_be_had_words(
    language: &str,
    revision: &str,
    why: &Unavailable,
    without: Without,
) -> String {
    let mut message = format!(
        "leyline: the dependency half cannot be had for {} at {}: {}.",
        clean(language),
        clean(revision),
        clean(&why.reason()),
    );
    if let Some(advice) = advice(why, revision, without) {
        message.push('\n');
        message.push_str(&clean(&advice));
    }
    message
}

/// What [`cannot_be_had_words`] says of the half of `language` at `revision` (as
/// written), for a command that goes on without it: none when it has no line of what to
/// do.
pub(crate) fn said_when_missing(
    language: &str,
    revision: &str,
    why: &Unavailable,
) -> Option<String> {
    advice(why, revision, Without::NoWay)?;
    Some(cannot_be_had_words(language, revision, why, Without::NoWay))
}

/// What would supply the half of `revision` (as written), when something would, then the
/// way to go without, when there is one. None when neither is.
pub(crate) fn advice(why: &Unavailable, revision: &str, without: Without) -> Option<String> {
    let retry = format!("Run `leyline index --deps --retry {revision}` to run it again");
    let supply = match why {
        Unavailable::NotFound {
            helper: false,
            recipe: true,
            ..
        } => "Run `leyline setup`".to_string(),
        Unavailable::Unusable { program_env, .. } => format!("Correct or unset {program_env}"),
        Unavailable::NotFound {
            program,
            program_env,
            ..
        } => format!("Install {program} or set {program_env}"),
        Unavailable::OverBudget { .. }
        | Unavailable::Remembered {
            over_budget: Some(_),
            ..
        } => "Raise --indexer-budget".to_string(),
        // Running again would name the same files: they are to be ignored.
        Unavailable::CannotAnalyse { files, .. } | Unavailable::Remembered { files, .. }
            if !files.is_empty() =>
        {
            format!(
                "Add {} to .leyline/ignore",
                if files.len() == 1 { "it" } else { "them" }
            )
        }
        Unavailable::Remembered { .. } => retry,
        // With no way to go without, running it again is all there is to say: the
        // failure is remembered, and only `--retry` runs it again.
        Unavailable::Failed { .. } if way_without(without).is_none() => retry,
        _ => return way_without_alone(without).map(str::to_string),
    };
    Some(match way_without(without) {
        Some(words) => format!("{supply}, or {words}."),
        None => format!("{supply}."),
    })
}

/// The way to go without, after what would supply the half; none when there is none.
fn way_without(without: Without) -> Option<&'static str> {
    match without {
        Without::NoDeps => Some("pass --no-deps to compare without it"),
        Without::LeaveOutDeps => Some("leave out --deps"),
        Without::NoWay => None,
    }
}

/// The way to go without, as the whole advice; none when there is none.
fn way_without_alone(without: Without) -> Option<&'static str> {
    match without {
        Without::NoDeps => Some("Pass --no-deps to compare without it."),
        Without::LeaveOutDeps => Some("Leave out --deps."),
        Without::NoWay => None,
    }
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::domain::tree::TreeDeps;

    use super::*;
    use crate::usecases::deps_half::{fails, needed};

    /// The indexer could not analyse `n` files, the last of which could not be left out.
    fn cannot_analyse(n: usize) -> Unavailable {
        Unavailable::CannotAnalyse {
            indexer: "scip-x".to_string(),
            files: (0..n).map(|i| format!("f{i}.x")).collect(),
            outside: n == 1,
        }
    }

    /// A remembered failure that named the files `why` names.
    fn remembered(why: &Unavailable) -> Unavailable {
        let Unavailable::CannotAnalyse { files, .. } = why else {
            panic!("{why:?}")
        };
        Unavailable::Remembered {
            indexer: "scip-x".to_string(),
            detail: why.reason(),
            over_budget: None,
            files: files.clone(),
        }
    }

    /// The second line of each reason's failure, for `diff` and for `show` and `index`.
    #[test]
    fn each_reason_has_its_advice() {
        let cases = reasons_and_their_advice();
        for (why, start) in &cases {
            assert_eq!(
                advice(why, "v1~2", Without::NoDeps),
                Some(format!("{start}pass --no-deps to compare without it."))
            );
            assert_eq!(
                advice(why, "v1~2", Without::LeaveOutDeps),
                Some(format!("{start}leave out --deps."))
            );
            let alone = format!("{}.", start.trim_end_matches(", or "));
            assert_eq!(advice(why, "v1~2", Without::NoWay), Some(alone));
        }
        let others = [
            Unavailable::Failed {
                indexer: "scip-x".to_string(),
                reason: "no".to_string(),
            },
            Unavailable::OverFileBudget {
                path: None,
                seconds: 1.0,
            },
            Unavailable::Store {
                reason: "no".to_string(),
            },
            Unavailable::Local {
                reason: "no".to_string(),
            },
        ];
        for why in &others {
            assert!(fails(why));
            assert_eq!(
                advice(why, "HEAD", Without::NoDeps).as_deref(),
                Some("Pass --no-deps to compare without it.")
            );
            assert_eq!(
                advice(why, "HEAD", Without::LeaveOutDeps).as_deref(),
                Some("Leave out --deps.")
            );
        }
        // With no way to go without, a failure of the indexer's own says how to run it
        // again, and the others say nothing more than their reason.
        let (failed, rest) = others.split_first().unwrap();
        assert_eq!(
            advice(failed, "HEAD", Without::NoWay).as_deref(),
            Some("Run `leyline index --deps --retry HEAD` to run it again.")
        );
        for why in rest {
            assert_eq!(advice(why, "HEAD", Without::NoWay), None);
        }
        assert!(cases.iter().all(|(why, _)| fails(why)));
        for why in [
            Unavailable::NoIndexer,
            Unavailable::Skipped,
            Unavailable::NotStored,
        ] {
            assert!(!fails(&why), "{why:?}");
            assert!(needed::<TreeDeps>("lang", "HEAD", Without::NoDeps, Err(why)).is_ok());
        }
    }

    /// Each reason that can be given a way out, with the start of its advice.
    fn reasons_and_their_advice() -> [(Unavailable, &'static str); 11] {
        let not_found = |helper, recipe| Unavailable::NotFound {
            program: if helper { "node" } else { "scip-x" }.to_string(),
            program_env: if helper {
                "LEYLINE_NODE"
            } else {
                "LEYLINE_SCIP_X"
            }
            .to_string(),
            helper,
            recipe,
        };
        [
            (not_found(false, true), "Run `leyline setup`, or "),
            (
                Unavailable::Unusable {
                    program: "scip-x".to_string(),
                    program_env: "LEYLINE_SCIP_X".to_string(),
                },
                "Correct or unset LEYLINE_SCIP_X, or ",
            ),
            (
                not_found(true, false),
                "Install node or set LEYLINE_NODE, or ",
            ),
            (
                not_found(false, false),
                "Install scip-x or set LEYLINE_SCIP_X, or ",
            ),
            (
                Unavailable::OverBudget {
                    indexer: "scip-x".to_string(),
                    seconds: 1,
                },
                "Raise --indexer-budget, or ",
            ),
            (cannot_analyse(1), "Add it to .leyline/ignore, or "),
            (cannot_analyse(6), "Add them to .leyline/ignore, or "),
            (
                Unavailable::Remembered {
                    indexer: "scip-x".to_string(),
                    detail: "took longer".to_string(),
                    over_budget: Some(1),
                    files: Vec::new(),
                },
                "Raise --indexer-budget, or ",
            ),
            (
                Unavailable::Remembered {
                    indexer: "scip-x".to_string(),
                    detail: "no".to_string(),
                    over_budget: None,
                    files: Vec::new(),
                },
                "Run `leyline index --deps --retry v1~2` to run it again, or ",
            ),
            (
                remembered(&cannot_analyse(1)),
                "Add it to .leyline/ignore, or ",
            ),
            (
                remembered(&cannot_analyse(6)),
                "Add them to .leyline/ignore, or ",
            ),
        ]
    }
}
