//! A language's data file, as types: its normalisation rules and what else it says.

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
    /// every condition given holds. The node's anonymous tokens (the parentheses of
    /// `(a)`, say), its comments and any of its text no child covers are dropped with it.
    Unwrap {
        node: String,
        /// The child is of none of these kinds.
        #[serde(default)]
        unless_child: Vec<String>,
        /// The node has no direct anonymous child token of this kind.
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
    /// when it has a direct anonymous child token of the kind `with_token`, or a direct
    /// named child of the kind `with_child`. At least one must be given. A token's kind
    /// is usually its text, but not always: a grammar can give tokens of several texts
    /// one kind.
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
    /// Definition kinds that are definitions only as members of the module, reached
    /// through transparent nodes, and never as members of a container.
    #[serde(default)]
    pub top_level_only: Vec<String>,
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
    /// Nodes that join the adjacent definition they name. A node of an `attach` kind
    /// whose text the pattern matches, among a container's members, becomes one of the
    /// nodes of the definition under the same parent whose own name equals the captured
    /// name (after `name_trim`), when it is adjacent to that definition's nodes: between
    /// two of them, directly before the first or directly after the last. Comments, and
    /// other such nodes naming the same definition, do not break adjacency, and such a
    /// node does not break a run of `merge_adjacent` siblings. A node that is adjacent
    /// to no definition of its name stays where it is.
    #[serde(default)]
    pub attach: Vec<Attach>,
    /// Node kinds that join the definition after them. A node of one of these kinds
    /// among the members of the module or a container becomes one of the nodes of the
    /// next definition under the same parent, when only comments and other such nodes
    /// lie between: it is in that definition's hashes and span, and not in the content
    /// around it. Any other named node between breaks the join (anonymous tokens are
    /// passed over, as for `attach`), and a node with no definition after it stays where
    /// it is. For a node that names nothing, such as an annotation written above what it
    /// annotates. It differs from `attach` in two ways. Such a node is looked for among
    /// the definition's siblings only: it is not followed out of a transparent node the
    /// definition begins. And between two siblings of a `merge_adjacent` kind it ends
    /// their run, where an attached node does not: the later one is a definition of its
    /// own, and the node joins it.
    #[serde(default)]
    pub join_next: Vec<String>,
    /// Comment kinds that lead the definition below them: a comment of one of these
    /// kinds that begins its own line, directly above a definition's first node (or
    /// above another such comment) with no blank line between, is in the definition's
    /// span, so its start line is the comment's. Only the span: the comment is still a
    /// comment, in no hash. Each kind must be one of `comments`. For documentation
    /// written above what it documents.
    #[serde(default)]
    pub lead_comments: Vec<String>,
    /// Node kinds that hold a dotted name made of identifier-kind children, such as a
    /// module name: a module rename rewrites such a node as a whole. Needs `module_path`,
    /// whose separator is the token between the components.
    #[serde(default)]
    pub qualified: Vec<String>,
    /// How a path becomes a module name: the separator, and file stems that are dropped.
    #[serde(default)]
    pub module_path: Option<ModulePath>,
    /// What a definition's own name may lose at its front, any number of times, when
    /// two names are compared as evidence that one definition carries on another.
    #[serde(default)]
    pub name_prefixes: Vec<String>,
    /// The language is data or prose, not code: `leyline dupes` leaves out its
    /// definitions unless asked for them (`--data`).
    #[serde(default)]
    pub data: bool,
}

/// How a path becomes a module name; see [`LanguageConfig::module_path`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulePath {
    /// What joins the components of a module name, in a path's name and in a `qualified`
    /// node, where it is also the kind of the token between two components.
    pub separator: String,
    /// File stems that name no module of their own: the directory is the module.
    #[serde(default)]
    pub drop_stems: Vec<String>,
}

/// One kind of node that can join the definition it names; see [`LanguageConfig::attach`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attach {
    /// The kind of node that can be attached.
    pub node: String,
    /// A regular expression over the node's text; its first capture group is the name.
    pub name: String,
}

/// What a literal is, parsed from `languages/<name>/likeness.toml`: what the frame
/// writes as a value. Not part of
/// [`Language::data_fingerprint`](crate::Language::data_fingerprint).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LikenessConfig {
    #[serde(default)]
    pub literals: Vec<Literal>,
}

/// One kind of literal; see [`LikenessConfig`].
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Literal {
    /// A node of this kind is one value.
    pub node: String,
    /// The kinds of its children that are still written, as the `shape` text writes
    /// them; the rest of it is not written.
    #[serde(default)]
    pub keep: Vec<String>,
}

/// Where test code lives, parsed from `languages/<name>/tests.toml`. Not part of
/// [`Language::data_fingerprint`](crate::Language::data_fingerprint).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestsConfig {
    /// Patterns in gitignore syntax: a path one of them matches is test code.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[cfg(test)]
mod tests {
    use crate::adapters::testing;
    use crate::domain::ready::Ready;
    use crate::domain::registry::{TEST_GRAMMAR, for_test};

    const TAGS: &str = r#"
(class_definition name: (identifier) @name) @definition.class
(function_definition name: (identifier) @name) @definition.function
"#;

