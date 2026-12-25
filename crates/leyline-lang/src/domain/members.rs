//! What a definition's place among its file's definitions gives: its container, its
//! own name, and its size with everything inside it. One notion of each, for the
//! matcher, the diff, the copy lookup and the commands.

use crate::domain::extract::Definition;

/// The index of the definition's container, when it has a valid one: an earlier
/// definition of the file.
pub fn container(defs: &[Definition], index: usize) -> Option<usize> {
    defs.get(index)?
        .parent
        .and_then(|p| usize::try_from(p).ok())
        .filter(|&p| p < index)
}

/// The name of the definition's container: empty for the module, and for a definition
/// directly inside it.
pub fn container_name(defs: &[Definition], index: usize) -> &str {
    container(defs, index).map_or("", |p| defs[p].name.as_str())
}

/// The definition's own name: its name without its container's name and the `.` that
/// joins them. A name is never split at a `.` of its own (an operator such as `.:`).
pub fn own_name(defs: &[Definition], index: usize) -> &str {
    let Some(d) = defs.get(index) else {
        return "";
    };
    match container_name(defs, index) {
        "" => &d.name,
        parent => d
            .name
            .strip_prefix(parent)
            .and_then(|rest| rest.strip_prefix('.'))
            .filter(|rest| !rest.is_empty())
            .unwrap_or(&d.name),
    }
}

/// `size` summed over each definition and everything inside it, index for index.
pub fn whole_sizes<'a>(defs: impl IntoIterator<Item = &'a Definition>) -> Vec<u64> {
    let parents: Vec<(Option<u32>, u32)> = defs.into_iter().map(|d| (d.parent, d.size)).collect();
    let mut sizes: Vec<u64> = parents.iter().map(|(_, size)| u64::from(*size)).collect();
    // Members come after their containers: sum from the end.
    for i in (0..parents.len()).rev() {
        let parent = parents[i].0.and_then(|p| usize::try_from(p).ok());
        if let Some(p) = parent.filter(|&p| p < i) {
            sizes[p] = sizes[p].saturating_add(sizes[i]);
        }
    }
    sizes
}

#[cfg(test)]
mod tests {
    use super::{container_name, own_name, whole_sizes};
    use crate::domain::extract::Definition;
    use crate::domain::hash::Hash;

    fn def(name: &str, parent: Option<u32>, size: u32) -> Definition {
        Definition {
            name: name.to_string(),
            kind: "function".to_string(),
            parent,
            start_byte: 0,
            end_byte: 0,
            start_line: 1,
            end_line: 1,
            partial: false,
            shape: Hash([0; 32]),
            skeleton: Hash([0; 32]),
            tree: Hash([0; 32]),
            size,
        }
    }

    #[test]
    fn an_own_name_keeps_its_dots() {
        let defs = [
            def("", None, 1),
            def(".:", Some(0), 2),
            def("Shop", Some(0), 3),
            def("Shop.open", Some(2), 4),
            def("Shop..=", Some(2), 5),
        ];
        let own: Vec<&str> = (0..defs.len()).map(|i| own_name(&defs, i)).collect();
        assert_eq!(own, ["", ".:", "Shop", "open", ".="]);
        let inside: Vec<&str> = (0..defs.len()).map(|i| container_name(&defs, i)).collect();
        assert_eq!(inside, ["", "", "", "Shop", "Shop"]);
    }

    #[test]
    fn whole_sizes_sum_what_is_inside_and_ignore_a_parent_that_is_not_earlier() {
        let defs = [
            def("", None, 1),
            def("Shop", Some(0), 3),
            def("Shop.open", Some(1), 4),
            def("odd", Some(9), 5),
        ];
        assert_eq!(whole_sizes(&defs), [8, 7, 4, 5]);
    }
}
