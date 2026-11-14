use serde::Deserialize;

/// A normalisation rule. Every rule matches nodes by the kind the grammar gives them.
///
/// For each node the walker applies, in this order: skip it if a comment; `Source`;
/// `DropNode`; `Unwrap` (then treats the child as the node, repeating); `Alias`; and
/// for its tokens and leaves, `DropToken` (except where `KeepLoneTrailing` keeps the
/// token) and `LeafText`. When it writes a node's children, `SortChildren` may
/// reorder them. Counting "named children" ignores comments.
///
/// A rule must never make two definitions that could behave differently hash the same.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Rule {
    /// Skip anonymous tokens with these texts; when `parents` is given, only among
    /// the children of nodes of those kinds.
    DropToken {
        tokens: Vec<String>,
        #[serde(default)]
        parents: Vec<String>,
    },
    /// Keep a `token` that `DropToken` would skip when it is the only one of its text
    /// among the children of a node of one of the `parents` kinds and it ends a list
    /// there: what follows it, comments aside, is nothing, an anonymous token, or a
    /// node in a different field from the node before it. For example, where `x[a,]`
    /// indexes with a one-item tuple and `x[a]` does not.
    KeepLoneTrailing { token: String, parents: Vec<String> },
    /// Skip a node of this kind when every condition given holds.
    DropNode {
        node: String,
        /// It has exactly one named child, of this kind.
        only_child: Option<String>,
        /// And no descendant of this kind.
        unless_descendant: Option<String>,
        /// It has no named children.
        #[serde(default)]
        empty: bool,
        /// Its parent is of this kind.
        parent: Option<String>,
    },
    /// Write the node's sole named child in its place, when it has exactly one and
    /// every condition given holds.
    Unwrap {
        node: String,
        /// The child is of none of these kinds.
        #[serde(default)]
        unless_child: Vec<String>,
        /// The node has no direct anonymous child token with this text.
        unless_token: Option<String>,
        /// The node's parent is of this kind.
        parent: Option<String>,
    },
    /// Write the node under another kind.
    Alias {
        node: String,
        #[serde(rename = "as")]
        as_kind: String,
    },
    /// Transform a leaf's text.
    LeafText {
        node: String,
        /// Characters removed wherever they occur.
        #[serde(default)]
        remove_chars: String,
        /// ASCII letters become lowercase.
        #[serde(default)]
        lowercase: bool,
        /// The text becomes empty.
        #[serde(default)]
        clear: bool,
    },
    /// Write the children of a node of this kind that are of the `children` kinds in
    /// order of their own normalised text (with identifiers as their text), when every
    /// condition given holds. Each run of such children is sorted on its own: a named
    /// child of any other kind that is not a comment ends a run. Anonymous tokens and
    /// comments stay where they are. Only for nodes where the order of those children
    /// cannot change what the code does.
    SortChildren {
        node: String,
        children: Vec<String>,
        /// The node's parent is of this kind.
        parent: Option<String>,
    },
    /// Write the node as `(kind ~"its exact source text")`, without descending,
    /// when it has a direct anonymous child token with the text `with_token`, or a
    /// direct named child of the kind `with_child`. At least one must be given.
    Source {
        node: String,
        with_token: Option<String>,
        with_child: Option<String>,
    },
}

/// Per-language data, parsed from `languages/<name>/language.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanguageConfig {
    pub name: String,
    /// Globs of files belonging to the language.
    pub files: Vec<String>,
    /// A path with any of these as a component has no language.
    pub ignore: Vec<String>,
    pub normalization_version: u32,
    /// Node kinds.
    pub identifiers: Vec<String>,
    /// Node kinds.
    pub comments: Vec<String>,
    /// Definition kinds whose members are definitions.
    pub containers: Vec<String>,
    /// Node kinds allowed between a container and a member.
    pub transparent: Vec<String>,
    /// Parent node kinds a definition's extent grows to include.
    pub widen_to: Vec<String>,
    /// Definition kinds where adjacent same-name siblings are one.
    pub merge_adjacent: Vec<String>,
    /// Definition kinds whose own name is not replaced by `$self`.
    pub keep_name: Vec<String>,
    /// Node kinds whose text that no child covers is content, not layout: it is
    /// written exactly, whitespace included.
    #[serde(default)]
    pub verbatim: Vec<String>,
    /// Characters trimmed from both ends of a captured name.
    #[serde(default)]
    pub name_trim: String,
    #[serde(default)]
    pub rules: Vec<Rule>,
}