    /// A language on the test grammar with one field of the config replaced.
    fn with(field: &str, value: &str) -> Ready {
        let mut fields = vec![
            ("identifiers", r#"["identifier"]"#),
            ("comments", r#"["comment"]"#),
            ("containers", r#"["class"]"#),
            ("transparent", r#"["module", "block"]"#),
            ("widen_to", r#"["decorated_definition"]"#),
            ("merge_adjacent", r#"["function"]"#),
            ("keep_name", "[]"),
            ("verbatim", r#"["string_content"]"#),
        ];
        let slot = fields.iter_mut().find(|(f, _)| *f == field).unwrap();
        slot.1 = value;
        let mut config = String::from(
            "name = \"synthetic\"\nfiles = []\nignore = []\nnormalization_version = 1\n",
        );
        for (f, v) in fields {
            config.push_str(&format!("{f} = {v}\n"));
        }
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS)
    }

    #[test]
    fn a_valid_config_builds() {
        with("keep_name", r#"["function"]"#);
    }

    #[test]
    #[should_panic(expected = "identifiers: the grammar has no node kind \"identifer\"")]
    fn identifiers_are_checked() {
        with("identifiers", r#"["identifer"]"#);
    }

    #[test]
    #[should_panic(expected = "comments: the grammar has no node kind \"coment\"")]
    fn comments_are_checked() {
        with("comments", r#"["coment"]"#);
    }

    #[test]
    #[should_panic(expected = "transparent: the grammar has no node kind \"blok\"")]
    fn transparent_is_checked() {
        with("transparent", r#"["module", "blok"]"#);
    }

    #[test]
    #[should_panic(expected = "widen_to: the grammar has no node kind \"decorated\"")]
    fn widen_to_is_checked() {
        with("widen_to", r#"["decorated"]"#);
    }

    #[test]
    #[should_panic(expected = "verbatim: the grammar has no node kind \"string_contents\"")]
    fn verbatim_is_checked() {
        with("verbatim", r#"["string_contents"]"#);
    }

    /// The language of `with`'s defaults plus these lines.
    fn plus(lines: &str) -> Ready {
        let config = format!(
            "name = \"synthetic\"\nfiles = []\nignore = []\nnormalization_version = 1\n\
             identifiers = [\"identifier\"]\ncomments = []\ncontainers = []\n\
             transparent = []\nwiden_to = []\nmerge_adjacent = []\nkeep_name = []\n{lines}\n"
        );
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS)
    }

    #[test]
    fn qualified_with_a_module_path_builds() {
        plus("qualified = [\"dotted_name\"]\nmodule_path = { separator = \".\" }");
        plus("module_path = { separator = \"::\", drop_stems = [\"mod\"] }");
    }

    #[test]
    #[should_panic(expected = "qualified: the grammar has no node kind \"doted_name\"")]
    fn qualified_is_checked() {
        plus("qualified = [\"doted_name\"]\nmodule_path = { separator = \".\" }");
    }

    #[test]
    #[should_panic(expected = "qualified: needs module_path")]
    fn qualified_needs_a_module_path() {
        plus("qualified = [\"dotted_name\"]");
    }

    #[test]
    #[should_panic(expected = "module_path: the grammar has no node kind \"::\"")]
    fn the_separator_of_a_qualified_name_is_a_token() {
        plus("qualified = [\"dotted_name\"]\nmodule_path = { separator = \"::\" }");
    }

    #[test]
    #[should_panic(expected = "name_prefixes: a prefix is empty")]
    fn an_empty_name_prefix_is_refused() {
        plus("name_prefixes = [\"_\", \"\"]");
    }

    #[test]
    #[should_panic(expected = "module_path: the separator is empty")]
    fn the_separator_is_not_empty() {
        plus("module_path = { separator = \"\" }");
    }

    #[test]
    #[should_panic(expected = "containers: tags.scm captures no definition.klass")]
    fn containers_are_checked_against_the_tags_query() {
        with("containers", r#"["klass"]"#);
    }

    #[test]
    #[should_panic(expected = "top_level_only: tags.scm captures no definition.constnt")]
    fn top_level_only_is_checked() {
        plus("top_level_only = [\"constnt\"]");
    }

    #[test]
    #[should_panic(expected = "merge_adjacent: tags.scm captures no definition.method")]
    fn merge_adjacent_is_checked_against_the_tags_query() {
        with("merge_adjacent", r#"["method"]"#);
    }

    /// The language of `with`'s defaults with `join_next` set to `kinds`.
    fn joining(kinds: &str) -> Ready {
        let config = format!(
            "name = \"synthetic\"\nfiles = []\nignore = []\nnormalization_version = 1\n\
             identifiers = [\"identifier\"]\ncomments = [\"comment\"]\n\
             containers = [\"class\"]\ntransparent = [\"module\", \"block\"]\n\
             widen_to = []\nmerge_adjacent = []\nkeep_name = []\njoin_next = {kinds}\n"
        );
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS)
    }

    #[test]
    fn join_next_with_a_kind_of_the_grammar_builds() {
        joining(r#"["decorator"]"#);
    }

    #[test]
    #[should_panic(expected = "join_next: the grammar has no node kind \"decoratr\"")]
    fn an_unknown_join_next_kind_is_refused() {
        joining(r#"["decoratr"]"#);
    }

    #[test]
    #[should_panic(
        expected = "languages/synthetic/language.toml: join_next: \"block\" is transparent"
    )]
    fn a_transparent_join_next_kind_is_refused() {
        joining(r#"["block"]"#);
    }

    #[test]
    #[should_panic(
        expected = "languages/synthetic/language.toml: join_next: \"comment\" is a comment"
    )]
    fn a_comment_join_next_kind_is_refused() {
        joining(r#"["comment"]"#);
    }

    #[test]
    #[should_panic(
        expected = "languages/synthetic/language.toml: join_next: \"@\" is not a named node kind"
    )]
    fn an_anonymous_join_next_kind_is_refused() {
        joining(r#"["@"]"#);
    }

    #[test]
    #[should_panic(expected = "keep_name: tags.scm captures no definition.instance")]
    fn keep_name_is_checked_against_the_tags_query() {
        with("keep_name", r#"["instance"]"#);
    }
}
