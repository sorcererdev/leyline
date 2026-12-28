//! `dupes`: the families of copies among a commit's definitions, at four levels, once the
//! history reachable from it is indexed; those with a member at or under a path when one
//! is given.

use sorcerer_leyline_dupes::domain::def::{Def, Level};
use sorcerer_leyline_dupes::domain::exact::whole_sizes;
use sorcerer_leyline_dupes::domain::params::{ALIKE_RUN, Params};
use sorcerer_leyline_dupes::domain::report::{Section, report};
use sorcerer_leyline_dupes::usecases::gather::definitions;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::params::DUPES_MIN_SIZE;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::paths::within;
use crate::domain::reports::dupes::Dupes;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;
use crate::usecases::index_history::index_revs;

/// What `dupes` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The PATH, when one is given: only the families with a member at or under it are
    /// kept.
    pub(crate) under: Option<PathAsked>,
    /// The loosest level reported: `Alike` reports all four.
    pub(crate) level: Level,
    pub(crate) data: DataLanguages,
    pub(crate) sizes: WholeSizes,
}

/// A PATH as typed, and the same made a path from the repository's root (`src/shop` for
/// `shop` typed in `src/`).
pub(crate) struct PathAsked {
    /// As typed: a PATH that matches no file is said so.
    pub(crate) typed: String,
    /// From the repository's root: what the files are kept by.
    pub(crate) from_root: String,
}

/// Whether the files of data and prose languages (`data` in their `language.toml`) are
/// among those the families are found in.
#[derive(Clone, Copy)]
pub(crate) enum DataLanguages {
    /// Left out whole, before any family is formed.
    LeftOut,
    /// Reported as the files of any other language are.
    Reported,
}

/// Whether the whole size of each definition is wanted: the JSON gives it, the text does
/// not.
#[derive(Clone, Copy)]
pub(crate) enum WholeSizes {
    NotWanted,
    Wanted,
}

/// Indexes the history reachable from the commit and says so, gathers its definitions
/// (each file parsed again, under the file budget), says when the PATH matches no file,
/// leaves out the files of data languages unless asked for, finds the families and keeps
/// those with a member under the PATH; last, only when wanted, each definition's whole
/// size.
pub(crate) fn dupes<R, S, N>(
    reading: &mut Reading<'_, R, S, N>,
    request: &Request,
) -> Result<Dupes, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
{
    index_revs(reading, std::slice::from_ref(&request.commit))?;
    let mut definitions = gathered(reading, &request.commit)?;
    let paths = file_paths(&definitions);
    let under = |path: &str| {
        request
            .under
            .as_ref()
            .is_none_or(|asked| within(path, &asked.from_root))
    };
    if let Some(asked) = &request.under
        && !paths.iter().any(|path| under(path))
    {
        reading.view.notes.no_file_matches(&asked.typed);
    }
    if let DataLanguages::LeftOut = request.data {
        leave_out_data(&mut definitions, &paths);
    }
    let found = report(
        &definitions,
        request.level,
        &Params::new(u64::from(DUPES_MIN_SIZE)),
    );
    let kept = |section: Section| kept_under(section, &definitions, &paths, &under);
    let (code, tests) = (kept(found.code), kept(found.tests));
    let whole_sizes = match request.sizes {
        WholeSizes::NotWanted => None,
        WholeSizes::Wanted => Some(whole_sizes(&definitions)),
    };
    Ok(Dupes {
        commit: request.commit.clone(),
        definitions,
        code,
        tests,
        whole_sizes,
    })
}

/// The commit's definitions with what finding families needs of each, read from the
/// store and a parse of each file. A file over its budget fails with the budget's
/// seconds, which its failure names.
fn gathered<R, S, N>(reading: &Reading<'_, R, S, N>, commit: &CommitId) -> Result<Vec<Def>, Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    let view = &reading.view;
    definitions(view.repo, &*reading.store, commit, view.options, ALIKE_RUN).map_err(|failed| {
        Error::Gather {
            failed,
            budget_seconds: view.options.file_budget_seconds,
        }
    })
}

/// The path of each file, by its number: the address of its module, its first
/// definition (empty for a number with none).
fn file_paths(definitions: &[Def]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for d in definitions.iter().filter(|d| d.index == 0) {
        paths.resize(d.file as usize + 1, String::new());
        paths[d.file as usize] = d.address.clone();
    }
    paths
}

/// Leaves out the definitions of the files of a data or prose language.
fn leave_out_data(definitions: &mut Vec<Def>, paths: &[String]) {
    let is_data = |file: u32| for_path(&paths[file as usize]).is_some_and(|l| l.config.data);
    definitions.retain(|d| !is_data(d.file));
}

