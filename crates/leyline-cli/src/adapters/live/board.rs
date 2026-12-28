//! What the threads share: the state, the current answer, the reach's state, and the
//! message that says them, which a stream waits on.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sorcerer_leyline_history::CommitId;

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

/// The current answer: its number, counted from 1, when it was made, its bytes, the
/// commit the folder stood on, and whether the reach is in it.
struct Current {
    number: u64,
    made: u64,
    bytes: Arc<[u8]>,
    head: CommitId,
    with_reach: bool,
}

/// Where the reach stands, with `--deps`: what the thread that has the indexer run last
/// found.
enum Reach {
    /// Not yet had for any commit.
    Working,
    /// In for this commit: an answer for it may be asked with the reach.
    In(CommitId),
    /// Could not be had for this commit, for this reason: the first line of the engine's
    /// message, without `leyline: `.
    Failed(CommitId, String),
}

struct Inner {
    state: State,
    current: Option<Current>,
    /// The reach; `None` without `--deps`.
    reach: Option<Reach>,
    /// How many answers have been made or found unchanged: a reading of the folder that
    /// the reach's thread may follow.
    readings: u64,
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
    /// Writes the message again after a change, and counts it when it is another.
    fn said(&mut self) {
        let (reach, reason) = self.reach_said();
        let message = Message {
            state: self.state.name(),
            number: self.current.as_ref().map(|c| c.number),
            made: self.current.as_ref().map(|c| c.made),
            reach,
            reason,
            error: self.error.as_deref(),
        };
        let message = serde_json::to_string(&message).expect("the message is plain JSON");
        if message != self.message {
            self.message = message;
            self.version += 1;
        }
    }

    /// The reach as the message says it, with the reason for one that failed: `in` when
    /// the current answer was made with it; `failed` when it could not be had for the
    /// commit the current answer stands on; else `working`. `None` without `--deps`.
    fn reach_said(&self) -> (Option<&'static str>, Option<&str>) {
        let Some(reach) = &self.reach else {
            return (None, None);
        };
        let current = self.current.as_ref();
        if current.is_some_and(|c| c.with_reach) {
            return (Some("in"), None);
        }
        match reach {
            Reach::Failed(commit, reason) if current.is_some_and(|c| c.head == *commit) => {
                (Some("failed"), Some(reason))
            }
            _ => (Some("working"), None),
        }
    }

    /// The commit the current answer stands on, when the reach is neither in nor failed
    /// for it.
    fn reach_wanted(&self) -> Option<&CommitId> {
        let head = &self.current.as_ref()?.head;
        match self.reach.as_ref()? {
            Reach::In(commit) | Reach::Failed(commit, _) if commit == head => None,
            _ => Some(head),
        }
    }
}

