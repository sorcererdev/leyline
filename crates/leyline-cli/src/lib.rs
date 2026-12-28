//! The library of the `leyline` binary. It exports one name, [`cli::main`], which the
//! program calls; the rest is the crate's own.

pub mod adapters;
pub mod cli;
pub mod domain;
mod error;
pub mod ports;
pub mod usecases;

// The commands not yet sorted into the layers, and the environment they run in.
mod answer;
mod city;
mod defs;
mod deps;
mod diff;
mod doctor;
mod dupes;
mod env;
mod history_questions;
mod index;
mod lineage;
mod live;
mod question;
mod rename;
mod setup;
mod show;
