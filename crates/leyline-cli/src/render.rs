//! The shapes written to stdout: JSON structs (field order is the contract) and human lines.

use serde::Serialize;
use sorcerer_leyline_deps::NotCovered;
use sorcerer_leyline_history::DefAt;
use sorcerer_leyline_lang::address;

use crate::FolderKeys;

#[derive(Serialize)]
pub struct DefJson {
    pub address: String,
    pub path: String,
    pub name: String,
    pub kind: String,
    pub language: String,
    pub start_line: u32,
    pub end_line: u32,
    pub start_byte: u32,
    pub end_byte: u32,
    pub shape: String,
    pub skeleton: String,
    pub partial: bool,
    pub tree: String,
    pub size: u32,
}

impl DefJson {
    pub fn new(d: &DefAt) -> DefJson {
        DefJson {
            address: address(&d.path, &d.def.name),
            path: d.path.clone(),
            name: d.def.name.clone(),
            kind: d.def.kind.clone(),
            language: d.language.clone(),
            start_line: d.def.start_line,
            end_line: d.def.end_line,
            start_byte: d.def.start_byte,
            end_byte: d.def.end_byte,
            shape: d.def.shape.to_hex(),
            skeleton: d.def.skeleton.to_hex(),
            partial: d.def.partial,
            tree: d.def.tree.to_hex(),
            size: d.def.size,
        }
    }
}

#[derive(Serialize)]
pub struct Skipped {
    pub large: u32,
    pub non_utf8_paths: u32,
    pub symlinks: u32,
    pub submodules: u32,
    pub ignored: u32,
}

#[derive(Serialize)]
pub struct DefsJson {
    pub commit: String,
    pub definitions: Vec<DefJson>,
    pub skipped: Skipped,
    /// Only in an answer about the working folder: after every other key.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderKeys>,
}

#[derive(Serialize)]
pub struct ShowJson {
    #[serde(flatten)]
    pub def: DefJson,
    pub normalized: String,
    /// The lineage's 32 hex digits; null when the history is not indexed.
    pub lineage: Option<String>,
    /// Whether the indexer was shown the definition's file: present only when the
    /// dependency half is there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub covered: Option<bool>,
    /// From here to `recovered`: null unless the dependency half is there.
    pub meaning: Option<String>,
    pub uses: Option<Vec<String>>,
    pub uses_outside: Option<Vec<String>>,
    pub used_by: Option<Vec<String>>,
    pub names: Option<u32>,
    pub unresolved: Option<u32>,
    /// Of `unresolved`, how many the index said were definitions of another name.
    pub distrusted: Option<u32>,
    /// Of `names`, how many the engine resolved itself where the index was wrong.
    pub recovered: Option<u32>,
    /// The definition's language: its entry.
    pub dependency_half: DepLanguageJson,
    /// Only in an answer about the working folder: after every other key.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderKeys>,
}

/// What `show` says of a definition when the dependency half is there.
pub struct ShowRefs {
    /// 64 hex digits.
    pub meaning: String,
    /// The addresses of the definitions it refers to, in byte order.
    pub uses: Vec<String>,
    /// The outside symbols it refers to, in byte order.
    pub uses_outside: Vec<String>,
    /// The addresses of the definitions that refer to it, in byte order.
    pub used_by: Vec<String>,
    pub names: u32,
    pub unresolved: u32,
    /// Of `unresolved`, how many the index said were definitions of another name.
    pub distrusted: u32,
    /// Of `names`, how many the engine resolved itself where the index was wrong.
    pub recovered: u32,
    /// Whether the indexer was shown the definition's file: when not, `uses` and
    /// `used_by` are what was found, and may be missing some.
    pub covered: bool,
}

#[derive(Serialize)]
pub struct IndexJson {
    pub commits: u32,
    pub processed: u32,
    pub already_done: u32,
    pub events: u32,
    pub shallow: bool,
    /// With `--deps` only: one entry per revision named.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency_half: Option<Vec<IndexDepsJson>>,
}

