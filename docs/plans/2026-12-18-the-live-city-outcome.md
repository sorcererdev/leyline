# The live city: outcome

19 December 2026. The design is `docs/design/2026-12-18-the-live-city.md`, the plan
`docs/plans/2026-12-18-the-live-city.md`. Built on the branch `live-city` by a builder
for each of six tasks, each reviewed and fixed, then a review of the whole branch, one
round of fixes, and a review of those. The reference a user reads is the part "Watching"
of `docs/json.md`.

## What is built

1. **`leyline city --watch [PATH] [--port PORT] [--deps]` keeps running.** It prints one
   line, `http://127.0.0.1:PORT/?t=TOKEN`, before the first answer is begun, and the page
   opened there follows the working folder against HEAD. It writes no page and no
   description. `leyline city` without `--watch` is as it was.
2. **The server is on this machine only.** It listens on the loopback address. A request
   is refused, in this order, for another `Host`, for an `Origin` that is not its own,
   for a method that is not `GET`, without the run's token (128 bits from the system's
   randomness, compared in constant time), and for a path that is not one of four: `/`
   the page, `/answer` the description (the bytes `city --json` prints), `/state` the
   state, `/events` the stream of states. Every response says not to store it, not to
   send a referrer and not to guess its type; the page's response also carries a
   Content-Security-Policy that lets it run its own script and style and connect to its
   own address, and nothing else.
3. **What is watched is what the reading of the folder looked in:** the directories the
   walk entered and those of the base's files, HEAD, the branch it names, and the ignore
   files. Where the system watches a tree natively (FSEvents on macOS, and the backend of
   Windows) the working tree is watched once and an event counts only when one of those
   places would have heard it; elsewhere each directory is watched on its own. The
   engine's own files are not heard, and what the dependency half makes for a tree is
   not read.
4. **An answer is made when something that counts is heard, never on a timer.** The
   command waits until nothing more has been heard for 200 milliseconds, or 2 seconds
   have passed since the first thing heard, then reads the repository and the folder
   afresh and makes one answer. What is heard meanwhile asks for exactly one more. A
   reading that finds what the last answer was made from makes no answer.
5. **The state travels beside the description, not in it:** `first`, `following`,
   `working` or `failed`, the answer's number and time, and for `--deps` whether the
   reach is being worked out, is in, or could not be had, with the engine's reason. An
   answer that cannot be made leaves the last one in place with the engine's message.
6. **The page draws each new description in place.** It keeps the view once the reader
   has moved it, the panel's width, the list's scroll and what is chosen, by address; a
   chosen thing that is gone is labelled `no longer on the map` and is chosen again if it
   comes back. Two lines at the top of the panel say the state and the reach. While the
   page does not hold the answer the command names, it says a newer one is being worked
   out; when the stream ends it says the command has stopped.
7. **With `--deps` the reach is worked out beside the answers.** A second thread has the
   indexer run once for HEAD's commit while answers without the reach go on; when it is
   in, the answers carry it. A run is not cut short when HEAD moves. Stderr has two lines
   a run: `indexer started: ...` and `indexer ended: ...`.
8. **The ending.** An interrupt, `SIGTERM` or `SIGHUP` stops a running indexer, lets the
   answer being made finish, and ends with exit code 0; a second ends it at once with
   130. The command ends on its own, with one line on stderr and exit code 1, when it
   can no longer follow: the system's limit on watches refuses a directory a good
   reading looked in, or the thread that makes the answers has ended.
9. **The written page changed only inside its script.** `city.html` as `leyline city`
   writes it shows and does what it did; its script gained the function that takes a
   second description and is 6,921 bytes longer.
10. **Four crates were added:** `tiny_http` 0.12 (the server), `notify` 9.0 (watching),
    `ctrlc` 3.5 with its `termination` feature (the signals), `getrandom` 0.4 (the
    token). With what they need, `Cargo.lock` gained 22 packages: `ascii`, `block2`,
    `cfg_aliases`, `chunked_transfer`, `ctrlc`, `dispatch2`, `httpdate`, `inotify`,
    `inotify-sys`, `kqueue`, `kqueue-sys`, `mio`, `nix`, `notify`, `notify-types`,
    `objc2`, `objc2-core-foundation`, `objc2-core-services`, `objc2-encode`,
    `tiny_http`, `wasi`, `xxhash-rust`. Licences outside MIT, Apache-2.0 and BSD:
    `notify` is CC0-1.0, `inotify` and `inotify-sys` are ISC, `xxhash-rust` is BSL-1.0;
    all permissive, and a list of allowed licences in the monorepo will need them.

