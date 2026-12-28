# Leyline demo script: five beats on httpx

About nine minutes. It is written so that someone who has never run it can give it, to
someone who does not program. Every command below was run on 17 December 2026 on a fresh
clone of `encode/httpx` at tag `0.28.1`. The numbers were taken again on 28 December 2026
with the build in `main`, which also reads Markdown, TOML and JSON files; the clicks
were not gone through again on that day.

The one idea to land: **leyline knows a codebase piece by piece, so it can say what a
change really did, what it could affect, and make a change itself.**

Each beat says what to **show**, what to **say** and what to **do**. The words under
"say" are plain enough for anyone. Lines marked "for engineers" are extras; leave them
out for a room with no programmers.

## Words to use

Say "piece of code" or "function" for what the tool calls a definition, and "the map"
for the page. If asked what a function is: "a named recipe, which other recipes call."

## Before the audience arrives

Do all of this once, on the machine you will present from. It removes every wait.

1. Put `leyline` on your path for this terminal. From the root of the leyline
   repository:

   ```bash
   cargo build --release && export PATH="$PWD/target/release:$PATH"
   ```

   The `export` lasts for that terminal window only; repeat it in each window you use.

2. Check that the build shows code. The answer must list `--no-code`:

   ```bash
   leyline city --help
   ```

   If it does not, the build is older than this script: update the repository and
   build again.

3. Clone httpx, in another folder, and stand on the release:

   ```bash
   git clone https://github.com/encode/httpx demo-httpx && cd demo-httpx && git switch -c demo 0.28.1
   ```

4. Make sure the Python indexer is there. Either run `leyline setup` once, or set
   `LEYLINE_SCIP_PYTHON` to a `scip-python` you already have. Check with:

   ```bash
   leyline doctor
   ```

5. Warm the store. The first run reads 1,499 commits and indexes two releases, about
   40 seconds. After it, everything in this script takes about a second.

   ```bash
   leyline city 0.27.0 0.28.1 --deps --out ../demo-pages/release
   ```

6. Open `../demo-pages/release/city.html` in a browser and leave the tab open. Its
   heading reads `0.27.0 .. 0.28.1`.
   Drag the line between the map and the panel to the left until the panel is about
   twice as wide: code then reads without scrolling sideways. A double click on the
   line puts it back. The width is not remembered, so do this again on each page you
   open in beats 4 and 5.
7. Have two terminal windows at a large font: one for commands, one for `git diff`.
8. Have the edit for beat 4 ready to paste (below).
9. Run beats 4 and 5 once yourself, then undo them:

   ```bash
   git checkout -- .
   ```

## Beat 1. This is a codebase (1 minute)

**Show:** the open page, zoomed out. Press `fit` first.

**Say:** "This is httpx, a Python library that a large part of the Python world uses to
talk to the web. Each outlined area is a folder. Each box is a file. Zoom in, and each
small box inside is one function. Size is how much code it is."

**Do:** zoom in on the large box in `httpx` (it is `_client.py`) until the small boxes
appear, then press `fit` again.

**For engineers:** "No server, no install. One HTML file the tool wrote."

## Beat 2. What changed between two releases (2 minutes)

**Show:** the same page. It is already the change from `0.27.0` to `0.28.1`.

**Say, reading the sentences at the top right:** "327 pieces of code differ, in 62 of 93
files. 69 were added, 54 removed, 176 changed. 17 were only moved or renamed. 10 only
had names updated."

**Point at:** orange is changed, blue is added, crossed boxes are removed, yellow is
code that did not change but uses something that did: 583 of them. Hatched grey boxes
are documents and settings files, where the tool cannot yet say what uses them.

**Say:** "This is a release in one picture. Where the work went, and how far it
spreads."

**Do:** in the list at the bottom of the panel, click `httpx/_client.py:Client.request`.
The sentences stay at the top. Under them is its name, what happened to it, and its
code, with `+` beside each line that was added and `-` beside each that was removed.

**Say:** "And this is the change itself. Not a file of changes: this one function,
before and after."

**For engineers:** "Those counts are not lines. A function that moved to another file
is counted once, as a move. A reformatted file counts as nothing."

## Beat 3. A move is a move (1.5 minutes)

**Do:** zoom in on `_client.py` and click the small outlined box with a line running
from it to `_utils.py`. The panel shows:

```
httpx/_client.py:_port_or_default
moved
was httpx/_utils.py:port_or_default
```

