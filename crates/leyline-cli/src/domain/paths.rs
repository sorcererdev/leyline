//! Paths of a repository's tree as `/`-separated text from its root: whether one is at
//! or under another, one joined to another, and a PATH as typed beside the same from the
//! root.

/// A PATH as typed, and the same made a path from the repository's root (`src/shop` for
/// `shop` typed in `src/`).
pub(crate) struct PathAsked {
    /// As typed: a PATH that matches no file is said so.
    pub(crate) typed: String,
    /// From the repository's root: what the files are kept by.
    pub(crate) from_root: String,
}

impl PathAsked {
    /// The PATH `typed`, `from_root` from the root, as a path that narrows what is looked
    /// at: none when it is the root, which is as no path.
    pub(crate) fn narrowing(typed: &str, from_root: String) -> Option<PathAsked> {
        (!from_root.is_empty()).then(|| PathAsked {
            typed: typed.to_string(),
            from_root,
        })
    }
}

/// `path` itself, or a file below it; every file when `path` is empty (the root).
pub(crate) fn within(file: &str, path: &str) -> bool {
    path.is_empty()
        || file == path
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `path` joined to `base`, both `/`-separated, with `.`, `..`, empty components and a
/// trailing `/` resolved; `None` if it climbs above the root.
pub(crate) fn join(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_is_as_no_path_and_any_other_path_narrows() {
        assert!(PathAsked::narrowing(".", String::new()).is_none());
        assert!(PathAsked::narrowing("../..", String::new()).is_none());
        let asked = PathAsked::narrowing("./shop", "src/shop".to_string()).unwrap();
        assert_eq!(
            (asked.typed.as_str(), asked.from_root.as_str()),
            ("./shop", "src/shop")
        );
    }
}
