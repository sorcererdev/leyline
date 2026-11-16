//! The shapes written to stdout: JSON structs (field order is the contract) and human lines.

use montjoie_history::DefAt;
use montjoie_lang::address;
use serde::Serialize;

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
}

#[derive(Serialize)]
pub struct ShowJson {
    #[serde(flatten)]
    pub def: DefJson,
    pub normalized: String,
    /// The lineage's 32 hex digits; null when the history is not indexed.
    pub lineage: Option<String>,
}

#[derive(Serialize)]
pub struct IndexJson {
    pub commits: u32,
    pub processed: u32,
    pub already_done: u32,
    pub events: u32,
    pub shallow: bool,
}

#[derive(Serialize)]
pub struct EventJson {
    pub commit: String,
    pub time: String,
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
    /// Whether changes through a dependency were looked for; always false until part 3.
    pub dependency_half: bool,
}

#[derive(Serialize)]
pub struct DupeGroupJson {
    pub tree: String,
    pub size: u64,
    pub definitions: Vec<String>,
}

#[derive(Serialize)]
pub struct DupesJson {
    pub commit: String,
    pub groups: Vec<DupeGroupJson>,
    pub items_duplicated: u64,
}

/// `s` safe to write to a terminal: every control character (C0, including tab and
/// newline, DEL and C1) is replaced by its `char::escape_default` form, such as `\n` or
/// `\u{1b}`, so that no value can start a line of its own or send an escape sequence.
/// Every string written in human output and every stderr message passes through here.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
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

/// The `show` fields (the lineage as its short id, or `-`), then the normalised text indented two spaces.
pub fn show_human(d: &DefJson, normalized: &str, lineage: Option<&str>) -> String {
    let mut out = String::new();
    let mut field =
        |label: &str, value: &str| out.push_str(&format!("{label:<10}{}\n", clean(value)));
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
    out.push_str("normalised\n");
    for line in normalized.lines() {
        out.push_str("  ");
        out.push_str(&clean(line));
        out.push('\n');
    }
    out
}