Under it are the function's four lines, as they stand now. No line is marked, because
nothing in it changed.

**Say:** "This function was not changed. It was moved to another file and given a new
name. Here it is, four lines, the same as before."

**Then in the second terminal:**

```bash
git diff 0.27.0 0.28.1 --stat -- httpx/_utils.py httpx/_client.py
```

**Say:** "This is what the usual tool reports: 198 lines deleted from one file and a
pile of lines added to another. It has no idea they are the same function. Leyline
does."

**For engineers:**

```bash
leyline origin httpx/_client.py:_port_or_default
```

"Created in 2020 under another name in another file. Moved and renamed in 2024. Its
history survives both."

## Beat 4. An edit that is not committed yet (2 minutes)

**Say:** "Now an AI agent, or a colleague, edits one function. Nothing is saved to the
project's history yet."

**Do:** in `httpx/_client.py`, add two lines at the top of the body of
`_port_or_default`:

```python
    if url.scheme == "ws":
        return 80
```

**Run and open the page:**

```bash
leyline city --deps --out ../demo-pages/edit
```

Its heading reads `HEAD .. WORKTREE`: the last commit against the folder as it is now.

**Say, reading the sentences:** "One piece of code changed. 224 others use it, directly
or through others." One file is orange and the yellow spreads across `httpx` and the
tests.

**Do:** click the one entry in the list. The panel shows the function with the two new
lines marked `+`, and above it "used directly by" with two functions.

**Say:** "Here is the edit itself, in place. And these two call it directly."

**Do:** click `httpx/_client.py:_same_origin`: the map goes to it. Click `back to ...`
to return.

**Say:** "A two-line change. This is everything that could behave differently because
of it, before anyone has run a test."

**For engineers:** "It took a second, because it follows what the last commit already
knew and does not re-index the folder. It says so on the page, under 'What may be
missing'."

## Beat 5. Leyline makes the change (1.5 minutes)

**Do:** throw the edit away, then rename a function everywhere it is used.

```bash
git checkout -- httpx/_client.py
```

```bash
leyline rename httpx/_client.py:BaseClient._redirect_headers _headers_for_redirect
```

**Read the last lines aloud:** "7 places in 2 files. Not settled: 0." About seven
seconds.

**Run and open the page:**

```bash
leyline city --deps --out ../demo-pages/rename
```

**Say, reading the sentences:** "Seven pieces of code differ. One was renamed with
nothing else changed, six only had names updated. Nothing is orange: no behaviour
changed."

**Do:** click the outlined box to show `was ..._redirect_headers`. Then, in the list,
click `tests/client/test_headers.py:test_same_origin`: one line is marked `-` with the
old name and one `+` with the new.

**Say:** "The only line that differs is the one with the name."

**Close with:** "It did the rename, and then it could show the rename was only a
rename."

## If something goes wrong

| What you see | What to do |
|---|---|
| `leyline: command not found` | Step 1 was not done in this terminal window. Run its line again from the leyline repository |
| A command sits for 40 seconds or more | The store was not warmed. Talk through beat 1 on the open page while it runs |
| `scip-python is not installed` | Drop `--deps` for that command. The map still draws; nothing is yellow and no users are listed |
| `rename` refuses | The file has uncommitted changes. Run the `git checkout` line first |
| The page looks empty after a click | Press `fit` |
| `Code is on this page only for definitions that changed.` | You clicked a grey or yellow box. Click a coloured one, or an entry in the list |

## What not to claim

- The page carries the source of every definition that changed. For a repository whose
  code should not travel with the page, add `--no-code`.
- A box that did not change shows no code.
- A class shows its own lines and the first line of each method. For a method with a
  decorator that first line is the decorator, so do not open a large class to read it.
- "What it reaches" is every user at any distance. It is not a list of things that will
  break.
- Who-uses-what is Python only today. Change, moves and history also work for Rust,
  Haskell, TypeScript and JavaScript, and for the parts of TOML, JSON and Markdown files.
- The rename updates what the index is sure of and lists the rest. On httpx's own
  history a few renames passed its checks and still failed the tests, each time with a
  list that was not empty.

## Not yet checked

- Opened directly from disk, the release page was checked in Chrome only: it draws,
  a click shows the code, and it asks the network for nothing. Other browsers were not
  tried; open one page in the browser you will present with before the day.
- The script has not been given to someone who does not program. The first time it is,
  note which sentences they could not say back.