/// The dependency half of one revision `index --deps` named: one entry per language
/// with a file at it, in name order.
#[derive(Serialize)]
pub struct IndexDepsJson {
    pub commit: String,
    pub languages: Vec<DepLanguageJson>,
}

#[derive(Serialize)]
pub struct EventJson {
    pub commit: String,
    /// Null for the step of the working folder, which is not committed.
    pub time: Option<String>,
    pub kind: String,
    pub address: String,
    pub from: Option<String>,
    pub renaming: Vec<[String; 2]>,
    pub copied_from: Option<String>,
    pub guess: Option<f64>,
}

#[derive(Serialize)]
pub struct LineageJson {
    pub lineage: String,
    pub address: String,
    pub commit: String,
    pub events: Vec<EventJson>,
    /// Only in an answer about the working folder: after every other key.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderKeys>,
}

#[derive(Serialize)]
pub struct ChangedJson {
    pub address: String,
    pub from: Option<String>,
    pub kind: String,
    pub renaming: Vec<[String; 2]>,
    pub guess: Option<f64>,
}

#[derive(Serialize)]
pub struct ReorderedJson {
    pub address: String,
    pub from: Option<String>,
    pub guess: Option<f64>,
}

#[derive(Serialize)]
pub struct MovedJson {
    pub from: String,
    pub to: String,
    pub references_updated: bool,
    pub guess: Option<f64>,
}

#[derive(Serialize)]
pub struct UpdatedJson {
    pub address: String,
    pub guess: Option<f64>,
}

#[derive(Serialize)]
pub struct DiffJson {
    pub from: String,
    pub to: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<ChangedJson>,
    pub reordered: Vec<ReorderedJson>,
    pub moved: Vec<MovedJson>,
    pub references_updated: Vec<UpdatedJson>,
    pub formatting_only_files: u32,
    pub dependency_half: DepsHalfJson,
    /// Null unless some language has the dependency half at both ends, or, from HEAD to
    /// the working folder, its table at HEAD.
    pub through_dependency: Option<ThroughKey>,
    /// Only in an answer about the working folder: after every other key.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderKeys>,
    /// Only from HEAD to the working folder, when the dependency half was asked: the
    /// files shown to the indexer that no language claims and that differ from HEAD's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs_changed: Option<Vec<String>>,
}

/// The dependency half of a diff: one entry per language with a file at either end, in
/// name order.
#[derive(Serialize)]
pub struct DepsHalfJson {
    pub languages: Vec<DepLanguageJson>,
}

/// Whether a language has the dependency half, and when it has, by which indexer and
/// with how many names, how many of them unresolved, how many of those because the
/// index said they were definitions of another name, and how many the engine resolved
/// itself where the index was wrong.
#[derive(Serialize)]
pub struct DepLanguageJson {
    pub language: String,
    /// `ok`, `skipped`, `unavailable` or `none`.
    pub status: String,
    /// Null when `ok`.
    pub reason: Option<String>,
    /// The indexer's name, version and mode: null unless `ok`.
    pub indexer: Option<String>,
    pub version: Option<String>,
    pub mode: Option<String>,
    /// Null unless `ok`.
    pub names: Option<u64>,
    pub unresolved: Option<u64>,
    pub distrusted: Option<u64>,
    pub recovered: Option<u64>,
    /// The files the indexer was not shown, in the order recorded: present only when
    /// `ok`, and then empty when the tree is covered whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_not_covered: Option<Vec<NotCoveredJson>>,
    /// In `diff`, whose entry describes the revision compared to, the same for the
    /// revision compared from: present only when `ok`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_not_covered_from: Option<Vec<NotCoveredJson>>,
}

/// A file the engine reads that the indexer was not shown, and why.
#[derive(Serialize)]
pub struct NotCoveredJson {
    pub path: String,
    pub why: String,
}

