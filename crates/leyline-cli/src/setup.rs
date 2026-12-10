//! `montjoie setup`: installs each language's pinned indexer into the user's folder
//! (design 6.2). The only command that installs or fetches anything; it needs no
//! repository.

use std::cell::RefCell;
use std::io::Write;

use sorcerer_leyline_deps::{SetupDone, SetupError, config_of, copy_dir, home, setup, setup_of};

use crate::Failure;
use crate::render::clean;

/// Standard output, written a line at a time and flushed, so that each line is out
/// before the step it describes. The first error is kept and nothing more is written.
struct Lines {
    error: RefCell<Option<std::io::Error>>,
}

impl Lines {
    fn say(&self, line: &str) {
        let mut error = self.error.borrow_mut();
        if error.is_some() {
            return;
        }
        let mut stdout = std::io::stdout().lock();
        if let Err(e) = writeln!(stdout, "{}", clean(line)).and_then(|()| stdout.flush()) {
            *error = Some(e);
        }
    }

    /// None while every line was written. Once one could not be: success when the
    /// reader closed standard output (`| head -1`), as for every command; else a
    /// failure.
    fn ended(&self) -> Option<Result<String, Failure>> {
        let error = self.error.borrow();
        let e = error.as_ref()?;
        Some(if e.kind() == std::io::ErrorKind::BrokenPipe {
            Ok(String::new())
        } else {
            Err(Failure::error(format!("cannot write output: {e}")))
        })
    }
}

/// `montjoie: INDEXER could not be installed: REASON.`, and for a program not found, what
/// to install or set; for a variable that names what cannot be run, to correct or unset
/// it.
fn cannot_install(indexer: &str, error: SetupError) -> Failure {
    let (reason, advice) = match error {
        SetupError::Missing {
            program,
            program_env,
        } => (
            format!("{program} was not found"),
            Some(format!("Install {program} or set {program_env}.")),
        ),
        SetupError::Unusable { program_env, .. } => (
            format!("{program_env} names a file that cannot be run"),
            Some(format!("Correct or unset {program_env}.")),
        ),
        SetupError::Installer { reason }
        | SetupError::NotProved { reason }
        | SetupError::Local { reason } => (reason, None),
        SetupError::Unsupported => (
            "setup runs only where an indexer can run, on a Unix system".to_string(),
            None,
        ),
    };
    let reason = reason.trim_end().trim_end_matches('.');
    let mut message = format!(
        "montjoie: {}",
        clean(&format!("{indexer} could not be installed: {reason}."))
    );
    if let Some(advice) = advice {
        message.push('\n');
        message.push_str(&clean(&advice));
    }
    Failure { code: 1, message }
}

/// `setup`: for each language with a recipe, in name order, installs and proves its
/// indexer, printing each line the library gives and then what was done. Stops at the
/// first that cannot be installed. Writes to standard output itself and returns
/// nothing to print.
pub fn run() -> Result<String, Failure> {
    let env = |name: &str| std::env::var_os(name);
    let path = std::env::var_os("PATH");
    let Some(home) = home(&env) else {
        return Err(Failure {
            code: 1,
            message: "montjoie: cannot tell where to install, as HOME is unset or not \
                      absolute; set MONTJOIE_HOME to a folder."
                .to_string(),
        });
    };
    let lines = Lines {
        error: RefCell::new(None),
    };
    let mut languages: Vec<&'static sorcerer_leyline_lang::Language> =
        sorcerer_leyline_lang::all().iter().collect();
    languages.sort_by_key(|l| l.name);
    for language in languages {
        let (Some(config), Some(recipe)) = (config_of(language), setup_of(language)) else {
            continue;
        };
        let say = |line: &str| lines.say(line);
        let done = setup(language, config, recipe, &home, &env, path.as_deref(), &say)
            .map_err(|e| cannot_install(&config.indexer, e))?;
        let folder = copy_dir(&home, language.name, &config.indexer, &recipe.version);
        let how = match done {
            SetupDone::Installed => "installed",
            SetupDone::AlreadyInstalled => "already installed",
        };
        lines.say(&format!(
            "{} {}: {how} in {}",
            config.indexer,
            recipe.version,
            folder.display()
        ));
        if let Some(ended) = lines.ended() {
            // What was installed stays; the rest is not done.
            return ended;
        }
    }
    Ok(String::new())
}