/// The families of `section` with a member whose file is `under` the PATH, counted again.
fn kept_under(
    section: Section,
    definitions: &[Def],
    paths: &[String],
    under: &impl Fn(&str) -> bool,
) -> Section {
    Section::of(
        section
            .families
            .into_iter()
            .filter(|f| {
                f.members
                    .iter()
                    .any(|m| under(&paths[definitions[m.def].file as usize]))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};

    /// A body long enough to be reported: the same in each copy.
    const BODY: &str = "    total = 0\n    for item in items:\n        if item > limit:\n            \
                        total += item * 2\n        else:\n            total -= item\n    \
                        return total\n";

    /// A repository of one commit: `src/a.py` and `top.py` each hold a copy of `count`,
    /// and `notes.md` is prose.
    fn two_copies() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("src/a.py", format!("def count(items, limit):\n{BODY}"));
        repo.write("top.py", format!("def count(items, limit):\n{BODY}"));
        repo.write("notes.md", "# Notes\n\nSome words.\n");
        repo.commit("two copies");
        repo
    }

    /// The request for HEAD of `bench`, with `under` as typed and from the root.
    fn asked(bench: &mut Bench, under: Option<(&str, &str)>, sizes: WholeSizes) -> Request {
        Request {
            commit: bench.env.resolve("HEAD").unwrap(),
            under: under.map(|(typed, from_root)| PathAsked {
                typed: typed.to_string(),
                from_root: from_root.to_string(),
            }),
            level: Level::Alike,
            data: DataLanguages::LeftOut,
            sizes,
        }
    }

    /// What `dupes` gives over `bench`'s store for `request`, and the notes heard.
    fn dupes_of(bench: &Bench, request: &Request) -> (Result<Dupes, Error>, Vec<String>) {
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let given = dupes(&mut bench.reading(&mut store, &heard), request);
        (given, heard.notes())
    }

    /// The addresses of the members of each family of `section`.
    fn families(report: &Dupes, section: &Section) -> Vec<Vec<String>> {
        section
            .families
            .iter()
            .map(|f| {
                f.members
                    .iter()
                    .map(|m| report.definitions[m.def].address.clone())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_family_under_the_path_is_kept_and_the_sizes_are_given_only_when_wanted() {
        let mut bench = Bench::new(two_copies());
        let request = asked(&mut bench, Some(("src", "src")), WholeSizes::NotWanted);
        let (report, heard) = dupes_of(&bench, &request);
        let report = report.unwrap();
        assert_eq!(heard, ["history_indexed 1"]);
        assert_eq!(
            families(&report, &report.code),
            [["src/a.py:count", "top.py:count"]]
        );
        assert!(report.tests.families.is_empty());
        assert!(report.whole_sizes.is_none());
        // The prose file is left out whole.
        assert!(
            report
                .definitions
                .iter()
                .all(|d| !d.address.starts_with("notes.md"))
        );

        let request = asked(&mut bench, None, WholeSizes::Wanted);
        let (report, _) = dupes_of(&bench, &request);
        let report = report.unwrap();
        let sizes = report.whole_sizes.expect("the sizes were wanted");
        assert_eq!(sizes, whole_sizes(&report.definitions));
    }

    #[test]
    fn a_path_matching_no_file_is_said_once_as_typed_after_the_history() {
        let mut bench = Bench::new(two_copies());
        let request = asked(
            &mut bench,
            Some(("./no/such/", "no/such")),
            WholeSizes::NotWanted,
        );
        let (report, heard) = dupes_of(&bench, &request);
        let report = report.unwrap();
        assert_eq!(heard, ["history_indexed 1", "no_file_matches ./no/such/"]);
        assert!(report.code.families.is_empty());
    }

    #[test]
    fn a_file_over_its_budget_in_the_gathering_fails_after_the_history_with_the_budget() {
        let mut bench = Bench::new(two_copies());
        let request = asked(&mut bench, None, WholeSizes::NotWanted);
        dupes_of(&bench, &request).0.unwrap();
        // The history is indexed: only the gathering parses, and a nanosecond is spent
        // before it does.
        bench.env.options.file_budget_seconds = 0.000_000_001;
        let (failed, heard) = dupes_of(&bench, &request);
        assert!(
            matches!(
                &failed,
                Err(Error::Gather {
                    failed: sorcerer_leyline_dupes::error::GatherError::OverBudget { path },
                    budget_seconds,
                }) if path == "notes.md" && *budget_seconds == 0.000_000_001
            ),
            "{:?}",
            failed.err()
        );
        assert_eq!(heard, ["history_indexed 1"]);
    }
}