impl From<&NotCovered> for NotCoveredJson {
    fn from(file: &NotCovered) -> NotCoveredJson {
        NotCoveredJson {
            path: file.path.clone(),
            why: file.why.clone(),
        }
    }
}

/// What changed through a dependency: between two commits, or from HEAD to the working
/// folder. Written as the one it holds, so that a commit's answer is what it was.
#[derive(Serialize)]
#[serde(untagged)]
pub enum ThroughKey {
    Commit(ThroughJson),
    Folder(FolderThroughJson),
}

/// What the working folder's edits reach, found along the uses of HEAD.
#[derive(Serialize)]
pub struct FolderThroughJson {
    pub total: u32,
    pub causes: Vec<CauseJson>,
    /// What is reached only from the definitions this answer cannot speak for.
    pub unattributed: Vec<AffectedJson>,
    /// How the answer was made: always `uses_at_head`.
    pub basis: &'static str,
    /// The definitions of the folder this answer cannot speak for, sorted: those that
    /// count as edited, and those that write a name a definition the folder added may
    /// take, leaving out in both every definition in `changed` or `added`.
    pub cannot_speak_for: Vec<String>,
}

#[derive(Serialize)]
pub struct ThroughJson {
    pub total: u32,
    pub causes: Vec<CauseJson>,
    pub unattributed: Vec<UnattributedJson>,
}

#[derive(Serialize)]
pub struct CauseJson {
    pub cause: String,
    pub affected: u32,
    pub direct: u32,
    pub definitions: Vec<AffectedJson>,
}

#[derive(Serialize)]
pub struct AffectedJson {
    pub address: String,
    pub from: Option<String>,
    pub direct: bool,
    pub guess: Option<f64>,
}

/// An entry of `unattributed`: an affected definition, and whether a name of it resolves
/// differently at the two ends.
#[derive(Serialize)]
pub struct UnattributedJson {
    #[serde(flatten)]
    pub affected: AffectedJson,
    pub resolves_differently: bool,
}

/// `dupes --json` (design 6.7).
#[derive(Serialize)]
pub struct DupesJson {
    pub commit: String,
    pub code: DupeSectionJson,
    pub tests: DupeSectionJson,
    /// Only in an answer about the working folder: after every other key.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderKeys>,
}

/// The families under one heading.
#[derive(Serialize)]
pub struct DupeSectionJson {
    pub families: Vec<DupeFamilyJson>,
    pub definitions: usize,
    pub lines_repeated: u64,
}

#[derive(Serialize)]
pub struct DupeFamilyJson {
    /// `identical`, `names`, `values` or `alike`.
    pub level: &'static str,
    /// For an alike family only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likeness: Option<f64>,
    pub lines_repeated: u64,
    pub definitions: Vec<DupeDefJson>,
}

#[derive(Serialize)]
pub struct DupeDefJson {
    pub address: String,
    pub lines: u32,
    /// The whole size, in items.
    pub size: u64,
    /// In an alike family, for a member of an exact set with others of the family.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exact: Option<DupeExactJson>,
}

#[derive(Serialize)]
pub struct DupeExactJson {
    /// The same for the members of one set, from 1.
    pub set: u32,
    pub level: &'static str,
}

#[derive(Serialize)]
pub struct DoctorJson {
    /// The git common directory.
    pub repository: String,
    pub store: FileStateJson,
    pub dependency_file: FileStateJson,
    /// Every language, in name order.
    pub languages: Vec<DoctorLanguageJson>,
}

/// A file's path and what is there: `absent`, `schema N` or `not a Leyline store`.
#[derive(Serialize)]
pub struct FileStateJson {
    pub path: String,
    pub state: String,
}

