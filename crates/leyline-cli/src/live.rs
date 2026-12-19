//! `leyline city --watch`: the command keeps running and serves, on the loopback address
//! only and to whoever holds the address it printed, the description of what changed
//! between HEAD and the working folder.

mod answer;
mod board;
mod follow;
mod serve;
mod source;

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::deps::DepsArgs;
use crate::{Cli, Env, Failure, engine_ignore_file};

use answer::Asked;
use board::Board;
use source::Disk;

/// What the command line asks of `city --watch`.
pub struct Wanted<'a> {
    /// Only definitions whose file is this file or under this directory.
    pub path: Option<&'a str>,
    /// The port to listen on; a free one when `None`.
    pub port: Option<u16>,
    /// What uses what changed is also asked: `--deps`.
    pub deps: Option<DepsArgs>,
    /// The most bytes of line text the code may hold; `None`: the code is left out.
    pub code_limit: Option<u64>,
}

/// The digits of the token: 16 bytes, 32 hexadecimal digits.
const TOKEN_BYTES: usize = 16;

/// `leyline city --watch [PATH] [--port PORT]`: listens on the loopback address, prints
/// the address with its token, works out the answer and a new one after each change to
/// the folder or to HEAD, and serves the current one until interrupted. The empty string
/// when the command is stopped, once the answer in the making is done.
pub fn run(cli: &Cli, wanted: &Wanted) -> Result<String, Failure> {
    // What can never be answered fails before anything is printed.
    let env = Env::new(cli)?;
    let asked = Asked {
        path: wanted.path.map(str::to_string),
        deps: wanted.deps.clone(),
        code_limit: wanted.code_limit,
        ignore_file: engine_ignore_file(&env.repo, cli.ignore_file.as_deref()),
    };
    let source = Disk::new(&env, asked.ignore_file.as_deref())?;
    drop(env);
    let token = token()?;
    let (server, port) = serve::bind(wanted.port)?;
    let stopped = Arc::new(AtomicBool::new(false));
    on_interrupt(Arc::clone(&server), Arc::clone(&stopped))?;
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "http://127.0.0.1:{port}/?t={token}")
        .and_then(|()| stdout.flush())
        .map_err(|e| Failure::error(format!("cannot write output: {e}")))?;
    drop(stdout);
    let board = Arc::new(Board::new());
    let following = follow_on_a_thread(cli, asked, source, &board, &stopped);
    let guard = Arc::new(serve::Guard { port, token });
    serve::serve(&server, &guard, &board, &stopped)?;
    // A panic of the thread was its own; the command stops all the same.
    let _ = following.join();
    Ok(String::new())
}

/// A token made for this run, from the system's randomness.
fn token() -> Result<String, Failure> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| Failure::error(format!("cannot make a token: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// On the first interrupt the server stops waiting for requests; on a second the process
/// ends at once.
fn on_interrupt(server: Arc<tiny_http::Server>, stopped: Arc<AtomicBool>) -> Result<(), Failure> {
    ctrlc::set_handler(move || {
        if stopped.swap(true, Ordering::SeqCst) {
            std::process::exit(130);
        }
        server.unblock();
    })
    .map_err(|e| Failure::error(format!("cannot catch the interrupt: {e}")))
}

/// Makes the answers on a thread of its own, which owns what it needs, until `stopped`
/// is set.
fn follow_on_a_thread(
    cli: &Cli,
    asked: Asked,
    mut source: Disk,
    board: &Arc<Board>,
    stopped: &Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    let cli = cli.clone();
    let (board, stopped) = (Arc::clone(board), Arc::clone(stopped));
    std::thread::spawn(move || follow::follow(&cli, &asked, &board, &mut source, &stopped))
}
