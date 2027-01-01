//! For tests, in this crate and the others: the grammars, the folder they are loaded
//! from, and a registered language ready by its name.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::adapters::core_grammars::CoreGrammars;
use crate::domain::ready::Ready;
use crate::domain::registry::by_name;
use crate::ports::grammars::Grammars;

/// The folder `LEYLINE_GRAMMARS` names, where `scripts/test-grammars.sh` built the
/// grammars the tests load. Panics, naming the script, when the variable is not set or
/// the folder is not there.
pub fn grammars_folder() -> PathBuf {
    let dir = std::env::var_os("LEYLINE_GRAMMARS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            panic!(
                "LEYLINE_GRAMMARS is not set: it names the folder of the tests' grammars, \
                 which scripts/test-grammars.sh builds"
            )
        });
    assert!(
        dir.is_dir(),
        "{} is not there: scripts/test-grammars.sh builds the tests' grammars into \
         target/test-grammars, or into $CARGO_TARGET_DIR/test-grammars when CARGO_TARGET_DIR \
         is set, and LEYLINE_GRAMMARS must name that folder",
        dir.display()
    );
    dir
}

/// The grammars the tests parse with: those in [`grammars_folder`], one value for the
/// process. Nothing is fetched.
pub fn grammars() -> &'static CoreGrammars {
    static GRAMMARS: OnceLock<CoreGrammars> = OnceLock::new();
    GRAMMARS.get_or_init(|| CoreGrammars::in_folder(grammars_folder()))
}

/// The registered language `name`, ready to parse. Panics on a name that is not
/// registered, or whose grammar cannot be had.
pub fn ready(name: &str) -> &'static Ready {
    let language = by_name(name).unwrap_or_else(|| panic!("no registered language {name}"));
    grammars().ready(language).unwrap_or_else(|e| panic!("{e}"))
}
