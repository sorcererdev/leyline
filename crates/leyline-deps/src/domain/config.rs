//! A language's `deps.toml`: what the runner and the core need to know about its
//! indexer (design 8.1).

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::Regex;
use serde::Deserialize;
use sorcerer_leyline_lang::domain::ready::Ready;

use super::graph::Rules;
use super::index::Columns;
use super::positions::ModuleRule;
use super::unavailable::{Named, reason_line};

/// What the dependency half knows about one language's indexer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepsConfig {
    /// The indexer's name, as reasons and reports show it.
    pub indexer: String,
    /// The program, looked up on `PATH`.
    pub program: String,
    /// A variable whose value, when set and not empty, is the program's path instead.
    pub program_env: String,
    /// The arguments that make the program print its version.
    pub version_args: Vec<String>,
    /// The arguments that make it index a tree; `{output}` and `{empty_list}` are
    /// replaced by paths the runner makes.
    pub run_args: Vec<String>,
    /// What the index's columns count.
    pub columns: Columns,
    /// Which files of the tree the indexer is shown: globs over a file's path from the
    /// tree's root. Only the files that match one are exported (design 8.2).
    pub export: Vec<String>,
    /// Node kinds that bind names without using them.
    pub binds: Vec<String>,
    /// Node kinds of an import alias: the two names inside one such node are one
    /// definition under two names (design 8.3).
    pub alias: Vec<String>,
    /// Node kinds of a star import: an import statement that holds one binds every name
    /// its module exports. Required, like `binds`.
    pub star: Vec<String>,
    /// Node kinds whose text is levels of an import statement: one for each separator
    /// in it. Required, like `star`.
    pub level: Vec<String>,
    /// The field of an import statement that holds its module. Required.
    pub module_field: String,
    /// The field of an import statement that holds each imported name. Required.
    pub name_field: String,
    /// Members a class has without defining them.
    pub implied_members: Vec<String>,
    /// A query of the language's grammar whose capture `entry` is the text of each
    /// entry of a module's export list. Optional: a language may give none.
    pub exports: Option<String>,
    /// A query of the language's grammar whose capture `base` is each element of the
    /// list of bases a class names, `not_base` each of those that is no base, and `name`
    /// the name a base designates. Optional: a language may give none.
    pub bases: Option<String>,
    /// The names the language itself calls. Optional.
    pub called: Option<Affixes>,
    /// The kinds of definition a rename takes. Optional: a language that gives none has
    /// no definition a rename takes.
    pub rename: RenameKinds,
    /// Programs the indexer runs by name: the only ones on the child's `PATH`.
    pub helpers: Vec<Helper>,
    /// Files the engine writes at the root of the export before the indexer runs: its
    /// configuration (design 8.2). The key is required, like `binds`: a language that
    /// writes nothing says `write = []`, so that no configuration is ever left out by
    /// omission.
    pub write: Vec<WriteFile>,
    /// How the indexer's error output names the file it could not analyse; None when
    /// the language gives no pattern.
    pub failure: Option<FailurePattern>,
    /// How a module's symbol is matched to a file.
    pub modules: ModuleRule,
}

/// What a name the language calls starts and ends with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Affixes {
    /// The text a called name starts with.
    pub prefix: String,
    /// The text a called name ends with.
    pub suffix: String,
}

/// The `[failure]` table of a `deps.toml`: a regular expression that finds, in an
/// indexer's error output, the file it could not analyse (group `path`) and a line of why
/// (group `why`, which may be absent), and, optionally, one that marks the lines never
/// taken as the reason of a failure (`skip`). Two patterns are equal when their texts
/// are.
#[derive(Debug, Clone)]
pub struct FailurePattern {
    regex: Regex,
    skip: Option<Regex>,
}

impl FailurePattern {
    /// Compiles `text` and `skip`; refused when either does not compile or `text` has no
    /// group `path`.
    fn new(text: &str, skip: Option<&str>) -> Result<FailurePattern, String> {
        let compile = |text: &str| Regex::new(text).map_err(|e| format!("failure: {e}"));
        let regex = compile(text)?;
        if !regex.capture_names().any(|name| name == Some("path")) {
            return Err(format!("failure: {text:?} has no group `path`"));
        }
        let skip = skip.map(compile).transpose()?;
        Ok(FailurePattern { regex, skip })
    }

