//! `leyline city --watch`: the command keeps running and serves, on the loopback address
//! only and to whoever holds the address it printed, the description of what changed
//! between HEAD and the working folder.

use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::adapters::env::{Env, GlobalOptions, engine_ignore_file};
use crate::domain::deps_request::DepsArgs;
use crate::error::{Error, Unfollowed};
use crate::usecases::city::CodeLimit;

use super::answer::Asked;
use super::bell::Bell;
use super::board::Board;
use super::follow::Words;
use super::source::Source;
use super::{follow, reach, serve, source};

/// What the command line asks of `city --watch`, beside the global options.
pub(crate) struct Watch<'a> {
    /// Only definitions whose file is this file or under this directory.
    pub(crate) path: Option<&'a str>,
    /// The port to listen on; a free one when `None`.
    pub(crate) port: Option<u16>,
    /// What uses what changed is also asked: `--deps`.
    pub(crate) deps: Option<DepsArgs>,
    /// Whether the code is carried (`--no-code`), and up to how many bytes of line text.
    pub(crate) code_limit: CodeLimit,
}

/// What the command line hands `city --watch` besides what is asked: the words it says
/// while it runs, and how a second interrupt ends the process.
pub(crate) struct Handed {
    /// The words of a failure, said on the page and on stderr when an answer cannot be
    /// made.
    pub(crate) words: Words,
    /// The line printed on stdout before anything is served, from the port listened on
    /// and the token: `http://127.0.0.1:PORT/?t=TOKEN`.
    pub(crate) address_line: fn(u16, &str) -> String,
    /// How a second interrupt ends the process.
    pub(crate) stopping: Stopping,
}

/// How a second interrupt ends the process: once a run of the indexer is stopped with
/// all it started, for `patience` at most, with the exit status `signalled`.
#[derive(Clone, Copy)]
pub(crate) struct Stopping {
    pub(crate) patience: Duration,
    pub(crate) signalled: i32,
}

/// The digits of the token: 16 bytes, 32 hexadecimal digits.
const TOKEN_BYTES: usize = 16;

/// `leyline city --watch [PATH] [--port PORT]`: listens on the loopback address, prints
/// the address with its token, works out the answer and a new one after each change to
/// the folder or to HEAD, and serves the current one until interrupted. With `--deps`
/// the indexer runs on a thread of its own, and the answers carry the reach once it is
/// in for HEAD's commit. `Ok` when the command is stopped, once the answer in the making
/// is done and a run of the indexer is stopped. When the folder can no longer be
/// followed, the command stops as it does then, and fails saying why. What it says and
/// how a second interrupt ends it are `handed`.
pub(crate) fn run(global: &GlobalOptions, watch: &Watch, handed: &Handed) -> Result<(), Error> {
    // What can never be answered fails before anything is printed.
    let env = Env::new(global)?;
    let asked = Asked {
        global: global.clone(),
        path: watch.path.map(str::to_string),
        deps: watch.deps.clone(),
        code_limit: watch.code_limit,
        ignore_file: engine_ignore_file(&env.repo, global.ignore_file.as_deref()),
    };
    let source = source::Disk::new(&env, asked.ignore_file.as_deref())?;
    drop(env);
    let token = token()?;
    let (server, port) = serve::bind(watch.port)?;
    let bell = Arc::new(Bell::default());
    on_interrupt(Arc::clone(&server), Arc::clone(&bell), handed.stopping)?;
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{}", (handed.address_line)(port, &token))
        .and_then(|()| stdout.flush())
        .map_err(|why| Error::OutputNotWritten { why })?;
    drop(stdout);
    let board = Arc::new(Board::new(asked.deps.is_some()));
    let reaching = asked
        .deps
        .is_some()
        .then(|| reach_on_a_thread(asked.clone(), handed.words, &board, &bell));
    let following = follow_on_a_thread(
        without_runs(asked),
        handed.words,
        source,
        (&board, &bell),
        Arc::clone(&server),
    );
    let guard = Arc::new(serve::Guard { port, token });
    let served = serve::serve(&server, &guard, &board, bell.stopped());
    // The server failed: the threads are stopped all the same.
    bell.stop();
    sorcerer_leyline_deps::stop_runs();
    // A panic outside an answer was the thread's own; the command stops all the same.
    let ended = following.join().ok().flatten();
    if let Some(reaching) = reaching {
        let _ = reaching.join();
    }
    served?;
    match ended {
        Some(why) => Err(Error::NoLongerFollowing { why }),
        None => Ok(()),
    }
}