## How it was proven

The design's judgments, in its order. Tests named without a file are in
`crates/leyline-cli/tests/live.rs` and run in the gate; those of
`crates/leyline-cli/tests/live_corpus.rs` are ignored and run on real repositories in
release.

1. **It equals the command.** `each_settled_answer_is_the_command_s` on a small
   repository. On httpx, `live_follows_httpx`: after a body edited, a definition added,
   one removed, a file renamed and a commit made, the answer served equals `leyline city
   --json` run then, byte for byte, and so does the first. With the real indexer,
   `live_reach_on_httpx`: the answer before the reach is in equals the command's without
   `--deps`, the one after equals the command's with it, and so does the answer to an
   edit after it.
2. **A burst gives few answers.** `a_burst_gives_few_answers`. On httpx, fifty files
   written within 4 milliseconds gave one answer holding all fifty, in each of six runs.
3. **Nothing is shown removed for a broken file.** `a_broken_file_removes_nothing`.
4. **The page keeps its place.** The page-script tests
   (`crates/leyline-city/tests/page_script.rs`) give a page a second description and
   check the view, the choice, the label of a choice that is gone and what the page
   reports as arrived. In a real browser on httpx, with 24 changes listed, the list
   scrolled and the map zoomed, a further edit kept the scroll and the view exactly.
5. **The page says when it is not current.** The page-script tests stop the stream and
   find the label, open a page before the first answer, and name a number the page does
   not hold. `a_failed_answer_keeps_the_last` puts the code over `--code-limit` and
   brings it back under. In a browser the page said `no longer following: the command
   has stopped` when the command ended.
6. **Only this machine, and only with the token.**
   `the_address_is_on_this_machine_and_carries_a_token`,
   `the_refusals_come_in_their_order`, and `the_host_and_the_origin_are_compared_exactly`
   (another port, no port, other letter case, `localhost`, `[::1]`, a trailing dot, no
   `Host`, an `Origin` of `null`, of another port, of `https`).
7. **The time from a save to the page.** Release build, one machine (macOS), the load
   read before and after each run (between 3.4 and 6.3), each run twice but the last row.

   | | First answer, nothing stored | Save to answer, middle |
   |---|---|---|
   | httpx (91 files) | 18.6 to 19.1 s | 348 and 350 ms |
   | httpx with `--deps` | 18.6 and 18.9 s; the reach in 37.1 and 37.5 s after the start | 643 and 812 ms (one edit each) |
   | Django | 85.7 and 86.6 s | 2,924 and 2,968 ms |
   | Django with `--deps` (once) | 84.2 s; the reach in 231.8 s after the start | 3,432 ms |

   The quiet time is counted in every figure. Measured at three quiet times on httpx, in
   one sitting: 100 ms gave 232 and 238 ms from a save to the answer, 200 ms gave 348 and
   350, 400 ms gave 545 and 557; so the answer itself takes about 140 ms there. The quiet
   time stays 200 ms (a ruling, below).
8. **Left running.** `live_left_running` on httpx for an hour, an edit every 3 seconds:
   at the head, 1,197 edits in 60 minutes, each answered; the command held 72,304 KiB
   after its first answer and 73,440 KiB at the end, 1,136 KiB more (under 2 in 100).
   From a save to the answer took 328 to 407 ms, the middle one 356 ms. The test passed
   and the command ended with exit code 0. The machine did not sleep during the hour
   (its power log was read), and its load fell from 3.3 to 1.5. An earlier run, before
   the last fixes, spanned a sleep of 15 minutes and is not counted.
9. **Stopped cleanly.** `an_interrupt_during_a_run_leaves_nothing` and
   `sigterm_during_a_run_leaves_nothing`: no indexer process and no export or scratch
   tree is left. By hand, `SIGTERM` ended the command in a quarter of a second with exit
   code 0 and nothing on stderr.
