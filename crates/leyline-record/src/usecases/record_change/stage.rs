//! One stage of the work: the files go from where they stand to other texts.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use sorcerer_leyline_lang::domain::parsed::ParsedFile;
use sorcerer_leyline_lang::domain::parts::{TextId, one_part};
use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::cut::{CutText, cut, parsed_as, uncut};
use super::files::{Definition, File, Now};
use super::links::{From, Linked, NewText, Old, link};
use super::making::{Copied, Making, Version, Whose};
use super::readies::Readies;
use crate::domain::author::Author;
use crate::domain::change::Change;
use crate::domain::ids::{AuthorId, StepId};
use crate::domain::step::{Cause, Certainty, Place};
use crate::error::RecordError;
use crate::ports::record::Record;

#[derive(Clone, Copy)]
pub(super) enum Stage<'c> {
    /// To what the files held when the change began: nobody is said to have written it.
    Before,
    /// To what the change made of them.
    Change(&'c Change),
}

/// What a stage makes of one file.
#[derive(Clone, Copy)]
pub(super) enum To<'s> {
    Text(&'s [u8]),
    NoFile,
    /// It is left as it stands.
    Stays,
}

impl<'s> To<'s> {
    pub fn of(text: &'s Option<Vec<u8>>) -> To<'s> {
        text.as_deref().map_or(To::NoFile, To::Text)
    }

    fn bytes(self) -> &'s [u8] {
        match self {
            To::Text(bytes) => bytes,
            To::NoFile | To::Stays => &[],
        }
    }
}

/// The last texts of files that are cut anew or gone, where they can be read.
type Olds<'f> = Vec<(usize, ParsedFile<'f>)>;

/// What becomes of the files whose text is another.
#[derive(Default)]
struct Sorted<'s> {
    /// Cut at their definitions.
    cut: Vec<NewText<'s>>,
    /// Kept whole: the file and its bytes.
    kept_whole: Vec<(usize, &'s [u8])>,
    /// Kept whole and gone from another path in the same stage, which comes second.
    moved: Vec<(usize, usize)>,
    /// Gone, and not moved.
    gone: BTreeSet<usize>,
}

/// Takes each of `files` on to what `texts` says of it, one for each.
pub(super) fn go_on_to<R: Record, G: Grammars + ?Sized>(
    files: &mut [File],
    texts: &[To],
    stage: Stage,
    readies: &mut Readies<G>,
    making: &mut Making<R>,
) -> Result<(), RecordError> {
    let (sorted, olds) = sort(files, texts, readies)?;
    let ended = ended(files, &sorted);
    let (mut linked, mut gone) = link(files, olds, sorted.cut, &ended);
    // A file whose text was never cut is one definition all the same.
    let uncut = sorted.gone.iter().filter(|&file| !ended.contains(file));
    gone.extend(uncut.map(|&file| (file, 0)));
    let renamed = link_the_renamed(files, &mut linked, &mut gone);
    let mut work = Work {
        files,
        stage,
        making,
        renamed,
        asked: BTreeMap::new(),
        now: BTreeMap::new(),
        old: BTreeMap::new(),
    };
    for new in linked {
        let bytes = texts[new.file].bytes();
        work.go_on_cut(new, bytes)?;
    }
    for (file, bytes) in sorted.kept_whole {
        work.go_on_whole(file, bytes)?;
    }
    for (to, from) in sorted.moved {
        work.move_whole(to, from, texts[to].bytes())?;
    }
    for old in gone {
        work.end(old, sorted.gone.contains(&old.0))?;
    }
    // What is gone and has no step that says so went on at another path.
    for &file in &sorted.gone {
        work.went_elsewhere(file);
    }
    work.done();
    Ok(())
}

