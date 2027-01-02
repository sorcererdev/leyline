//! The user's own folders, read from the environment the caller passes in.
//!
//! The environment is a closure, so a test can give any environment without touching the
//! process's own. A variable that is unset or empty tells nothing.

use std::ffi::OsString;
use std::path::PathBuf;

/// What the environment says about a name: its value when set and not empty.
fn set(env: &dyn Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    env(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The user's home folder, as given and not checked further (git does the same).
///
/// On Unix this is `HOME` when set and not empty. On Windows it is `HOME` when set and not
/// empty, else `%USERPROFILE%` when set and not empty. `None` when none is given.
///
/// Example: with `HOME=/home/ann`, it is `/home/ann`.
pub fn user_home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    set(env, "HOME").or_else(|| user_profile(env))
}

#[cfg(windows)]
fn user_profile(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    set(env, "USERPROFILE")
}

#[cfg(not(windows))]
fn user_profile(_env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    None
}

/// The folder for what can be rebuilt, such as a user's caches; `None` when the environment
/// names none. It is the monorepo core's answer (`sorcerer_core`'s function of the same name)
/// to the variables Leyline lets through.
///
/// On every Unix system, macOS and Linux alike, it is `XDG_CACHE_HOME`, else `.cache` under
/// `HOME`. On Windows it is `%LOCALAPPDATA%`. Where the folder is, and that values are text
/// only (one that is not UTF-8 tells nothing), are the core's rules. Leyline's own are that
/// a variable which is empty or a relative path tells nothing: each of `XDG_CACHE_HOME`,
/// `HOME` and `LOCALAPPDATA` reaches the core only when it is set, not empty, UTF-8 and
/// absolute.
///
/// Example: on Linux or macOS with only `HOME=/home/ann` set, it is `/home/ann/.cache`.
pub fn user_cache_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let core_env = ["XDG_CACHE_HOME", "HOME", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(|name| {
            let value = set(env, name).filter(|p| p.is_absolute())?;
            Some((name, value.into_os_string().into_string().ok()?))
        })
        .fold(
            sorcerer_core::adapters::env::MapEnv::default(),
            |core_env, (name, value)| core_env.var_set(name, &value),
        );
    sorcerer_core::adapters::platform::dirs::user_cache_dir(&core_env)
}

/// The folder for what programs keep for a user and cannot make again; `None` when the
/// environment names none. A variable that is unset, empty or relative tells nothing.
///
/// On macOS it is `Library/Application Support` under the home, which must be absolute
/// (`XDG_DATA_HOME` is not read there). On other Unix systems it is `XDG_DATA_HOME` when
/// absolute, else `.local/share` under an absolute home. On Windows it is `%LOCALAPPDATA%`
/// when absolute: for a value that is text (UTF-8), the same folder as [`user_cache_dir`], as
/// Windows has no other that stays on the machine. A value that is not UTF-8 gives a data
/// folder and no cache folder.
///
/// Example: on Linux with only `HOME=/home/ann` set, it is `/home/ann/.local/share`.
pub fn user_data_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    data_dir(env)
}

#[cfg(windows)]
fn data_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    set(env, "LOCALAPPDATA").filter(|p| p.is_absolute())
}