/// What the answering thread asks: as `asked`, but it never runs the indexer. It asks
/// for the reach only when the reach is in for HEAD's commit, which is then stored.
fn without_runs(mut asked: Asked) -> Asked {
    if let Some(deps) = &mut asked.deps {
        deps.run = false;
    }
    asked
}

/// A token made for this run, from the system's randomness.
fn token() -> Result<String, Error> {
    let mut bytes = [0u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|why| Error::NoToken { why })?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// On the first interrupt, `SIGTERM` or `SIGHUP`, a run of the indexer is stopped, the
/// threads are told to end and the server stops waiting for requests; on a second the
/// process ends at once, as `stopping` says: once a run of the indexer is stopped with
/// all it started (for its patience at most), with its exit status.
fn on_interrupt(
    server: Arc<tiny_http::Server>,
    bell: Arc<Bell>,
    stopping: Stopping,
) -> Result<(), Error> {
    ctrlc::set_handler(move || {
        if bell.stop() {
            sorcerer_leyline_deps::end_runs(stopping.patience);
            std::process::exit(stopping.signalled);
        }
        sorcerer_leyline_deps::stop_runs();
        server.unblock();
    })
    .map_err(|why| Error::InterruptNotCaught { why })
}

/// Makes the answers on a thread of its own, which owns what it needs, until the bell
/// says the command stops. When the thread ends otherwise, because `source` can no
/// longer follow the folder or by a panic outside an answer, it stops the command as an
/// interrupt does: the bell, a run of the indexer, the server's wait for requests; and
/// gives why.
fn follow_on_a_thread(
    asked: Asked,
    words: Words,
    mut source: impl Source + Send + 'static,
    (board, bell): (&Arc<Board>, &Arc<Bell>),
    server: Arc<tiny_http::Server>,
) -> JoinHandle<Option<Unfollowed>> {
    let (board, bell) = (Arc::clone(board), Arc::clone(bell));
    std::thread::spawn(move || {
        let followed = catch_unwind(AssertUnwindSafe(|| {
            follow::follow(&asked, words, &board, &mut source, &bell)
        }));
        // Stopping already: the end is the stop's.
        if bell.stop() {
            return None;
        }
        sorcerer_leyline_deps::stop_runs();
        server.unblock();
        Some(why_ended(followed))
    })
}

/// Why the answering thread ended while the command was not stopping, from what `follow`
/// gave or the panic it raised.
fn why_ended(followed: std::thread::Result<Result<(), Unfollowed>>) -> Unfollowed {
    match followed {
        Ok(Err(why)) => why,
        Ok(Ok(())) => Unfollowed::AnswersEnded,
        Err(payload) => Unfollowed::Panicked {
            text: follow::panic_text(payload.as_ref()),
        },
    }
}

/// Has the indexer run on a thread of its own, which owns what it needs, until the bell
/// says the command stops.
fn reach_on_a_thread(
    asked: Asked,
    words: Words,
    board: &Arc<Board>,
    bell: &Arc<Bell>,
) -> JoinHandle<()> {
    let (board, bell) = (Arc::clone(board), Arc::clone(bell));
    std::thread::spawn(move || reach::reach(&asked, words, &board, &bell))
}

#[cfg(test)]
mod tests {
    use super::why_ended;
    use crate::cli::failure::words;
    use crate::error::{Error, Unfollowed};

    /// The words of why it ended, as the command line says them.
    fn said(why: Unfollowed) -> String {
        words(&Error::NoLongerFollowing { why })
    }

    /// The ending's own effects (the bell, a run of the indexer stopped, the server's
    /// wait) are not run here: stopping the runs holds for the whole process, and other
    /// tests of this binary run stand-in indexers.
    #[test]
    fn why_the_answers_ended_is_said() {
        let lost = Unfollowed::WatchLimit { watching: 7 };
        assert_eq!(why_ended(Ok(Err(lost.clone()))), lost);
        let panicked =
            std::panic::catch_unwind(|| -> Result<(), Unfollowed> { panic!("in a wait") });
        assert_eq!(
            said(why_ended(panicked)),
            "leyline: no longer following: the engine panicked: in a wait"
        );
        assert_eq!(
            said(why_ended(Ok(Ok(())))),
            "leyline: no longer following: the answers ended"
        );
    }
}
