//! Paths of a repository's tree as `/`-separated text from its root: whether one is at
//! or under another, and one joined to another.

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
