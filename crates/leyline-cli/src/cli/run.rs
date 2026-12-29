//! The program: parses the arguments, installs the stop handler, sends each command to
//! what answers it, and writes its output.

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;

use crate::adapters::city_description;
use crate::adapters::env::GlobalOptions;
use crate::adapters::live;
use crate::cli::args::{Cli, Command};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::history_questions::{run_changes, run_copies, run_origin};
use crate::cli::question::{run_reach, run_users, run_uses};
use crate::cli::{changed, city, defs, diff, doctor, dupes, index, lineage, rename, setup, show};
use crate::domain::deps_request::DepsArgs;
use crate::domain::events::Listed;
use crate::domain::folder_keys::{WORKTREE, refuse_deps_at_worktree};
use crate::error::Error;
use crate::usecases::city::CodeLimit;

/// The command's output and its exit status.
fn run(cli: Cli) -> Result<(String, u8), Failure> {
    let global = cli.global_options();
    let out = match &cli.command {
        // Before anything looks for a repository: `setup` runs anywhere.
        Command::Setup => setup::run(),
        Command::Defs { .. } | Command::Show { .. } | Command::Index { .. } => {
            of_a_revision(&cli, &global)
        }
        Command::Lineage { .. } | Command::Diff { .. } | Command::Dupes { .. } => {
            of_the_history(&cli, &global)
        }
        Command::Users { .. }
        | Command::Uses { .. }
        | Command::Reach { .. }
        | Command::Changed { .. }
        | Command::Changes { .. }
        | Command::Origin { .. }
        | Command::Copies { .. } => of_a_question(&cli, &global),
        Command::City { .. } => of_a_city(&cli, &global),
        Command::Rename {
            target,
            new,
            dry_run,
            json,
        } => {
            let format = Format::from_json_flag(*json);
            return rename::run(&global, target, new, *dry_run, format);
        }
        Command::Doctor { json } => doctor::run(&global, Format::from_json_flag(*json)),
    };
    out.map(|out| (out, 0))
}

/// `city`, and with `--watch` the command that keeps running and serves its answer.
fn of_a_city(cli: &Cli, global: &GlobalOptions) -> Result<String, Failure> {
    let Command::City {
        a,
        b,
        path,
        out,
        json,
        deps,
        indexer_budget,
        no_code,
        code_limit,
        watch,
        port,
    } = &cli.command
    else {
        unreachable!("`run` sends this function the command it answers")
    };
    let deps = deps.then_some(DepsArgs {
        run: true,
        budget_seconds: *indexer_budget,
        errors_file: false,
    });
    let code_limit = if *no_code {
        CodeLimit::LeftOut
    } else {
        CodeLimit::Bytes(*code_limit)
    };
    if let Some(watch) = watch {
        let watch = live::Watch {
            path: watch.as_deref(),
            port: *port,
            deps,
            code_limit,
        };
        return city::watch(global, &watch);
    }
    let asked = city_description::Asked {
        path: path.as_deref(),
        deps: deps.as_ref(),
        code_limit,
    };
    city::run(
        global,
        a.as_deref().unwrap_or("HEAD"),
        b.as_deref().unwrap_or(WORKTREE),
        &asked,
        out.as_deref(),
        Format::from_json_flag(*json),
    )
}

/// The commands that answer for the revisions they name: `defs`, `show` and `index`.
fn of_a_revision(cli: &Cli, global: &GlobalOptions) -> Result<String, Failure> {
    match &cli.command {
        Command::Defs { path, at, json } => {
            defs::run(global, path.as_deref(), at, Format::from_json_flag(*json))
        }
        Command::Show {
            target,
            at,
            json,
            deps,
            indexer_budget,
        } => {
            if *deps {
                refuse_deps_at_worktree(at)?;
            }
            let deps = DepsArgs {
                run: *deps,
                budget_seconds: *indexer_budget,
                errors_file: false,
            };
            show::run(global, target, at, &deps, Format::from_json_flag(*json))
        }
        Command::Index {
            revs,
            json,
            deps,
            retry,
            indexer_budget,
        } => {
            let deps = deps.then_some(DepsArgs {
                run: true,
                budget_seconds: *indexer_budget,
                errors_file: true,
            });
            index::run(
                global,
                revs,
                deps.as_ref(),
                *retry,
                Format::from_json_flag(*json),
            )
        }
        Command::Setup
        | Command::Lineage { .. }
        | Command::Diff { .. }
        | Command::Dupes { .. }
        | Command::Users { .. }
        | Command::Uses { .. }
        | Command::Reach { .. }
        | Command::Changed { .. }
        | Command::Changes { .. }
        | Command::Origin { .. }
        | Command::Copies { .. }
        | Command::City { .. }
        | Command::Rename { .. }
        | Command::Doctor { .. } => {
            unreachable!("`run` sends this function the commands it answers")
        }
    }
}