#[cfg(target_os = "macos")]
fn data_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let home = user_home(env).filter(|h| h.is_absolute())?;
    Some(home.join("Library").join("Application Support"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn data_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    match set(env, "XDG_DATA_HOME").filter(|x| x.is_absolute()) {
        Some(xdg) => Some(xdg),
        None => {
            let home = user_home(env).filter(|h| h.is_absolute())?;
            Some(home.join(".local").join("share"))
        }
    }
}

/// The folder where git looks for its own files (such as `git/ignore`), the same on every
/// system; `None` when the environment names none.
///
/// On Unix and on Windows it is `XDG_CONFIG_HOME` when set and not empty, else `.config`
/// under [`user_home`]. It is not where Windows keeps a user's settings (`%APPDATA%`): git
/// does not look there.
///
/// Example: with only `HOME=/home/ann` set, it is `/home/ann/.config`.
pub fn git_config_home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    set(env, "XDG_CONFIG_HOME").or_else(|| user_home(env).map(|h| h.join(".config")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    /// The environment holding `pairs`, whose values need not be text.
    fn os_vars(pairs: &[(&str, &OsStr)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(String, OsString)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_os_string()))
            .collect();
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let pairs: Vec<(&str, &OsStr)> = pairs.iter().map(|(k, v)| (*k, OsStr::new(v))).collect();
        os_vars(&pairs)
    }

    fn p(text: &str) -> Option<PathBuf> {
        Some(PathBuf::from(text))
    }

    #[test]
    fn user_home_table() {
        assert_eq!(user_home(&vars(&[])), None);
        assert_eq!(user_home(&vars(&[("HOME", "")])), None);
        assert_eq!(user_home(&vars(&[("HOME", "/h")])), p("/h"));
        // Not checked for being absolute.
        assert_eq!(user_home(&vars(&[("HOME", "rel")])), p("rel"));
    }

    #[cfg(not(windows))]
    #[test]
    fn user_home_ignores_userprofile_off_windows() {
        assert_eq!(user_home(&vars(&[("USERPROFILE", "/u")])), None);
    }

    #[cfg(windows)]
    #[test]
    fn user_home_falls_back_to_userprofile() {
        let profile = r"C:\Users\ann";
        assert_eq!(user_home(&vars(&[("USERPROFILE", profile)])), p(profile));
        assert_eq!(
            user_home(&vars(&[("HOME", r"C:\h"), ("USERPROFILE", profile)])),
            p(r"C:\h")
        );
        assert_eq!(
            user_home(&vars(&[("HOME", ""), ("USERPROFILE", profile)])),
            p(profile)
        );
        assert_eq!(user_home(&vars(&[("USERPROFILE", "")])), None);
    }

    #[test]
    fn git_config_home_table() {
        assert_eq!(git_config_home(&vars(&[])), None);
        assert_eq!(git_config_home(&vars(&[("HOME", "")])), None);
        assert_eq!(git_config_home(&vars(&[("XDG_CONFIG_HOME", "")])), None);
        assert_eq!(
            git_config_home(&vars(&[("HOME", "/h")])),
            Some(PathBuf::from("/h").join(".config"))
        );
        // A relative home is answered, as git does.
        assert_eq!(
            git_config_home(&vars(&[("HOME", "rel")])),
            Some(PathBuf::from("rel").join(".config"))
        );
        assert_eq!(
            git_config_home(&vars(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
            p("/x")
        );
        // Taken as given, even relative.
        assert_eq!(
            git_config_home(&vars(&[("XDG_CONFIG_HOME", "rel"), ("HOME", "/h")])),
            p("rel")
        );
        assert_eq!(
            git_config_home(&vars(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")])),
            Some(PathBuf::from("/h").join(".config"))
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn user_cache_dir_table() {
        let cache = PathBuf::from("/h").join(".cache");
        assert_eq!(user_cache_dir(&vars(&[])), None);
        assert_eq!(user_cache_dir(&vars(&[("HOME", "")])), None);
        assert_eq!(user_cache_dir(&vars(&[("HOME", "rel")])), None);
        assert_eq!(
            user_cache_dir(&vars(&[("HOME", "/h")])),
            Some(cache.clone())
        );
        assert_eq!(
            user_cache_dir(&vars(&[("HOME", "/h"), ("XDG_CACHE_HOME", "/x")])),
            p("/x")
        );
        assert_eq!(user_cache_dir(&vars(&[("XDG_CACHE_HOME", "/x")])), p("/x"));
        for xdg in ["", "relative"] {
            assert_eq!(
                user_cache_dir(&vars(&[("HOME", "/h"), ("XDG_CACHE_HOME", xdg)])),
                Some(cache.clone())
            );
            assert_eq!(user_cache_dir(&vars(&[("XDG_CACHE_HOME", xdg)])), None);
        }
        assert_eq!(
            user_cache_dir(&vars(&[("HOME", "rel"), ("XDG_CACHE_HOME", "/x")])),
            p("/x")
        );
        // A home that is not UTF-8 tells nothing; a valid XDG_CACHE_HOME beside it is read.
        let odd = PathBuf::from("/h").join(crate::testing::name_not_utf8());
        assert_eq!(user_cache_dir(&os_vars(&[("HOME", odd.as_os_str())])), None);
        assert_eq!(
            user_cache_dir(&os_vars(&[
                ("HOME", odd.as_os_str()),
                ("XDG_CACHE_HOME", OsStr::new("/x"))
            ])),
            p("/x")
        );
        // The mirror: a cache variable that is not UTF-8 tells nothing; HOME beside it is read.
        assert_eq!(
            user_cache_dir(&os_vars(&[
                ("XDG_CACHE_HOME", odd.as_os_str()),
                ("HOME", OsStr::new("/h"))
            ])),
            Some(cache)
        );
    }

    #[cfg(windows)]
    #[test]
    fn user_cache_dir_table() {
        let local = r"C:\Users\ann\AppData\Local";
        assert_eq!(user_cache_dir(&vars(&[])), None);
        assert_eq!(user_cache_dir(&vars(&[("LOCALAPPDATA", "")])), None);
        assert_eq!(user_cache_dir(&vars(&[("LOCALAPPDATA", "rel")])), None);
        assert_eq!(user_cache_dir(&vars(&[("LOCALAPPDATA", local)])), p(local));
        // Neither HOME nor XDG_CACHE_HOME is read.
        assert_eq!(
            user_cache_dir(&vars(&[("HOME", r"C:\h"), ("XDG_CACHE_HOME", r"C:\x")])),
            None
        );
        assert_eq!(
            user_cache_dir(&vars(&[("USERPROFILE", r"C:\Users\ann")])),
            None
        );
        // A LOCALAPPDATA that is not UTF-8 tells nothing.
        let odd = PathBuf::from(local).join(crate::testing::name_not_utf8());
        assert_eq!(
            user_cache_dir(&os_vars(&[("LOCALAPPDATA", odd.as_os_str())])),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn user_data_dir_table() {
        let data = p("/h/Library/Application Support");
        assert_eq!(user_data_dir(&vars(&[])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "")])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "rel")])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "/h")])), data);
        // XDG_DATA_HOME is not read on macOS.
        let both = [("HOME", "/h"), ("XDG_DATA_HOME", "/x")];
        assert_eq!(user_data_dir(&vars(&both)), data);
        assert_eq!(user_data_dir(&vars(&both[1..])), None);
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn user_data_dir_table() {
        let data = p("/h/.local/share");
        assert_eq!(user_data_dir(&vars(&[])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "")])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "rel")])), None);
        assert_eq!(user_data_dir(&vars(&[("HOME", "/h")])), data);
        assert_eq!(user_data_dir(&vars(&[("XDG_DATA_HOME", "/x")])), p("/x"));
        for xdg in ["", "relative"] {
            let both = [("HOME", "/h"), ("XDG_DATA_HOME", xdg)];
            assert_eq!(user_data_dir(&vars(&both)), data);
            assert_eq!(user_data_dir(&vars(&both[1..])), None);
        }
    }

    #[cfg(windows)]
    #[test]
    fn user_data_dir_table() {
        let local = r"C:\Users\ann\AppData\Local";
        assert_eq!(user_data_dir(&vars(&[])), None);
        assert_eq!(user_data_dir(&vars(&[("LOCALAPPDATA", "rel")])), None);
        assert_eq!(user_data_dir(&vars(&[("LOCALAPPDATA", local)])), p(local));
        assert_eq!(user_data_dir(&vars(&[("HOME", r"C:\h")])), None);
    }
}
