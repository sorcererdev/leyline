//! The change as a whole: what each file held before, then what the author made of it.

use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::cut_anew::cut_anew;
use super::files::{Todo, todo};
use super::making::Making;
use super::readies::Readies;
use super::stage::{Stage, To, go_on_to};
use crate::domain::change::{Before, Change, HandedIn, Recorded};
use crate::domain::heads::Put;
use crate::domain::ids::ViewId;
use crate::error::RecordError;
use crate::ports::record::Record;

/// Records what a change made of its files in one working folder, whole or not at all.
///
/// Each definition whose text or place is new gets a step that goes on from its last one,
/// and so does each container around it. A text that is there already makes nothing. First,
/// where `before` is not what the record last had of a file, that difference is noted as
/// nobody's. An author is named only for what the change surely says they wrote: where it
/// does not say what it began from, its steps are nobody's too.
///
/// A change whose id the record has makes nothing. Any other is a new one, whatever its texts
/// and its time are. Where a file went from this `before` to this `after` in its last step,
/// another told of the change first, and the step gets a note of this one's author too.
///
/// A file that does not parse gets a step for the file alone, and its definitions stay at
/// their last steps: the next text that parses is matched against the last one that did.
/// What is new in it is the author's if they made every change of the file since then.
///
/// The grammar of a language is asked of `grammars` only when a text of it is parsed. One
/// that cannot be had is the error [`RecordError::NoGrammar`], and nothing is put.
pub fn record_change<R: Record, G: Grammars + ?Sized>(
    record: &mut R,
    grammars: &G,
    view: &ViewId,
    change: &Change,
) -> Result<Recorded, RecordError> {
    change.check()?;
    let kept = change.kept(view);
    let mut retried = 0;
    loop {
        let (made, recorded) = work_out(record, grammars, view, change)?.end(kept, retried);
        match record.put_change(view, &made)? {
            Put::All => return Ok(recorded),
            Put::Known => return Ok(Recorded::default()),
            // Another writer moved a file on: what was worked out starts from the wrong steps.
            Put::HeadsHadMoved => retried += 1,
        }
    }
}

fn work_out<'r, R: Record, G: Grammars + ?Sized>(
    record: &'r R,
    grammars: &G,
    view: &ViewId,
    change: &Change,
) -> Result<Making<'r, R>, RecordError> {
    let Todo {
        given,
        mut files,
        told_before,
    } = todo(record, view, change)?;
    let mut making = Making::new(record, change.at_unix_ms);
    let mut readies = Readies::new(grammars);
    cut_anew(&mut files, &mut readies, &mut making)?;
    let before: Vec<To> = given.iter().map(|file| before(file)).collect();
    go_on_to(
        &mut files,
        &before,
        Stage::Before,
        &mut readies,
        &mut making,
    )?;
    making.the_change_begins();
    let after: Vec<To> = given.iter().map(|file| To::of(&file.after)).collect();
    go_on_to(
        &mut files,
        &after,
        Stage::Change(change),
        &mut readies,
        &mut making,
    )?;
    making.move_heads(files);
    for step in told_before {
        making.note_too(step, change)?;
    }
    Ok(making)
}

fn before(file: &HandedIn) -> To<'_> {
    match &file.before {
        Before::NotKnown => To::Stays,
        Before::NoFile => To::NoFile,
        Before::Held(bytes) => To::Text(bytes),
    }
}
