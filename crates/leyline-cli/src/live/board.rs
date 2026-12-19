//! What the threads share: the state, the current answer, the reach's state, and the
//! message that says them, which a stream waits on.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// Where the command stands.
#[derive(Clone, Copy)]
enum State {
    /// The first answer is being worked out.
    First,
    /// The current answer is the folder's.
    Following,
    /// An answer is being worked out while the current one is shown.
    Working,
    /// The last answer could not be made.
    Failed,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::First => "first",
            State::Following => "following",
            State::Working => "working",
            State::Failed => "failed",
        }
    }
}

/// The current answer: its number, counted from 1, when it was made, and its bytes.
struct Current {
    number: u64,
    made: u64,
    bytes: Arc<[u8]>,
}

struct Inner {
    state: State,
    current: Option<Current>,
    /// The reach's state; `None` without `--deps`.
    reach: Option<String>,
    /// The first line of the engine's message for a reach that failed.
    reason: Option<String>,
    /// The engine's message for an answer that could not be made.
    error: Option<String>,
    /// The message, and how many times it has changed.
    message: String,
    version: u64,
}

/// The message, one line of JSON, its keys in this order.
#[derive(Serialize)]
struct Message<'a> {
    state: &'static str,
    number: Option<u64>,
    made: Option<u64>,
    reach: Option<&'a str>,
    reason: Option<&'a str>,
    error: Option<&'a str>,
}

impl Inner {
    /// Writes the message again after a change, and counts it.
    fn said(&mut self) {
        let message = Message {
            state: self.state.name(),
            number: self.current.as_ref().map(|c| c.number),
            made: self.current.as_ref().map(|c| c.made),
            reach: self.reach.as_deref(),
            reason: self.reason.as_deref(),
            error: self.error.as_deref(),
        };
        self.message = serde_json::to_string(&message).expect("the message is plain JSON");
        self.version += 1;
    }
}

/// The board the threads share.
pub(crate) struct Board {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Board {
    /// The first answer being worked out, without a reach.
    pub(crate) fn new() -> Board {
        let mut inner = Inner {
            state: State::First,
            current: None,
            reach: None,
            reason: None,
            error: None,
            message: String::new(),
            version: 0,
        };
        inner.said();
        Board {
            inner: Mutex::new(inner),
            changed: Condvar::new(),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the board, writes the message again and wakes the streams.
    fn change(&self, how: impl FnOnce(&mut Inner)) {
        let mut inner = self.inner();
        how(&mut inner);
        inner.said();
        self.changed.notify_all();
    }

    /// An answer is being worked out: `working` while one is shown, else `first`.
    pub(crate) fn working(&self) {
        self.change(|inner| {
            inner.state = if inner.current.is_some() {
                State::Working
            } else {
                State::First
            };
            inner.error = None;
        });
    }

    /// An answer was made: it is the current one. One whose bytes are the current one's
    /// is that answer still, and keeps its number and time.
    pub(crate) fn made(&self, text: String) {
        let made = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.change(|inner| {
            let same = inner
                .current
                .as_ref()
                .is_some_and(|c| *c.bytes == *text.as_bytes());
            if !same {
                let number = inner.current.as_ref().map_or(1, |c| c.number + 1);
                inner.current = Some(Current {
                    number,
                    made,
                    bytes: Arc::from(text.into_bytes()),
                });
            }
            inner.state = State::Following;
            inner.error = None;
        });
    }

    /// The answer that would be made is the current one: it stays, and is the folder's.
    pub(crate) fn unchanged(&self) {
        self.change(|inner| {
            inner.state = if inner.current.is_some() {
                State::Following
            } else {
                State::First
            };
            inner.error = None;
        });
    }

    /// An answer could not be made, for this message of the engine's; the current answer,
    /// if there is one, stays.
    pub(crate) fn failed(&self, error: String) {
        self.change(|inner| {
            inner.state = State::Failed;
            inner.error = Some(error);
        });
    }

    /// The message, and the count of its changes.
    pub(crate) fn message(&self) -> (u64, String) {
        let inner = self.inner();
        (inner.version, inner.message.clone())
    }

    /// The message once it has changed since the count `seen`, and its count; `None` when
    /// it has not changed `within` this time.
    pub(crate) fn next(&self, seen: u64, within: Duration) -> Option<(u64, String)> {
        let (inner, _) = self
            .changed
            .wait_timeout_while(self.inner(), within, |inner| inner.version <= seen)
            .unwrap_or_else(PoisonError::into_inner);
        (inner.version > seen).then(|| (inner.version, inner.message.clone()))
    }

    /// The current answer's number and bytes; `None` while none has been made.
    pub(crate) fn answer(&self) -> Option<(u64, Arc<[u8]>)> {
        let inner = self.inner();
        inner
            .current
            .as_ref()
            .map(|c| (c.number, Arc::clone(&c.bytes)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::Board;

    #[test]
    fn nothing_changed_within_the_time_is_said() {
        let board = Board::new();
        let (seen, _) = board.message();
        let start = Instant::now();
        assert_eq!(board.next(seen, Duration::from_millis(20)), None);
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    /// The state's name and number in the message.
    fn said(board: &Board) -> (String, serde_json::Value) {
        let (_, message) = board.message();
        let parsed: serde_json::Value = serde_json::from_str(&message).unwrap();
        (
            parsed["state"].as_str().unwrap().to_string(),
            parsed["number"].clone(),
        )
    }

    #[test]
    fn working_is_said_while_an_answer_is_shown() {
        let board = Board::new();
        board.working();
        assert_eq!(said(&board), ("first".to_string(), serde_json::Value::Null));
        board.made("one".to_string());
        board.working();
        assert_eq!(said(&board), ("working".to_string(), 1.into()));
        board.unchanged();
        assert_eq!(said(&board), ("following".to_string(), 1.into()));
    }

    #[test]
    fn the_same_bytes_keep_their_number() {
        let board = Board::new();
        board.made("one".to_string());
        board.working();
        board.made("one".to_string());
        assert_eq!(said(&board), ("following".to_string(), 1.into()));
        assert_eq!(board.answer().unwrap().0, 1);
        board.made("two".to_string());
        assert_eq!(board.answer().unwrap().0, 2);
    }

    #[test]
    fn a_change_wakes_the_one_that_waits() {
        let board = Arc::new(Board::new());
        let (seen, _) = board.message();
        let waiting = {
            let board = Arc::clone(&board);
            std::thread::spawn(move || board.next(seen, Duration::from_secs(30)))
        };
        board.failed("leyline: no".to_string());
        let (version, message) = waiting.join().unwrap().expect("the change");
        assert!(version > seen);
        assert_eq!(message, board.message().1);
        assert!(message.contains("\"failed\""), "{message}");
    }
}
