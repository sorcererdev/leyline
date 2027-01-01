//! The last texts of files under rules of their language that changed since. Nobody edited
//! them, so what the rules make of them is no author's.

use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::cut::{CutText, cut_as};
use super::files::{Definition, File, Now};
use super::making::{Making, Version, Whose};
use super::readies::Readies;
use crate::domain::ids::StepId;
use crate::domain::step::{Cause, Cut, Place};
use crate::error::RecordError;
use crate::ports::record::Record;

/// Brings each file whose last text was cut by other rules to the definitions it has under
/// the present rules. So the matcher is given what the steps stand for, index for index.
pub(super) fn cut_anew<R: Record, G: Grammars + ?Sized>(
    files: &mut [File],
    readies: &mut Readies<G>,
    making: &mut Making<R>,
) -> Result<(), RecordError> {
    for file in files {
        let Some(now) = &file.now else { continue };
        if now.definitions.is_empty() {
            continue;
        }
        let Some(language) = for_path(&file.path) else {
            if now.definitions.len() > 1 {
                file.now = Some(without_definitions(&file.path, now, making)?);
            }
            continue;
        };
        if now.rules == language.data_fingerprint() {
            continue;
        }
        let Some(old) = &file.old else { continue };
        let Some((_, text)) = cut_as(readies, &file.path, old)? else {
            continue;
        };
        file.now = Some(under_these_rules(&file.path, now, &text, making)?);
    }
    Ok(())
}

fn under_these_rules<R: Record>(
    path: &str,
    now: &Now,
    text: &CutText,
    making: &mut Making<R>,
) -> Result<Now, RecordError> {
    let olds = olds(now, text);
    let mut definitions = Vec::with_capacity(text.len());
    for (index, old) in olds.iter().enumerate() {
        let (name, id) = (text.name(index), text.text(index));
        let version = Version {
            place: place(path, name),
            text: Some(id),
            how: text.how(index),
        };
        let step = match old.map(|old| &now.definitions[old]) {
            Some(old) if old.name == name && old.text == id => old.step,
            Some(old) => making.go_on(version, old.step, None, WHOSE),
            None => making.begin(version, None, WHOSE)?,
        };
        definitions.push(Definition {
            step,
            name: name.to_string(),
            text: id,
        });
    }
    let steps: Vec<StepId> = definitions.iter().map(|d| d.step).collect();
    making.put_texts(&text.parts, &steps);
    for (index, old) in now.definitions.iter().enumerate() {
        if !olds.contains(&Some(index)) {
            end(path, old, making)?;
        }
    }
    Ok(Now {
        definitions,
        rules: text.rules,
        ..now.clone()
    })
}

/// The old definition that each new one is: the one of its name, else one of its text.
fn olds(now: &Now, text: &CutText) -> Vec<Option<usize>> {
    let old = |is_it: &dyn Fn(&Definition) -> bool| now.definitions.iter().position(is_it);
    let mut olds: Vec<Option<usize>> = (0..text.len())
        .map(|index| old(&|d| d.name == text.name(index)))
        .collect();
    for index in 0..text.len() {
        if olds[index].is_none() {
            let same_text = |at: &usize| now.definitions[*at].text == text.text(index);
            // The file is itself and nothing in it, also where the texts are the same.
            olds[index] = (1..now.definitions.len())
                .filter(same_text)
                .find(|at| !olds.contains(&Some(*at)));
        }
    }
    olds
}

/// The file as one of no language, which it is by now.
fn without_definitions<R: Record>(
    path: &str,
    now: &Now,
    making: &mut Making<R>,
) -> Result<Now, RecordError> {
    for old in &now.definitions[1..] {
        end(path, old, making)?;
    }
    Ok(Now {
        definitions: now.definitions[..1].to_vec(),
        parsed: true,
        rules: [0; 32],
        ..now.clone()
    })
}

fn end<R: Record>(path: &str, old: &Definition, making: &mut Making<R>) -> Result<(), RecordError> {
    let how: Cut = making.how(old.step)?;
    let version = Version {
        place: place(path, &old.name),
        text: None,
        how,
    };
    making.go_on(version, old.step, None, WHOSE);
    Ok(())
}

const WHOSE: Whose<'static> = Whose::Nobodys(&Cause::CutAnew);

fn place(path: &str, name: &str) -> Place {
    Place {
        path: path.to_string(),
        name: name.to_string(),
    }
}
