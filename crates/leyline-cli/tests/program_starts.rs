//! Every test that starts the program starts it through `common/program.rs`, which names
//! the tests' grammar folder in `LEYLINE_GRAMMARS`. A test that started it any other way
//! would inherit whatever the variable is where the tests run, and with it unset or empty
//! the program fetches grammars over the network into the user's cache.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`, sorted.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn the_program_is_started_only_with_the_tests_grammars() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let helper = tests.join("common").join("program.rs");
    let this = tests.join("program_starts.rs");
    // A test that names another grammar folder on purpose: it sets the variable after
    // the helper has, through the helper's own commands.
    let own_folders = tests.join("grammars.rs");
    let variable = ["LEYLINE", "_GRAMMARS"].concat();
    // Ways to the program's path or to a command for it, and ways to undo the variable.
    let refused = [
        ["CARGO_BIN_EXE", "_leyline"].concat(),
        ["cargo", "_bin("].concat(),
        ["cargo", "_bin!("].concat(),
        ["env", "_clear("].concat(),
    ];
    let mut wrong = Vec::new();
    for file in sources(&tests) {
        if file == this || file == helper {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate() {
            let shown = || format!("{}:{}: {}", file.display(), n + 1, line.trim());
            if refused.iter().any(|r| line.contains(r.as_str())) {
                wrong.push(shown());
            }
            if line.contains(variable.as_str()) && file != own_folders {
                wrong.push(shown());
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "start the program with common::leyline_program, leyline_at or leyline_command, \
         which name the tests' grammars:\n{}",
        wrong.join("\n")
    );
    let helper_text = std::fs::read_to_string(&helper).unwrap();
    assert!(
        helper_text.contains(&format!(".env(\"{variable}\", testing::grammars_folder())")),
        "{} names the tests' grammars",
        helper.display()
    );
}
