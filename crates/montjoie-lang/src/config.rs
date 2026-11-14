use serde::Deserialize;

/// A normalization rule. Defined in a later task; empty until then.
#[derive(Debug, Clone, Deserialize)]
pub enum Rule {}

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