/// The commands that answer from the history of a revision: `lineage`, `diff` and
/// `dupes`.
fn of_the_history(cli: &Cli, global: &GlobalOptions) -> Result<String, Failure> {
    match &cli.command {
        Command::Lineage {
            target,
            at,
            all,
            json,
        } => {
            let listed = if *all {
                Listed::Every
            } else {
                Listed::LeaveOutQuiet
            };
            lineage::run(global, target, at, listed, Format::from_json_flag(*json))
        }
        Command::Diff {
            a,
            b,
            all,
            json,
            no_deps,
            indexer_budget,
        } => {
            let deps = (!no_deps).then_some(DepsArgs {
                run: true,
                budget_seconds: *indexer_budget,
                errors_file: false,
            });
            let format = Format::from_json_flag(*json);
            diff::run(global, a, b, *all, format, deps.as_ref())
        }
        Command::Dupes {
            path,
            at,
            level,
            data,
            json,
        } => dupes::run(
            global,
            path.as_deref(),
            at,
            *level,
            dupes::data_languages(*data),
            Format::from_json_flag(*json),
        ),
        Command::Setup
        | Command::Defs { .. }
        | Command::Show { .. }
        | Command::Index { .. }
        | Command::Users { .. }
        | Command::Uses { .. }
        | Command::Reach { .. }
        | Command::Changed { .. }
        | Command::Changes { .. }
        | Command::Origin { .. }
        | Command::Copies { .. }
        | Command::City { .. }
        | Command::Rename { .. }
        | Command::Doctor { .. } => {
            unreachable!("`run` sends this function the commands it answers")
        }
    }
}

/// The commands that ask a question: `users`, `uses`, `reach`, `changed`, `changes`,
/// `origin` and `copies`.
fn of_a_question(cli: &Cli, global: &GlobalOptions) -> Result<String, Failure> {
    match &cli.command {
        Command::Users {
            target,
            path,
            asked,
        } => run_users(
            global,
            target,
            path.as_deref(),
            asked,
            Format::from_json_flag(asked.json),
        ),
        Command::Uses { target, asked } => {
            run_uses(global, target, asked, Format::from_json_flag(asked.json))
        }
        Command::Reach { a, b, asked } => {
            run_reach(global, a, b, asked, Format::from_json_flag(asked.json))
        }
        Command::Changed { a, b, path, json } => changed::run(
            global,
            a.as_deref().unwrap_or("HEAD"),
            b.as_deref().unwrap_or(WORKTREE),
            path.as_deref(),
            Format::from_json_flag(*json),
        ),
        Command::Changes {
            target,
            since,
            at,
            json,
        } => run_changes(
            global,
            target,
            since.as_deref(),
            at,
            Format::from_json_flag(*json),
        ),
        Command::Origin { target, at, json } => {
            run_origin(global, target, at, Format::from_json_flag(*json))
        }
        Command::Copies { target, at, json } => {
            run_copies(global, target, at, Format::from_json_flag(*json))
        }
        Command::Setup
        | Command::Defs { .. }
        | Command::Show { .. }
        | Command::Index { .. }
        | Command::Lineage { .. }
        | Command::Diff { .. }
        | Command::Dupes { .. }
        | Command::City { .. }
        | Command::Rename { .. }
        | Command::Doctor { .. } => {
            unreachable!("`run` sends this function the commands it answers")
        }
    }
}

/// How long a signal's handler waits for the runner to stop what it started before the
/// command exits all the same: a stop that does not end must not hold the command.
pub(crate) const STOP_PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

/// The exit status `city --watch` ends with when a signal ends it at once, as a shell
/// gives one an interrupt ended.
pub(crate) const SIGNALLED: i32 = 130;

/// For every command but `city --watch`, which handles the signals itself: when the
/// command is asked to stop from outside (an interrupt, terminate, hangup or quit signal;
/// on Windows a console's event), the indexer or installer it runs is stopped with all it
/// started, for [`STOP_PATIENCE`] at most, and the command then ends as a program so
/// stopped ends on its system (by that signal; on Windows with 130), printing nothing more
/// and doing nothing more of its work. Installed here, once, for all of them: any of them
/// may run the indexer, its version question or the installer.
///
/// A signal the command was started with ignored (a hangup under `nohup`, an interrupt in
/// the background of a script) stays ignored, and the others are handled all the same.
/// When the system refuses, nothing is handled and the signals end the command as they
/// did before any was.
fn on_signal_stop_and_end(cli: &Cli) {
    // The one test of which command handles the signals itself: `city` runs the live
    // command exactly when `watch` is given, and only the live command sets its own.
    if matches!(cli.command, Command::City { watch: Some(_), .. }) {
        return;
    }
    let _ = sorcerer_leyline_platform::process::on_stop_signal(|| {
        sorcerer_leyline_deps::end_runs(STOP_PATIENCE);
    });
}

/// The `leyline` program: parses the arguments (an error in them is clap's to say),
/// installs the stop handler, runs the command, writes its output to stdout and exits
/// with its status. A command's failure is written to stderr, its message on a line, and
/// the program exits with its code. A reader of stdout that stops early (`| head -1`) is
/// no failure; any other write to stdout that fails is said, with exit code 1.
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    on_signal_stop_and_end(&cli);
    match run(cli) {
        Ok((out, code)) => {
            let mut stdout = std::io::stdout().lock();
            match stdout
                .write_all(out.as_bytes())
                .and_then(|()| stdout.flush())
            {
                Ok(()) => ExitCode::from(code),
                // A reader that stops early (`| head -1`) is not an error worth a message.
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::from(code),
                Err(e) => {
                    eprintln!(
                        "{}",
                        Failure::from(Error::OutputNotWritten { why: e }).message
                    );
                    ExitCode::FAILURE
                }
            }
        }
        Err(f) => {
            eprintln!("{}", f.message);
            ExitCode::from(f.code)
        }
    }
}
