//! Keeping the machine's own configuration from a child: its home, and git's global and
//! system configuration.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sorcerer_leyline_platform::testing;

/// An empty file, one for the whole test process, to name as git's global and system
/// configuration (`GIT_CONFIG_GLOBAL`, `GIT_CONFIG_SYSTEM`): git then reads none of the
/// machine's. The same on every system.
pub fn empty_git_config() -> PathBuf {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        let file = std::env::temp_dir().join(format!(
            "leyline-tests-empty-git-config-{}",
            std::process::id()
        ));
        std::fs::write(&file, "").unwrap();
        file
    })
    .clone()
}

/// The variables that keep the machine's configuration from a child: `home` as the
/// user's home ([`testing::user_home_vars`]), `XDG_CONFIG_HOME` in it, so that no global
/// excludes file, attribute or line-ending setting is read, and git's global and system
/// configuration the [`empty_git_config`].
pub fn no_machine_config(home: &Path) -> Vec<(&'static str, OsString)> {
    let git_config = empty_git_config().into_os_string();
    let mut env = testing::user_home_vars(home);
    env.extend([
        ("XDG_CONFIG_HOME", home.join("xdg").into_os_string()),
        ("GIT_CONFIG_GLOBAL", git_config.clone()),
        ("GIT_CONFIG_SYSTEM", git_config),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
    ]);
    env
}