    /// The pattern's text, as the `deps.toml` gives it.
    pub fn as_str(&self) -> &str {
        self.regex.as_str()
    }

    /// Whether `line` of the error output is never to be taken as a reason: `skip`
    /// matches it.
    pub fn skips(&self, line: &str) -> bool {
        self.skip.as_ref().is_some_and(|skip| skip.is_match(line))
    }

    /// The last match in `error_output`: its group `path`, and its group `why` as a
    /// reason line is made ([`reason_line`]), empty when the group did not take part.
    pub fn find(&self, error_output: &str) -> Option<Named> {
        let last = self.regex.captures_iter(error_output).last()?;
        let why = last.name("why").map_or("", |m| m.as_str());
        Some(Named {
            path: last["path"].to_string(),
            why: reason_line(why),
        })
    }
}

impl PartialEq for FailurePattern {
    fn eq(&self, other: &FailurePattern) -> bool {
        self.as_str() == other.as_str()
            && self.skip.as_ref().map(Regex::as_str) == other.skip.as_ref().map(Regex::as_str)
    }
}

impl Eq for FailurePattern {}

/// The kinds of definition a rename takes, as the tags name them, and the two kinds a
/// method can have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameKinds {
    /// Every kind a rename takes.
    pub kinds: Vec<String>,
    /// The kind of a method, when the tags give it one of its own; one of `kinds`.
    pub method: Option<String>,
    /// The kind a method has when the tags give it none of its own: a definition of
    /// this kind whose container is of a container kind is a method; one of `kinds`.
    pub function: Option<String>,
}

impl RenameKinds {
    /// Whether a rename takes a definition of `kind`.
    pub fn takes(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }

    /// Refused when `method` or `function` is not one of `kinds`.
    fn check(&self) -> Result<(), String> {
        for (key, kind) in [("method", &self.method), ("function", &self.function)] {
            if let Some(kind) = kind
                && !self.takes(kind)
            {
                return Err(format!("rename: {key} {kind:?} is not one of its kinds"));
            }
        }
        Ok(())
    }
}

/// A program the indexer runs by name, found like the indexer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Helper {
    /// The name the indexer runs it by, looked up on `PATH`.
    pub program: String,
    /// A variable whose value, when set and not empty, is its path instead.
    pub program_env: String,
}

/// A file the engine writes at the root of the export, with exactly the text given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteFile {
    /// Its path from the export's root: one or more plain components joined by `/`.
    pub path: String,
    /// Its whole content, nothing added.
    pub text: String,
}

/// The file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    indexer: String,
    program: String,
    program_env: String,
    version_args: Vec<String>,
    run_args: Vec<String>,
    columns: String,
    export: Vec<String>,
    binds: Vec<String>,
    alias: Vec<String>,
    star: Vec<String>,
    level: Vec<String>,
    module_field: String,
    name_field: String,
    implied_members: Vec<String>,
    exports: Option<String>,
    bases: Option<String>,
    called: Option<Affixes>,
    #[serde(default)]
    rename: RenameKinds,
    #[serde(default)]
    helpers: Vec<Helper>,
    write: Vec<WriteFile>,
    failure: Option<Failure>,
    modules: Modules,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    file: String,
    skip: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Modules {
    symbol_suffix: String,
    separator: String,
    files: Vec<String>,
}

