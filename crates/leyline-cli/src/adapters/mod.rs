//! The command line's ports over the disk, stderr and the process's environment, and the
//! wiring that opens the repository and the stores.

pub(crate) mod changed_request;
pub(crate) mod city_description;
pub(crate) mod deps_installer;
pub(crate) mod disk_folder;
pub(crate) mod disk_pages;
pub(crate) mod env;
pub(crate) mod found_indexers;
pub(crate) mod grammar_states;
pub(crate) mod half_words;
pub(crate) mod json_text;
pub(crate) mod live;
pub(crate) mod notes_sink;
pub(crate) mod process_environment;
pub(crate) mod rename_write;
pub(crate) mod rows_formatter;
pub(crate) mod sqlite_deps_file;
pub(crate) mod sqlite_store_file;
pub(crate) mod stderr_notes;
pub(crate) mod stdout_lines;
pub(crate) mod system_clock;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod typed_path;
pub(crate) mod typed_revision;
pub(crate) mod watch_notes;