/// The texts that differ from what the files have, each with what it is cut into and, to
/// match it against, the last text of its file. To parse is most of the work of a small
/// change, so the two are parsed side by side, once the languages of both are ready.
fn sort<'f, 's, G: Grammars + ?Sized>(
    files: &'f [File],
    texts: &[To<'s>],
    readies: &mut Readies<G>,
) -> Result<(Sorted<'s>, Olds<'f>), RecordError> {
    let differ = |(at, to): (usize, &To<'s>)| {
        let text = match *to {
            To::Stays => return None,
            To::NoFile => None,
            To::Text(bytes) => Some(bytes),
        };
        (files[at].text() != text.map(TextId::of)).then_some((at, text))
    };
    let differ: Vec<(usize, Option<&'s [u8]>)> =
        texts.iter().enumerate().filter_map(differ).collect();
    let differ = ready_each(files, differ, readies)?;
    let both = |&(at, text, new, old): &Readied<'s>| {
        let new = || text.zip(new).and_then(|(text, ready)| cut(ready, text));
        let (new, old) = rayon::join(new, || old.and_then(|ready| old_code(&files[at], ready)));
        (at, text, new, old)
    };
    let mut sorted = Sorted::default();
    let mut olds = Vec::new();
    for (at, bytes, new, old) in differ.par_iter().map(both).collect::<Vec<_>>() {
        match (bytes, new) {
            (None, _) => {
                sorted.gone.insert(at);
            }
            (_, Some((parsed, text))) => sorted.cut.push(NewText {
                file: at,
                text,
                parsed,
            }),
            // Its definitions stay where they are, so the last text is not matched.
            (Some(bytes), None) => {
                sorted.kept_whole.push((at, bytes));
                continue;
            }
        }
        olds.extend(old.map(|old| (at, old)));
    }
    find_the_moved(files, &mut sorted);
    olds.retain(|(at, _)| sorted.gone.contains(at) || sorted.cut.iter().any(|new| new.file == *at));
    Ok((sorted, olds))
}

/// A file whose text differs, with that text, and the languages ready for the new text and
/// for the last one where each is parsed.
type Readied<'s> = (
    usize,
    Option<&'s [u8]>,
    Option<&'static Ready>,
    Option<&'static Ready>,
);

/// The languages of the texts that [`sort`] parses, and of no other, made ready one after
/// another before it parses any: a grammar that cannot be had fails the stage.
fn ready_each<'s, G: Grammars + ?Sized>(
    files: &[File],
    differ: Vec<(usize, Option<&'s [u8]>)>,
    readies: &mut Readies<G>,
) -> Result<Vec<Readied<'s>>, RecordError> {
    let mut readied = Vec::with_capacity(differ.len());
    for (at, text) in differ {
        let path = &files[at].path;
        let mut ready = |text: Option<&[u8]>| match text.and_then(|text| parsed_as(path, text)) {
            Some(language) => readies.ready(language).map(Some),
            None => Ok(None),
        };
        let new = ready(text)?;
        let old = ready(last_cut(&files[at]))?;
        readied.push((at, text, new, old));
    }
    Ok(readied)
}

/// The last text of a file that was cut, where it can be read: matched against the new one.
fn last_cut(file: &File) -> Option<&[u8]> {
    let now = file.now.as_ref()?;
    file.old.as_deref().filter(|_| !now.definitions.is_empty())
}

/// The last text of a file that was cut, parsed in its language made ready, if it is cut as
/// it was then.
fn old_code<'f>(file: &'f File, ready: &'static Ready) -> Option<ParsedFile<'f>> {
    let (parsed, text) = cut(ready, last_cut(file)?)?;
    file.now.as_ref()?.is_cut_as(&text).then_some(parsed)
}

/// The matcher follows files with definitions. One kept whole moved if its very text is gone
/// from another path.
fn find_the_moved(files: &[File], sorted: &mut Sorted) {
    for (to, bytes) in std::mem::take(&mut sorted.kept_whole) {
        let id = Some(TextId::of(bytes));
        let is_new = files[to].text().is_none();
        let gone = sorted.gone.iter().copied().filter(|_| is_new);
        match gone.clone().find(|&at| files[at].text() == id) {
            Some(from) => {
                sorted.gone.remove(&from);
                sorted.moved.push((to, from));
            }
            None => sorted.kept_whole.push((to, bytes)),
        }
    }
}

/// Links each new file that is cut to one that is gone and has its very text, where the
/// matcher found none: it does not follow a file from one language, or from none, to
/// another. Gives the files so linked, each with the one it was.
fn link_the_renamed(
    files: &[File],
    linked: &mut [Linked],
    gone: &mut Vec<Old>,
) -> BTreeMap<usize, usize> {
    let mut renamed = BTreeMap::new();
    for Linked { file, text, from } in linked {
        let is_new = files[*file].text().is_none() && matches!(from[0], From::Begins { .. });
        let has_its_text =
            |&(at, index): &Old| index == 0 && files[at].text() == Some(text.text(0));
        if let Some(place) = gone.iter().position(has_its_text).filter(|_| is_new) {
            let old = gone.remove(place);
            from[0] = From::GoesOn { old, guess: None };
            renamed.insert(*file, old.0);
        }
    }
    renamed
}