/// The board the threads share.
pub(crate) struct Board {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl Board {
    /// The first answer being worked out; the reach being worked out `with_deps`, else
    /// never asked.
    pub(crate) fn new(with_deps: bool) -> Board {
        let mut inner = Inner {
            state: State::First,
            current: None,
            reach: with_deps.then_some(Reach::Working),
            readings: 0,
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

    /// Changes the board, writes the message again and wakes the streams and the reach's
    /// thread.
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

    /// An answer was made, on the folder standing on `head`, with the reach or not: it is
    /// the current one. One whose bytes are the current one's is that answer still, and
    /// keeps its number and time.
    pub(crate) fn made(&self, text: String, head: CommitId, with_reach: bool) {
        let made = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.change(|inner| {
            match &mut inner.current {
                Some(current) if *current.bytes == *text.as_bytes() => {
                    current.head = head;
                    current.with_reach = with_reach;
                }
                current => {
                    let number = current.as_ref().map_or(1, |c| c.number + 1);
                    *current = Some(Current {
                        number,
                        made,
                        bytes: Arc::from(text.into_bytes()),
                        head,
                        with_reach,
                    });
                }
            }
            inner.state = State::Following;
            inner.error = None;
            inner.readings += 1;
        });
    }

    /// The answer that would be made is the current one: it stays, and is the folder's.
    pub(crate) fn unchanged(&self) {
        self.change(|inner| {
            inner.readings += 1;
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

    /// Whether the reach is in for `head`, so that an answer for it may be asked with the
    /// reach.
    pub(crate) fn reach_in(&self, head: &CommitId) -> bool {
        matches!(&self.inner().reach, Some(Reach::In(commit)) if commit == head)
    }

    /// The reach was had for `head`, or could not be had for this reason. That it is in
    /// says nothing new until an answer is made with it; that it failed is said at once
    /// when the current answer stands on `head`.
    pub(crate) fn reached(&self, head: CommitId, had: Result<(), String>) {
        self.change(|inner| {
            inner.reach = Some(match had {
                Ok(()) => Reach::In(head),
                Err(reason) => Reach::Failed(head, reason),
            });
        });
    }

    /// Waits until an answer has been made or found unchanged since the count `after`
    /// and the reach is neither in nor failed for the commit it stands on: that commit
    /// and the count. `None` once `stop` is set and nothing is wanted; `stop` is looked
    /// at every `look`.
    pub(crate) fn reach_wanted(
        &self,
        after: u64,
        stop: &AtomicBool,
        look: Duration,
    ) -> Option<(CommitId, u64)> {
        let mut inner = self.inner();
        loop {
            if inner.readings > after
                && let Some(head) = inner.reach_wanted()
            {
                return Some((head.clone(), inner.readings));
            }
            if stop.load(Ordering::SeqCst) {
                return None;
            }
            inner = self
                .changed
                .wait_timeout(inner, look)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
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
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use sorcerer_leyline_history::CommitId;
    use sorcerer_leyline_store::Oid;

    use super::Board;

    /// A commit id made of the digit `n`.
    fn commit(n: u8) -> CommitId {
        CommitId(Oid(vec![n; 20]))
    }

    #[test]
    fn nothing_changed_within_the_time_is_said() {
        let board = Board::new(false);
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
        let board = Board::new(false);
        board.working();
        assert_eq!(said(&board), ("first".to_string(), serde_json::Value::Null));
        board.made("one".to_string(), commit(1), false);
        board.working();
        assert_eq!(said(&board), ("working".to_string(), 1.into()));
        board.unchanged();
        assert_eq!(said(&board), ("following".to_string(), 1.into()));
    }

    #[test]
    fn the_same_bytes_keep_their_number() {
        let board = Board::new(false);
        board.made("one".to_string(), commit(1), false);
        board.working();
        board.made("one".to_string(), commit(1), false);
        assert_eq!(said(&board), ("following".to_string(), 1.into()));
        assert_eq!(board.answer().unwrap().0, 1);
        board.made("two".to_string(), commit(1), false);
        assert_eq!(board.answer().unwrap().0, 2);
    }

    #[test]
    fn a_change_wakes_the_one_that_waits() {
        let board = Arc::new(Board::new(false));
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

    /// The reach and its reason in the message.
    fn reach(board: &Board) -> (serde_json::Value, serde_json::Value) {
        let (_, message) = board.message();
        let parsed: serde_json::Value = serde_json::from_str(&message).unwrap();
        (parsed["reach"].clone(), parsed["reason"].clone())
    }

    #[test]
    fn the_reach_is_said_of_the_current_answer() {
        let null = serde_json::Value::Null;
        assert_eq!(reach(&Board::new(false)), (null.clone(), null.clone()));
        let board = Board::new(true);
        assert_eq!(reach(&board), ("working".into(), null.clone()));
        board.made("one".to_string(), commit(1), false);
        assert_eq!(reach(&board), ("working".into(), null.clone()));
        board.reached(commit(1), Err("no index".to_string()));
        assert_eq!(reach(&board), ("failed".into(), "no index".into()));
        assert!(!board.reach_in(&commit(1)));
        // Another commit: the reach is being worked out again.
        board.made("two".to_string(), commit(2), false);
        assert_eq!(reach(&board), ("working".into(), null.clone()));
        // In for it, it is said once an answer is made with it.
        let (seen, _) = board.message();
        board.reached(commit(2), Ok(()));
        assert_eq!(board.message().0, seen, "nothing new to say");
        assert!(board.reach_in(&commit(2)));
        assert!(!board.reach_in(&commit(1)));
        board.made("three".to_string(), commit(2), true);
        assert_eq!(reach(&board), ("in".into(), null.clone()));
    }

    #[test]
    fn the_reach_is_wanted_for_the_current_answer_s_commit() {
        let board = Board::new(true);
        let stop = AtomicBool::new(true);
        let look = Duration::from_millis(1);
        // Before the first answer nothing is wanted.
        assert_eq!(board.reach_wanted(0, &stop, look), None);
        let go = AtomicBool::new(false);
        board.made("one".to_string(), commit(1), false);
        assert_eq!(board.reach_wanted(0, &go, look), Some((commit(1), 1)));
        board.reached(commit(1), Ok(()));
        board.unchanged();
        assert_eq!(board.reach_wanted(1, &stop, look), None);
        board.made("two".to_string(), commit(2), false);
        assert_eq!(board.reach_wanted(1, &go, look), Some((commit(2), 3)));
        // No reading since the count given: not wanted again.
        board.reached(commit(1), Ok(()));
        assert_eq!(board.reach_wanted(3, &stop, look), None);
    }
}
