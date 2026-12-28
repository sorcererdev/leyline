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