10. **The owner's look** is the owner's, and is not done.

Beside the judgments:

- **The other commands are as they were.** 70 command lines on httpx, Django and
  Olifant, with the real indexer, each run by the binary from before the branch and by
  the head's from empty stores: the same stdout, stderr and exit code in all 70; the four
  descriptions and the four stores are the same bytes; the four written pages differ
  only inside the script.
- **The gates** on the head, the eight crates built afresh: formatting, clippy with
  warnings refused, the two scripts, and the tests: 2,129 passed, none failed, 66
  ignored. A release build of every target gives no warning.
- **By hand at the head:** with a file appended to every 50 milliseconds beside the code,
  an edit was answered in about 2 seconds; the served answer equalled `city --json`
  (629,567 bytes); the browser's console showed nothing refused by the page's policy;
  with stderr a closed pipe the command went on serving its state through two answers
  that failed.
- **Linux.** Every run above was on macOS. The watching of directories one by one, which
  Linux uses, ran there only through unit tests fed by hand. The branch was pushed so
  that CI runs the gate and `live_follows_httpx` on Ubuntu before it is merged.
  When this was written CI's result had not been read: until it is, nothing here says
  the branch passes on Linux.
- **Windows** has no test that runs there; part 2 of meeting the monorepo's rules brings
  the runners, and the cases the design adds to it.

## What the build changed in the design

- **The command also ends when it can no longer follow.** Decision 4 says it stops only
  when no answer can ever be made. It now also ends, with a line and exit code 1, when
  the system's limit on watches refuses a directory, and when the thread that makes
  answers has ended. Going on would leave the page saying it follows a folder it cannot
  hear, which the design's list forbids.
- **The wait for quiet has a ceiling of 2 seconds.** Without it a file written without
  pause in a watched directory (a log, a database beside the code) held every answer
  back while the page said it was following.
- **A file caught between being emptied and being written** reads as a file with no
  definitions, and its definitions are shown removed for one answer; the write that
  follows is heard and the next answer puts them back. The quiet time makes this rare,
  and the protection for a bracket left open does not cover it. The design's second
  "must not happen" is therefore kept for a broken file and not for an empty one.
- **`SIGTERM` and `SIGHUP` end it as the interrupt does,** so that no indexer is left
  when a harness or a closed terminal ends the command.
- **The page's response carries a Content-Security-Policy,** beyond the token and the
  checks of where a request comes from.
- **On macOS and Windows the working tree is watched once,** and what counts is
  filtered: FSEvents has a low limit on single watches, and on Windows a watch of its
  own keeps a directory from being renamed.
- **The stream may carry a comment line every 15 seconds,** which a page does not see:
  it is how the command learns that a page has gone. It is no answer on a timer.
