//! The command line: the arguments, the dispatch, the failures and the text of answers.

pub(crate) mod args;
pub(crate) mod changed;
pub(crate) mod city;
pub(crate) mod defs;
pub(crate) mod deps_words;
pub(crate) mod diff;
pub(crate) mod doctor;
pub(crate) mod dupes;
pub(crate) mod failure;
pub(crate) mod format;
pub(crate) mod history_questions;
pub(crate) mod index;
pub(crate) mod lineage;
pub(crate) mod question;
pub(crate) mod rename;
pub(crate) mod render;
pub(crate) mod run;
pub(crate) mod setup;
pub(crate) mod show;
pub(crate) mod status_line;

pub use run::main;
