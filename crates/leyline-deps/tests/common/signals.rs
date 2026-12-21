//! Whether a signal can end a program on this system, asked of a stand-in.

use std::path::Path;
use std::process::{Command, Stdio};

use sorcerer_leyline_platform::process::ended_by_signal;
use sorcerer_leyline_testkit::StandIn;

/// Whether a stand-in that ends itself as a signal would is seen as ended by a signal:
/// `true` where the system has signals. A test of a run that a signal ends asks this
/// first, so that it decides by what a program does here and not by the code it tests.
/// The probe is written in `dir` as `signal-probe`.
///
/// A probe that cannot be started, or that ends in any other way than by a signal or with
/// the code 1 its step gives where there are no signals (a stand-in that cannot do its
/// steps ends with another code), fails the test: a broken stand-in is never taken for a
/// system without signals.
pub fn a_signal_can_end_a_program(dir: &Path) -> bool {
    let probe = StandIn::new(dir, "signal-probe")
        .end_as_by_a_signal()
        .write();
    let out = Command::new(&probe)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("run {}: {e}", probe.display()));
    if ended_by_signal(out.status) {
        return true;
    }
    assert_eq!(
        out.status.code(),
        Some(1),
        "the probe {} ended neither by a signal nor with 1: {}",
        probe.display(),
        String::from_utf8_lossy(&out.stderr).trim_end()
    );
    false
}
