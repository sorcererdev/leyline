//! Compiles the stand-in program (`src/bin/leyline-stand-in.rs`) for the target being built,
//! with the compiler cargo names, and passes its path on as `LEYLINE_STAND_IN`, which
//! `src/stand_in.rs` copies from. The program uses the standard library only, so bare
//! `rustc` compiles it, offline. It is small: no debug information, optimised for size,
//! symbols stripped, so that the hundreds of copies the tests write cost little.

use std::path::PathBuf;
use std::process::Command;

const SOURCE: &str = "src/bin/leyline-stand-in.rs";
/// The file of the platform crate that the program includes by path.
const NEEDS: &str = "../leyline-platform/src/stand_in_needs.rs";

fn main() {
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed={NEEDS}");
    let var = |name: &str| {
        std::env::var_os(name).unwrap_or_else(|| panic!("cargo sets {name} for a build script"))
    };
    let out = PathBuf::from(var("OUT_DIR")).join("leyline-stand-in-program");
    let compiled = Command::new(var("RUSTC"))
        .args(["--edition", "2024", "--crate-type", "bin"])
        .args(["--crate-name", "leyline_stand_in"])
        .arg("--target")
        .arg(var("TARGET"))
        .args([
            "-C",
            "debuginfo=0",
            "-C",
            "opt-level=s",
            "-C",
            "strip=symbols",
        ])
        .arg("-o")
        .arg(&out)
        .arg(SOURCE)
        .output()
        .unwrap_or_else(|e| panic!("cannot run the compiler: {e}"));
    assert!(
        compiled.status.success(),
        "the stand-in program did not compile:\n{}{}",
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
    println!("cargo:rustc-env=LEYLINE_STAND_IN={}", out.display());
}