- **A reading never takes in what the engine made for a tree** (the plan's call 14).
  This reaches every command: an untracked directory named exactly as the engine names
  an export or scratch tree, inside its dependency directory, is not read.

## Rulings made in the build

Each was made without the owner, to keep the build moving, and is the owner's to
overturn. In the order made, with what it costs if wrong.

1. The test helper has a general wait, with `settled` built on it. Cost: one helper.
2. The stand-in indexer that waits is for unix only, like the three beside it. Cost: one
   more stand-in to port in part 2.
3. The test of stopping runs has a test file of its own, because the flag is the
   process's. Cost: none.
4. The stream carries a comment line when the state has not changed for 15 seconds.
   Cost: one line every 15 seconds on an idle stream.
5. On FSEvents the working tree is watched once and events are filtered. Cost: events
   from ignored trees reach the filter and are dropped there.
6. The mark that stops a second answer also holds the files not read and the files
   cleared; the history crate gained two read-only accessors. Cost: two more public
   functions.
7. The directories looked in include those of the base's files. Cost: a build writing
   beside a committed file in an ignored directory costs a reading.
8. A reading never takes in what the engine made for a tree. Cost: a user's untracked
   directory with exactly such a name is not read.
9. What the page reports as arrived compares the things drawn present, by address. Cost:
   the list can name an address whose outline still stands.
10. The page is fitted when it was never moved or the reader last pressed the fit
    button. Cost: a reader who pressed fit and wanted that scale kept sees it rescale.
11. The first description given to a page that held none is fitted. Cost: none seen.
12. A choice that went and comes back is chosen again, until the reader chooses
    something else. Cost: a choice reappears unasked.
13. One test was renamed because its name was no longer true.
14. The live state's line is made by the script, so the written page's markup does not
    change. It is the first child of the panel's header, two plain lines, no style.
    Cost: a plain line above the title until the owner designs it.
15. A fetch that fails leaves the page as it is, and it tries again at the next message.
    Cost: the page can say a newer answer is being worked out until the next message,
    which may be long, since nothing is sent on a timer.
16. The labels are written from the last message and from what the page holds, so the
    page never says it follows while it shows an older drawing. Cost: the label says
    "being worked out" for the moment an answer is fetched.
17. A `PATH` that matches no file is not refused when the command starts: each answer
    fails with the command's message and the page says so, and an answer is made once
    the `PATH` matches. Cost: a mistyped `PATH` is learned from the page, not from exit
    code 2.
18. The wait for quiet has a ceiling of 2 seconds. Cost: while a file is written
    without pause the folder is read every 2 seconds, and the state reads `working` for
    the length of each reading.
19. The system's limit on watches ends the command. Cost: near its limit a machine
    cannot run the command on a large repository until the limit is raised.
20. The command stops when the answering thread has ended. Cost: none seen.
21. `SIGTERM` and `SIGHUP` end it as the interrupt does. Cost: a hangup ends it under
    `nohup` too.
22. The backend of Windows takes the whole-tree path. Cost: part 2 changes it back if
    it is wrong; nothing on Windows is tested either way.
23. The page's response carries a Content-Security-Policy. Cost: none seen in a
    browser.
24. Left as they are, and listed below: a reach that fails stays failed for the commit;
    an error accepting a connection ends the command; a first interrupt says nothing
    while it waits; a suspended command leaves the page on its last state.
25. A signal that arrives while the command is ending on its own ends it at once with
    130. Cost: with `--deps` an export or scratch tree can be left in that moment; the
    next run for the tree removes it.
26. When stderr is closed and the command ends on its own, the exit code is 101, not 1:
    the last line is written by the one place every command writes its error. Cost: a
    script that closed stderr reads 101.
27. The quiet time stays 200 milliseconds. Cost: a save reaches the page about 115 ms
    later than at 100; one constant.

## Known after this

- **Django is three seconds behind a save.** Decision 3 left it to this measurement
  whether the larger step is wanted: making only the changed part of the description
  again. Where the three seconds go was not measured.
- **Each new drawing loses the keyboard's focus and closes opened folds.** It belongs
  with the keys the owner listed for later.
- **With the reach in, every heard change shows `working` for the length of an
  answer,** also when nothing changed; a file written without pause does it every 2
  seconds.
- **A first interrupt waits for the answer being made and says nothing,** up to the
  length of a first answer (86 seconds on Django).
- **A reach that could not be had is not tried again until the next commit,** whatever
  the reason, a busy store included.
- **Six pages open on one address** meet the browser's limit on connections; the pages
  then say an answer is being worked out.
- **The token is the only gate against another user of the same machine,** and an
  address opened from a shell can show in the list of processes.
- **An error accepting a connection ends the command** (the server's crate stops
  listening at the first). A few hundred idle connections from this machine reach it.
  `tiny_http` is thinly maintained.
- **Git's global excludes file and `.git/config` are not watched.**
- **A bare repository or a sparse checkout does not end the command:** each answer
  fails and the page says so.
- **Where the state's two lines sit and how they look** is the owner's, as is the look
  of an empty map before the first answer.
- **The tests of `--deps` under watch, of the signals and of real repositories are for
  unix only.**

## What is left

- Judgment 10: the owner keeps the page open while an agent works for ten minutes.
- The owner's word on the rulings above.
- Part 2 of meeting the monorepo's rules: the runners for macOS and Windows, and on
  Windows a file that refuses to be read while it is saved and a store that cannot be
  made again while the command holds it.
- The later ideas the owner listed: an agent's proposal as a view, visual effects, keys.