/// A language's indexer, as found: where, which way and its version, else why not
/// (`reason`); `setup`'s copy; and each helper.
#[derive(Serialize)]
pub struct DoctorLanguageJson {
    pub language: String,
    /// Null when the language has no indexer.
    pub indexer: Option<String>,
    /// The program's path; null unless found.
    pub found: Option<String>,
    /// Which way it was found: `variable`, `setup` or `path`; null unless found.
    pub found_by: Option<&'static str>,
    pub version: Option<String>,
    /// The version `setup` installs; null when the language has no recipe.
    pub pinned: Option<String>,
    /// Null when found: `no indexer`; `unavailable: REASON` when it or a helper was not
    /// found or its variable names what cannot be run; or `failed: REASON` when it was
    /// found but did not give its version.
    pub reason: Option<String>,
    /// `setup`'s copy: null when the language has no recipe or no user's folder can be
    /// told.
    pub setup: Option<DoctorSetupJson>,
    /// Each helper, in the order of the data file; null when the language has no
    /// indexer.
    pub helpers: Option<Vec<DoctorHelperJson>>,
}

/// Where `setup`'s copy goes, and whether a whole copy is there.
#[derive(Serialize)]
pub struct DoctorSetupJson {
    pub folder: String,
    pub installed: bool,
}

/// A helper and where it was found; `found` is null when it was not.
#[derive(Serialize)]
pub struct DoctorHelperJson {
    pub program: String,
    pub found: Option<String>,
}

/// Whether `c` is a Unicode format character that can hide text or change the order it
/// is shown in: zero-width spaces and joiners, the marks and overrides of direction (the
/// Arabic letter mark among them), the invisible operators, and the byte order mark.
fn hides_or_reorders(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// `s` safe to write to a terminal: every control character (C0, including tab and
/// newline, DEL and C1) and every format character that can hide or reorder text (see
/// [`hides_or_reorders`]) is replaced by its `char::escape_default` form, such as `\n`,
/// `\u{1b}` or `\u{202e}`, so that no value can start a line of its own, send an
/// escape sequence, or show other than it is. Every string written in human output and
/// every stderr message passes through here.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() || hides_or_reorders(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// `n` with `,` between each group of three digits: `1,234,567`.
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// Two-space indented JSON with a trailing newline.
pub fn json<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    let mut s = serde_json::to_string_pretty(value)?;
    s.push('\n');
    Ok(s)
}