impl DepsConfig {
    /// Reads a `deps.toml`. Unknown keys are refused.
    pub fn parse(toml: &str) -> Result<DepsConfig, String> {
        let file: File = toml::from_str(toml).map_err(|e| e.to_string())?;
        let columns = match file.columns.as_str() {
            "utf8" => Columns::Utf8,
            "utf16" => Columns::Utf16,
            "utf32" => Columns::Utf32,
            other => {
                return Err(format!(
                    "columns is {other:?}; expected \"utf8\", \"utf16\" or \"utf32\""
                ));
            }
        };
        let exported = export_set(&file.export)?;
        check_write(&file.write, &exported)?;
        let failure = file
            .failure
            .map(|f| FailurePattern::new(&f.file, f.skip.as_deref()))
            .transpose()?;
        file.rename.check()?;
        Ok(DepsConfig {
            indexer: file.indexer,
            program: file.program,
            program_env: file.program_env,
            version_args: file.version_args,
            run_args: file.run_args,
            columns,
            export: file.export,
            binds: file.binds,
            alias: file.alias,
            star: file.star,
            level: file.level,
            module_field: file.module_field,
            name_field: file.name_field,
            implied_members: file.implied_members,
            exports: file.exports,
            bases: file.bases,
            called: file.called,
            rename: file.rename,
            helpers: file.helpers,
            write: file.write,
            failure,
            modules: ModuleRule {
                symbol_suffix: file.modules.symbol_suffix,
                separator: file.modules.separator,
                files: file.modules.files,
            },
        })
    }

    /// Whether the language itself calls `name`: it starts with the prefix of `called`
    /// and ends with its suffix, the two not overlapping. False when the language gives
    /// no `called`.
    pub fn calls(&self, name: &str) -> bool {
        self.called.as_ref().is_some_and(|a| {
            name.len() >= a.prefix.len() + a.suffix.len()
                && name.starts_with(&a.prefix)
                && name.ends_with(&a.suffix)
        })
    }

    /// What the graph needs of this data, borrowed from it.
    pub fn rules(&self) -> Rules<'_> {
        Rules {
            binds: &self.binds,
            alias: &self.alias,
            star: &self.star,
            separator: &self.modules.separator,
            module_files: &self.modules.files,
            implied_members: &self.implied_members,
            level: &self.level,
            module_field: &self.module_field,
            name_field: &self.name_field,
            calls: None,
            bases: self.bases.as_deref(),
        }
    }

    /// The globs of [`DepsConfig::export`], compiled.
    pub fn export_set(&self) -> GlobSet {
        export_set(&self.export).expect("checked when the file was read")
    }

    /// BLAKE3 of the file's bytes: part of the key of a cached index.
    pub fn fingerprint(toml: &str) -> [u8; 32] {
        blake3::hash(toml.as_bytes()).into()
    }
}

fn export_set(globs: &[String]) -> Result<GlobSet, String> {
    let mut set = GlobSetBuilder::new();
    for glob in globs {
        set.add(Glob::new(glob).map_err(|e| format!("export: {e}"))?);
    }
    set.build().map_err(|e| format!("export: {e}"))
}

/// Whether `path` is relative and made of plain components joined by `/`: none empty,
/// `.` or `..`, and no backslash or NUL in it.
fn plain(path: &str) -> bool {
    !path.contains(['\\', '\0'])
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}

/// Checks the files to write: each path is relative, of plain components, and neither
/// the export nor another entry could produce it or a directory above it.
fn check_write(files: &[WriteFile], exported: &GlobSet) -> Result<(), String> {
    let mut taken: Vec<&str> = Vec::new();
    for file in files {
        let path = file.path.as_str();
        if !plain(path) {
            return Err(format!(
                "write: {path:?} is not a relative path of plain components"
            ));
        }
        // The path and each directory above it.
        let mut prefixes = path.match_indices('/').map(|(i, _)| &path[..i]);
        if exported.is_match(path) || prefixes.any(|p| exported.is_match(p)) {
            return Err(format!(
                "write: {path:?} is a path the export could produce"
            ));
        }
        let above = |a: &str, b: &str| b.strip_prefix(a).is_some_and(|r| r.starts_with('/'));
        if taken
            .iter()
            .any(|t| *t == path || above(t, path) || above(path, t))
        {
            return Err(format!(
                "write: {path:?} is written by another entry, or above or under one"
            ));
        }
        taken.push(path);
    }
    Ok(())
}

