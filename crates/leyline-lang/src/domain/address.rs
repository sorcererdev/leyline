//! Addresses: `path` for a module, `path:Qualified.name` for a definition in it.

/// `path` when `name` is empty, else `path:name`.
pub fn address(path: &str, name: &str) -> String {
    if name.is_empty() {
        path.to_string()
    } else {
        format!("{path}:{name}")
    }
}

/// Splits at the first `:`; without one, the whole string is the path.
pub fn parse_address(s: &str) -> (&str, &str) {
    s.split_once(':').unwrap_or((s, ""))
}