/// The files that have definitions to go on from: a text that does not parse leaves those
/// of its file where they are.
fn ended(files: &[File], sorted: &Sorted) -> BTreeSet<usize> {
    let has_definitions = |at: &usize| {
        let now = files[*at].now.as_ref();
        now.is_some_and(|now| !now.definitions.is_empty())
    };
    let cut = sorted.cut.iter().map(|new| new.file);
    cut.chain(sorted.gone.iter().copied())
        .filter(has_definitions)
        .collect()
}

/// The definitions of a file of no language: itself.
fn file_alone(step: StepId, text: TextId) -> Vec<Definition> {
    vec![Definition {
        step,
        name: String::new(),
        text,
    }]
}

struct Work<'w, 'r, 'c, R> {
    /// As they stood when the stage began.
    files: &'w mut [File],
    stage: Stage<'c>,
    making: &'w mut Making<'r, R>,
    /// The files that a language cuts now and another, or none, before: each with the one it
    /// was, at another path and with the same text.
    renamed: BTreeMap<usize, usize>,
    /// Whether an author came to all steps of a file since another. The answer is
    /// the same for each definition in it.
    asked: BTreeMap<(AuthorId, usize, Option<StepId>), bool>,
    /// Where each file stands that this stage moved.
    now: BTreeMap<usize, Now>,
    /// What [`File::old`] is to be, where it is another.
    old: BTreeMap<usize, Vec<u8>>,
}