/// The config of a registered language, parsed once; None for a language without
/// `deps.toml`. Data alone: no grammar is asked for, and the `exports` and `bases`
/// queries are checked against the language's grammar only by [`check_queries`], when
/// its files are parsed. A registered file that does not parse is a bug of the build: a
/// panic.
pub fn config_of(
    language: &sorcerer_leyline_lang::domain::registry::Language,
) -> Option<&'static DepsConfig> {
    static ALL: OnceLock<BTreeMap<&'static str, DepsConfig>> = OnceLock::new();
    language.deps_toml()?;
    let all = ALL.get_or_init(|| {
        sorcerer_leyline_lang::domain::registry::all()
            .iter()
            .filter_map(|l| {
                let text = l.deps_toml()?;
                let config = DepsConfig::parse(text)
                    .unwrap_or_else(|e| panic!("languages/{}/deps.toml: {e}", l.name));
                Some((l.name, config))
            })
            .collect()
    });
    all.get(language.name)
}

/// Checks the `exports` and `bases` queries of the `deps.toml` of `ready`'s language,
/// and its `calls.scm` when it has one, against its grammar, once a language for the
/// process: called where its files are about to be parsed, so that no other language's
/// grammar is asked for. A query that does not compile, or a `calls.scm` with no capture
/// `callee`, is a bug of the build: a panic naming the file (and the key). Only a
/// registered language is checked: a language made for a test keeps the registered
/// one's `deps.toml` but may have another grammar.
pub fn check_queries(ready: &Ready) {
    static CHECKED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let language = ready.language();
    let registered = sorcerer_leyline_lang::domain::registry::by_name(language.name)
        .is_some_and(|l| std::ptr::eq(l, language));
    let Some(config) = config_of(language).filter(|_| registered) else {
        return;
    };
    // A check that panicked recorded nothing, so the lock is taken back as it was.
    let mut checked = CHECKED.lock().unwrap_or_else(PoisonError::into_inner);
    if checked.contains(&language.name) {
        return;
    }
    check_queries_of(language.name, config, language.calls_scm(), ready);
    checked.push(language.name);
}

/// Checks `config`'s queries and the text of `calls.scm`, when there is one, against
/// `ready`'s grammar, panicking with `languages/<name>/deps.toml: <key>: …` for the
/// first of `config` that does not compile, and with `languages/<name>/calls.scm: …`
/// when the calls query does not compile or has no capture `callee`.
fn check_queries_of(name: &str, config: &DepsConfig, calls: Option<&str>, ready: &Ready) {
    for (key, query) in [("exports", &config.exports), ("bases", &config.bases)] {
        if let Some(query) = query {
            ready
                .check_query(query)
                .unwrap_or_else(|e| panic!("languages/{name}/deps.toml: {key}: {e}"));
        }
    }
    if let Some(calls) = calls {
        let captures = ready
            .query_captures(calls)
            .unwrap_or_else(|e| panic!("languages/{name}/calls.scm: {e}"));
        assert!(
            captures.iter().any(|c| c == "callee"),
            "languages/{name}/calls.scm: no capture `callee`"
        );
    }
}

/// A language's `setup.toml`: how `leyline setup` installs its indexer into the user's
/// folder (design 6.2). Not part of the key of a cached index.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupConfig {
    /// The version the installed program must print when asked its version.
    pub version: String,
    /// The installer, found by [`SetupConfig::installer_env`] when it is set and not
    /// empty, else on `PATH`.
    pub installer: String,
    /// A variable whose value, when set and not empty, is the installer's path instead.
    pub installer_env: String,
    /// The arguments the installer is run with, in the new folder.
    pub args: Vec<String>,
    /// The files of the language's `setup/` directory written into the new folder before
    /// the installer runs.
    pub files: Vec<String>,
    /// The indexer's program: a path inside the folder.
    pub program: String,
    /// The one-file tree the installed copy must index.
    pub sample: Sample,
}

/// One file, with exactly the text given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Its path from the tree's root.
    pub path: String,
    /// Its whole content.
    pub text: String,
}

