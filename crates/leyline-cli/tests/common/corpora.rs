//! Helpers of the tests that run on the real corpora, pinned by
//! `scripts/fetch-corpora.sh`: where a clone is, where expected files are blessed, and
//! where a test may write.

use std::path::{Path, PathBuf};

use sorcerer_leyline_platform::paths;

pub const OLIFANT_COMMIT: &str = "ea15e113f825e8219918bd155ea30e1372ee0e2f";
pub const HTTPX_COMMIT: &str = "26d48e0634e6ee9cdc0533996db289ce4b430177";
/// This repository's own history, cloned from the checkout the script runs in.
pub const MONTJOIE_COMMIT: &str = "5b83f47183284a5484ad04221995c214d8865607";

/// Regenerate an expected file instead of comparing: `LEYLINE_BLESS=1` (exactly `1`).
pub const BLESS: &str = "LEYLINE_BLESS";

/// Whether expected files are to be regenerated.
pub fn blessing() -> bool {
    std::env::var_os(BLESS).is_some_and(|v| v == "1")
}

/// The workspace's `target/` directory.
pub fn target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target")
}

/// The user's folder (`LEYLINE_HOME`) for every run of the binary on a corpus: a
/// folder under `target/` that nothing writes to, so that a copy of an indexer
/// installed on the machine by `leyline setup` is never found.
pub fn corpus_home() -> PathBuf {
    target_dir().join("corpus-tests-home")
}

/// The clone of a corpus, which must be there.
pub fn corpus(name: &str) -> PathBuf {
    let dir = target_dir().join("corpora").join(name);
    assert!(
        dir.join(".git").exists(),
        "{} is missing: run scripts/fetch-corpora.sh",
        dir.display()
    );
    dir
}

/// `path` made absolute, with `.` and `..` resolved, checked to lie under the
/// workspace's `target/`; panics otherwise. Symbolic links are resolved for the part
/// that exists.
pub fn under_target(what: &str, path: &Path) -> PathBuf {
    let target = paths::canonical(&target_dir()).expect("the workspace target/ directory");
    let mut abs = std::env::current_dir().unwrap();
    for part in path.components() {
        use std::path::Component::*;
        match part {
            Prefix(_) => abs = PathBuf::from(part.as_os_str()),
            // A root after a prefix keeps the prefix (`C:` and `\` are `C:\`).
            RootDir => abs.push(part.as_os_str()),
            CurDir => {}
            ParentDir => {
                abs.pop();
            }
            Normal(p) => abs.push(p),
        }
    }
    let mut tail = Vec::new();
    let mut head = abs.clone();
    while !head.exists() {
        tail.push(head.file_name().expect("a path with a name").to_owned());
        head.pop();
    }
    let mut resolved = paths::canonical(&head).unwrap();
    resolved.extend(tail.iter().rev());
    assert!(
        resolved.starts_with(&target),
        "{what} must be under {}, but is {}",
        target.display(),
        resolved.display()
    );
    resolved
}

/// A directory named by an environment variable, under `target/`, created if missing.
pub fn target_dir_from_env(var: &str) -> Option<PathBuf> {
    let value = std::env::var_os(var)?;
    let dir = under_target(var, Path::new(&value));
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}