impl<'c, R: Record> Work<'_, '_, 'c, R> {
    /// Whose what the stage does to a file is.
    fn whose(&self, file: usize) -> Whose<'c> {
        let File {
            is_claimed, now, ..
        } = &self.files[file];
        match self.stage {
            Stage::Change(change) if *is_claimed => Whose::Given(&change.author, &change.cause),
            _ if now.is_none() => Whose::Nobodys(&Cause::FirstSeen),
            _ => Whose::Nobodys(&Cause::FromTheDisk),
        }
    }

    /// Whose a new step is of a definition in a file, which goes on from one in `old` if
    /// that is another file. While a file is not cut nobody says which change made what in
    /// it: so it is the author's only if all those changes were.
    fn whose_in(&mut self, file: usize, old: Option<usize>) -> Result<Whose<'c>, RecordError> {
        let whose = self.whose(file);
        let (author, _) = whose.author_and_cause();
        for file in [Some(file), old].into_iter().flatten() {
            let now = self.files[file].now.as_ref();
            let last_cut = now.and_then(|now| now.definitions.first());
            let last_cut = last_cut.map(|file| file.step);
            if !self.is_all_by(author, file, last_cut)? {
                return Ok(Whose::Nobodys(&Cause::WhileUncut));
            }
        }
        Ok(whose)
    }

    fn is_all_by(
        &mut self,
        author: &Author,
        file: usize,
        since: Option<StepId>,
    ) -> Result<bool, RecordError> {
        let asked = (author.id(), file, since);
        if let Some(answer) = self.asked.get(&asked) {
            return Ok(*answer);
        }
        let last = match &self.files[file].now {
            Some(now) if now.text.is_some() => now.file,
            _ => return Ok(true),
        };
        let answer = self.making.is_all_by(author, last, since)?;
        self.asked.insert(asked, answer);
        Ok(answer)
    }

    /// Whose the first step of a definition is. In a file that was renamed all of it was
    /// there before, and only the file's own steps say by whom.
    fn whose_new(&mut self, file: usize) -> Result<Whose<'c>, RecordError> {
        let whose = self.whose_in(file, None)?;
        let Some(&was) = self.renamed.get(&file) else {
            return Ok(whose);
        };
        let (author, _) = whose.author_and_cause();
        Ok(match self.is_all_by(author, was, None)? {
            true => whose,
            false => Whose::Nobodys(&Cause::WhileUncut),
        })
    }

    fn place(&self, file: usize, name: &str) -> Place {
        Place {
            path: self.files[file].path.clone(),
            name: name.to_string(),
        }
    }

    fn step(&self, (file, index): Old) -> StepId {
        let step = self.files[file].step(index);
        step.expect("a link is to a definition that is there")
    }

    fn go_on_cut(&mut self, new: Linked, bytes: &[u8]) -> Result<(), RecordError> {
        let Linked { file, text, from } = new;
        let elsewhere = self.has_its_text(file, text.text(0))?;
        let mut definitions = Vec::with_capacity(text.len());
        for (index, from) in from.into_iter().enumerate() {
            let step = match from {
                From::GoesOn { old, guess } => self.go_on(file, &text, index, old, guess)?,
                From::Begins { copied } => {
                    let copied = match copied {
                        Some(old) => Some(Copied {
                            from: self.step(old),
                            certainty: Certainty::Sure,
                        }),
                        None => self.copied_at(
                            elsewhere.as_deref(),
                            text.name(index),
                            text.text(index),
                        )?,
                    };
                    self.begin(file, &text, index, copied)?
                }
            };
            definitions.push(Definition {
                step,
                name: text.name(index).to_string(),
                text: text.text(index),
            });
        }
        let steps: Vec<StepId> = definitions.iter().map(|d| d.step).collect();
        self.making.put_texts(&text.parts, &steps);
        self.old.insert(file, bytes.to_vec());
        let now = Now {
            file: steps[0],
            text: Some(text.text(0)),
            is_elsewhere: false,
            definitions,
            parsed: true,
            rules: text.rules,
        };
        self.now.insert(file, now);
        Ok(())
    }

    /// The path of a file that has, or had, the very text that a new one gets. The new one is
    /// then it, moved or copied, though the change does not say so: maybe another told of
    /// half of the move first. Not of a file that is first seen: it was there all along, and
    /// which of two was opened first says nothing.
    fn has_its_text(&self, file: usize, text: TextId) -> Result<Option<String>, RecordError> {
        let is_first_seen = matches!(self.whose(file), Whose::Nobodys(Cause::FirstSeen));
        if is_first_seen || self.files[file].text().is_some() || text == TextId::of(b"") {
            return Ok(None);
        }
        let there = self.making.file_elsewhere(&text, &self.files[file].path)?;
        Ok(there.map(|said| said.place.path))
    }

    /// The same definition in the file at the path `elsewhere`, which has the same text.
    fn copied_at(
        &self,
        elsewhere: Option<&str>,
        name: &str,
        text: TextId,
    ) -> Result<Option<Copied>, RecordError> {
        let Some(path) = elsewhere else {
            return Ok(None);
        };
        let place = Place {
            path: path.to_string(),
            name: name.to_string(),
        };
        let there = self.making.newest_at(&place, Some(&text))?;
        Ok(there.map(|said| Copied {
            from: said.step,
            certainty: Certainty::Guessed,
        }))
    }

    /// The step of a definition that goes on: its last one if nothing of it is new.
    fn go_on(
        &mut self,
        file: usize,
        text: &CutText,
        index: usize,
        old: Old,
        guess: Option<f64>,
    ) -> Result<StepId, RecordError> {
        let from = self.step(old);
        let is_as_it_was = old.0 == file && self.is_at(old, text.name(index), text.text(index));
        if is_as_it_was {
            return Ok(from);
        }
        let whose = match index {
            0 => self.whose(file),
            _ => self.whose_in(file, Some(old.0))?,
        };
        let version = self.version(file, text, index);
        Ok(self.making.go_on(version, from, guess, whose))
    }

    fn is_at(&self, (file, index): Old, name: &str, text: TextId) -> bool {
        let Some(now) = &self.files[file].now else {
            return false;
        };
        match index {
            0 => name.is_empty() && now.text == Some(text),
            _ => now.definitions[index].name == name && now.definitions[index].text == text,
        }
    }

    fn version(&self, file: usize, text: &CutText, index: usize) -> Version {
        Version {
            place: self.place(file, text.name(index)),
            text: Some(text.text(index)),
            how: text.how(index),
        }
    }

    fn begin(
        &mut self,
        file: usize,
        text: &CutText,
        index: usize,
        copied: Option<Copied>,
    ) -> Result<StepId, RecordError> {
        let version = self.version(file, text, index);
        // A file is there from its first text on, also while none of them parsed.
        let there = self.files[file].step(0).filter(|_| index == 0);
        if let Some(from) = there {
            return Ok(self.making.go_on(version, from, None, self.whose(file)));
        }
        let whose = match index {
            0 => self.whose(file),
            _ => self.whose_new(file)?,
        };
        self.begin_at(version, copied, whose)
    }

    fn begin_at(
        &mut self,
        version: Version,
        copied: Option<Copied>,
        whose: Whose,
    ) -> Result<StepId, RecordError> {
        // A folder new to the record may hold what another folder of the project had: the
        // same text at the same place is the step that is there.
        if matches!(whose, Whose::Nobodys(Cause::FirstSeen))
            && let Some(there) = self
                .making
                .newest_at(&version.place, version.text.as_ref())?
        {
            return Ok(there.step);
        }
        self.making.begin(version, copied, whose)
    }

    /// A step for the file alone.
    fn go_on_whole(&mut self, file: usize, bytes: &[u8]) -> Result<(), RecordError> {
        let path = self.files[file].path.clone();
        let parts = one_part(bytes);
        let text = parts.parts[0].text;
        let version = Version {
            place: self.place(file, ""),
            text: Some(text),
            how: uncut(&path),
        };
        let whose = self.whose(file);
        let step = match self.files[file].step(0) {
            Some(from) => self.making.go_on(version, from, None, whose),
            None => {
                let elsewhere = self.has_its_text(file, text)?;
                let copied = self.copied_at(elsewhere.as_deref(), "", text)?;
                self.begin_at(version, copied, whose)?
            }
        };
        self.making.put_texts(&parts, &[step]);
        let definitions = match &self.files[file].now {
            _ if for_path(&path).is_none() => file_alone(step, text),
            Some(now) => now.definitions.clone(),
            None => Vec::new(),
        };
        if definitions.is_empty() {
            self.old.insert(file, bytes.to_vec());
        }
        let rules = match &self.files[file].now {
            Some(now) if !definitions.is_empty() => now.rules,
            _ => [0; 32],
        };
        let now = Now {
            file: step,
            text: Some(text),
            is_elsewhere: false,
            definitions,
            parsed: for_path(&path).is_none(),
            rules,
        };
        self.now.insert(file, now);
        Ok(())
    }

    /// A file kept whole that is at another path now. While it does not parse it takes the
    /// definitions it had with it, unless its new path is of no language.
    fn move_whole(&mut self, to: usize, from: usize, bytes: &[u8]) -> Result<(), RecordError> {
        let Some(old) = self.files[from].now.clone() else {
            return Ok(());
        };
        let is_code = |file: usize| for_path(&self.files[file].path).is_some();
        let (was_code, is_code) = (is_code(from), is_code(to));
        let file = self.move_one(to, old.file, "", old.text)?;
        let mut definitions = Vec::new();
        for (index, mut definition) in old.definitions.into_iter().enumerate() {
            match (index, was_code && is_code) {
                (0, false) => {}
                (_, false) => self.end((from, index), false)?,
                (0, true) if definition.step == old.file => definition.step = file,
                // The text that the file had when it was cut last: it is at no other place.
                (0, true) => {}
                (_, true) => {
                    let Definition { step, name, text } = &definition;
                    definition.step = self.move_one(to, *step, name, Some(*text))?;
                }
            }
            if was_code && is_code {
                definitions.push(definition);
            }
        }
        if !is_code {
            definitions = file_alone(file, TextId::of(bytes));
        }
        let old_text = match definitions.is_empty() {
            true => Some(bytes.to_vec()),
            false => self.files[from].old.clone(),
        };
        self.old.extend(old_text.map(|old| (to, old)));
        let now = Now {
            file,
            definitions,
            parsed: !is_code,
            ..old
        };
        self.went_elsewhere(from);
        self.now.insert(to, now);
        Ok(())
    }

    fn move_one(
        &mut self,
        to: usize,
        step: StepId,
        name: &str,
        text: Option<TextId>,
    ) -> Result<StepId, RecordError> {
        let version = Version {
            place: self.place(to, name),
            text,
            how: match name {
                "" => uncut(&self.files[to].path),
                _ => self.making.how(step)?,
            },
        };
        Ok(self.making.go_on(version, step, None, self.whose(to)))
    }

    /// Has the path of a file that is there no more say so, unless a step does.
    fn went_elsewhere(&mut self, file: usize) {
        let last = self.files[file].now.as_ref().map(|now| now.file);
        if let Some(last) = last {
            let now = self.now.entry(file);
            now.or_insert(Now::no_file(last, true));
        }
    }

    /// Says that a definition is gone. A file is only gone if there is none at its path.
    fn end(&mut self, (file, index): Old, file_is_gone: bool) -> Result<(), RecordError> {
        if index == 0 && !file_is_gone {
            return Ok(());
        }
        let from = self.step((file, index));
        let name = match (&self.files[file].now, index) {
            (Some(now), 1..) => now.definitions[index].name.as_str(),
            _ => "",
        };
        let version = Version {
            place: self.place(file, name),
            text: None,
            how: self.making.how(from)?,
        };
        let whose = match index {
            0 => self.whose(file),
            _ => self.whose_in(file, None)?,
        };
        let step = self.making.go_on(version, from, None, whose);
        if index == 0 {
            self.now.insert(file, Now::no_file(step, false));
        }
        Ok(())
    }

    fn done(self) {
        for (file, now) in self.now {
            self.files[file].now = Some(now);
        }
        for (file, old) in self.old {
            self.files[file].old = Some(old);
        }
    }
}