impl SetupConfig {
    /// Reads a `setup.toml`. Unknown keys are refused, and so is a `program`, a name of
    /// `files` or the sample's `path` that is not a relative path of plain components:
    /// each is joined to a folder of the user's or to the trial tree as it is.
    pub fn parse(toml: &str) -> Result<SetupConfig, String> {
        let recipe: SetupConfig = toml::from_str(toml).map_err(|e| e.to_string())?;
        let paths = std::iter::once(("program", &recipe.program))
            .chain(recipe.files.iter().map(|f| ("files", f)))
            .chain(std::iter::once(("sample.path", &recipe.sample.path)));
        for (key, path) in paths {
            if !plain(path) {
                return Err(format!(
                    "{key}: {path:?} is not a relative path of plain components"
                ));
            }
        }
        Ok(recipe)
    }
}

/// The recipe of a registered language, parsed once; None for a language without
/// `setup.toml`. A registered recipe that does not parse, or names a file the language
/// does not carry, is a bug of the build: a panic.
pub fn setup_of(
    language: &sorcerer_leyline_lang::domain::registry::Language,
) -> Option<&'static SetupConfig> {
    static ALL: OnceLock<BTreeMap<&'static str, SetupConfig>> = OnceLock::new();
    language.setup_toml()?;
    let all = ALL.get_or_init(|| {
        sorcerer_leyline_lang::domain::registry::all()
            .iter()
            .filter_map(|l| {
                let text = l.setup_toml()?;
                let recipe = SetupConfig::parse(text)
                    .unwrap_or_else(|e| panic!("languages/{}/setup.toml: {e}", l.name));
                for file in &recipe.files {
                    assert!(
                        l.setup_file(file).is_some(),
                        "languages/{}/setup.toml: files: {file:?} is not carried",
                        l.name
                    );
                }
                Some((l.name, recipe))
            })
            .collect()
    });
    all.get(language.name)
}

#[cfg(test)]
mod tests {
    use super::{DepsConfig, check_queries_of, config_of};
    use sorcerer_leyline_lang::adapters::testing;

    /// A query that does not compile for the grammar is a panic naming the language's
    /// file and the key, as when every language was checked at once.
    #[test]
    fn a_query_that_does_not_compile_names_its_file_and_key() {
        let (name, config, calls) = sorcerer_leyline_lang::all()
            .iter()
            .find_map(|l| config_of(l).map(|c| (l.name, c, l.calls_scm())))
            .expect("a language gives a deps.toml");
        let broken = DepsConfig {
            exports: Some("(no_such_node_kind) @entry".to_string()),
            ..config.clone()
        };
        let ready = testing::ready(name);
        let panicked = std::panic::catch_unwind(|| check_queries_of(name, &broken, calls, ready))
            .expect_err("a query that does not compile panics");
        let said = panicked
            .downcast_ref::<String>()
            .expect("the panic says a formatted message");
        let start = format!("languages/{name}/deps.toml: exports: ");
        assert!(said.starts_with(&start), "{said}");
    }

    /// What [`check_queries_of`] panicked with, for the first language that gives a
    /// `deps.toml` and a `calls.scm`, its calls query replaced by `calls`.
    fn calls_panic(calls: &str) -> (&'static str, String) {
        let (name, config) = sorcerer_leyline_lang::all()
            .iter()
            .filter(|l| l.calls_scm().is_some())
            .find_map(|l| config_of(l).map(|c| (l.name, c)))
            .expect("a language gives a deps.toml and a calls.scm");
        let ready = testing::ready(name);
        let panicked =
            std::panic::catch_unwind(|| check_queries_of(name, config, Some(calls), ready))
                .expect_err("a broken calls query panics");
        let said = panicked
            .downcast_ref::<String>()
            .expect("the panic says a formatted message")
            .clone();
        (name, said)
    }

    /// A calls query that does not compile is a panic naming the language's file.
    #[test]
    fn a_calls_query_that_does_not_compile_names_its_file() {
        let (name, said) = calls_panic("(no_such_node_kind) @callee");
        let start = format!("languages/{name}/calls.scm: ");
        assert!(said.starts_with(&start), "{said}");
    }

    /// A calls query that compiles but captures no `callee` is a panic naming the
    /// language's file and the capture.
    #[test]
    fn a_calls_query_without_the_capture_callee_names_its_file() {
        let (name, said) = calls_panic("(identifier) @called");
        assert_eq!(
            said,
            format!("languages/{name}/calls.scm: no capture `callee`")
        );
    }
}
