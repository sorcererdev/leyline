//! TEMPORARY, to be taken back once the cause it looks for is fixed: when the variable
//! `LEYLINE_TRACE_RUNS` is set, each run of the indexer (its version, its index) writes
//! to stderr how it was started and how it ended, with its whole output. Unset, nothing
//! is written and nothing changes.

use std::path::Path;
use std::process::Command;

use crate::runner::Ended;

/// The variable that turns the trace on.
const VARIABLE: &str = "LEYLINE_TRACE_RUNS";

/// How `command` is started, when the trace is on: its program, its arguments, its
/// working folder, and each variable the engine gives it (the environment is emptied
/// first, so these are all it has).
pub(crate) fn described(command: &Command) -> Option<String> {
    std::env::var_os(VARIABLE)?;
    let mut text = format!("trace: program {:?}\n", command.get_program());
    for arg in command.get_args() {
        text.push_str(&format!("trace: argument {arg:?}\n"));
    }
    text.push_str(&format!(
        "trace: working folder {:?}\n",
        command.get_current_dir()
    ));
    for (name, value) in command.get_envs() {
        text.push_str(&format!("trace: variable {name:?} = {value:?}\n"));
    }
    text.push_str(&format!(
        "trace: as the standard library has it: {command:?}\n"
    ));
    Some(text)
}

/// Writes `described` with how the run ended and the whole of each output file in
/// `outputs` (a name and its path), when the trace is on.
pub(crate) fn report(
    described: Option<String>,
    ended: &std::io::Result<Ended>,
    outputs: &[(&str, &Path)],
) {
    let Some(mut text) = described else {
        return;
    };
    let how = match ended {
        Err(e) => format!("could not be started or waited for: {e}"),
        Ok(Ended::Exited(status)) => format!("exited: {status}"),
        Ok(Ended::OverBudget) => "over its budget".to_string(),
        Ok(Ended::Stopped) => "stopped".to_string(),
    };
    text.push_str(&format!("trace: ended {how}\n"));
    for (name, path) in outputs {
        match std::fs::read(path) {
            Ok(bytes) => text.push_str(&format!(
                "trace: {name} ({} bytes) begins\n{}\ntrace: {name} ends\n",
                bytes.len(),
                String::from_utf8_lossy(&bytes)
            )),
            Err(e) => text.push_str(&format!("trace: {name} cannot be read: {e}\n")),
        }
    }
    eprint!("{text}");
}