/// One line per definition: address, kind, short shape, `partial`; columns padded.
pub fn defs_table(defs: &[&DefAt]) -> String {
    let rows: Vec<(String, String)> = defs
        .iter()
        .map(|d| (clean(&address(&d.path, &d.def.name)), clean(&d.def.kind)))
        .collect();
    let aw = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
    let kw = rows.iter().map(|r| r.1.chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    for ((addr, kind), d) in rows.iter().zip(defs) {
        let mut line = format!("{addr:<aw$}  {kind:<kw$}  {}", d.def.shape.short());
        if d.def.partial {
            line.push_str("  partial");
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// What heads `show`'s `uses` and `used by` for a definition in a file the indexer was
/// not shown, before what was found.
const INCOMPLETE: &str = "incomplete: the file is not covered by the dependency half";

/// The `show` fields (the lineage as its short id, or `-`); what it uses (definitions,
/// then outside symbols), what uses it, one per line, `-` when none, each headed by
/// [`INCOMPLETE`] when its file is not covered, and its names, when `refs` holds them,
/// else the one line it holds; then the normalised text indented two spaces.
pub fn show_human(
    d: &DefJson,
    normalized: &str,
    lineage: Option<&str>,
    refs: Result<&ShowRefs, &str>,
) -> String {
    let mut out = String::new();
    let mut field = |label: &str, value: &str| {
        out.push_str(&format!("{label:<10}{}\n", clean(value)));
    };
    field("address", &d.address);
    field(
        "lineage",
        &lineage.map_or("-".to_string(), |l| l[..12.min(l.len())].to_string()),
    );
    field("kind", &d.kind);
    field("language", &d.language);
    field("lines", &format!("{}-{}", d.start_line, d.end_line));
    field("shape", &d.shape);
    field("skeleton", &d.skeleton);
    field("tree", &d.tree);
    field("size", &d.size.to_string());
    field("flags", if d.partial { "partial" } else { "none" });
    match refs {
        Ok(r) => {
            field("meaning", &r.meaning);
            let uses: Vec<&String> = r.uses.iter().chain(&r.uses_outside).collect();
            let head = (!r.covered).then_some(INCOMPLETE);
            list(&mut out, "uses", head, &uses);
            list(
                &mut out,
                "used by",
                head,
                &r.used_by.iter().collect::<Vec<_>>(),
            );
            out.push_str(&format!(
                "{:<10}{}, {} not resolved{}\n",
                "names",
                r.names,
                r.unresolved,
                names_notes(r.distrusted, r.recovered)
            ));
        }
        Err(line) => out.push_str(&format!("dependencies: {}\n", clean(line))),
    }
    out.push_str("normalised\n");
    for line in normalized.lines() {
        out.push_str("  ");
        out.push_str(&clean(line));
        out.push('\n');
    }
    out
}

/// What follows the counts on `show`'s `names` line: ` (1 by another name)` when
/// `distrusted` is not 0, which qualifies the unresolved count, then `, 1 resolved by
/// the engine` when `recovered` is not 0, which is not among them; nothing when both
/// are 0.
fn names_notes(distrusted: u32, recovered: u32) -> String {
    let mut notes = String::new();
    if distrusted > 0 {
        notes.push_str(&format!(" ({distrusted} by another name)"));
    }
    if recovered > 0 {
        notes.push_str(&format!(", {recovered} resolved by the engine"));
    }
    notes
}

/// A field whose values go one per line, the first beside the label and the others
/// under it; `-` when there is none. With a `head`, the head is beside the label and
/// every value under it, and nothing stands for none.
fn list(out: &mut String, label: &str, head: Option<&str>, values: &[&String]) {
    let (first, rest) = match (head, values.split_first()) {
        (Some(head), _) => (head.to_string(), values),
        (None, None) => ("-".to_string(), values),
        (None, Some((first, rest))) => (clean(first), rest),
    };
    out.push_str(&format!("{label:<10}{first}\n"));
    for v in rest {
        out.push_str(&format!("{:<10}{}\n", "", clean(v)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_escapes_controls_and_what_hides_or_reorders_text() {
        assert_eq!(clean("a\nb\u{1b}[31m"), "a\\nb\\u{1b}[31m");
        assert_eq!(
            clean("x\u{200B}\u{200F}\u{202A}\u{202E}\u{2060}\u{2064}\u{2066}\u{2069}\u{FEFF}y"),
            "x\\u{200b}\\u{200f}\\u{202a}\\u{202e}\\u{2060}\\u{2064}\\u{2066}\\u{2069}\\u{feff}y"
        );
        assert_eq!(clean("a\u{061C}b"), "a\\u{61c}b");
        // Neighbours of those ranges, and text that is merely not ASCII, are kept.
        assert_eq!(
            clean("\u{061B}\u{061D}\u{200A}\u{2010}\u{202F}\u{2065}\u{206A}\u{FEFE}é名"),
            "\u{061B}\u{061D}\u{200A}\u{2010}\u{202F}\u{2065}\u{206A}\u{FEFE}é名"
        );
    }

    #[test]
    fn names_notes_keep_the_engine_s_count_out_of_the_parenthesis() {
        assert_eq!(names_notes(0, 0), "");
        assert_eq!(names_notes(1, 0), " (1 by another name)");
        assert_eq!(names_notes(0, 1), ", 1 resolved by the engine");
        assert_eq!(
            names_notes(1, 1),
            " (1 by another name), 1 resolved by the engine"
        );
    }

    #[test]
    fn thousands_groups_by_three() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
