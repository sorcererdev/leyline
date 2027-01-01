//! The folder of all of a user's records, and which of them a project's is.

mod address;
mod files;
mod git;
mod listing;
mod marks;
mod place;
mod project;
mod working_folder;

pub use listing::Records;
