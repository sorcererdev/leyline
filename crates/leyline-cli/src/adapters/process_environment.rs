//! The process's own environment.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::ports::environment::Environment;

/// The variables this process was started with, read each time they are asked for.
pub(crate) struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn var(&self, name: &str) -> Option<OsString> {
        std::env::var_os(name)
    }

    fn user_folder(&self) -> Option<PathBuf> {
        sorcerer_leyline_deps::home(&|name: &str| self.var(name))
    }
}
