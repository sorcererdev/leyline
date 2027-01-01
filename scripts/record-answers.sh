#!/usr/bin/env bash
# Records what a built `leyline` prints, so that two builds can be compared byte for byte.
#
# It runs a fixed list of commands of PROGRAM on three real repositories (the corpora
# httpx, olifant and django, as `scripts/fetch-corpora.sh` and the corpus tests name
# them) and writes, for each command, what it printed on stdout and stderr and its exit
# status, as OUT/NNN-name.stdout, .stderr and .exit. A recording made before a change
# and one made after are compared with `diff -r`: no output means the program answered
# every question with the same bytes and the same exit status.
#
# The list covers defs, show, index, lineage, diff, dupes, changed, changes, origin,
# copies and city, each in text and with --json where it has both, on each corpus; the
# flags that change an answer (--all, --level, --data, --no-code, --since, --ignore-file,
# --file-budget, --code-limit, --out, and a path or two revisions); then the same
# commands' failures: a target that is not there, a revision that is not there,
# a path outside the repository, a store that is a file of another kind. A command that
# exits non-zero is a recorded result, not a failure of this script. `setup`, `doctor`
# and `city --watch` are not in the list. Every revision is a tag or a full commit id (or
# a parent of one, `ID^`), never a branch, so that recordings made months apart ask the
# same thing. The order of the list is fixed, and each corpus has one store, filled by
# the first command that needs it: `index`, then every later command reads it.
#
# The dependency half: `users`, `uses`, `reach`, `rename --dry-run`, `diff` without
# --no-deps, `city --deps`, `show --deps` and `index --deps` (with --retry) run an outside
# program (scip-python) and answer nothing without it. They are in the list only with
# --with-indexer, on httpx alone, after the list above, which is then the same as without
# the flag. Without it every command that has --no-deps gets it, `LEYLINE_SCIP_PYTHON`
# names a file that is not there so that the indexer is never run, and the commands that
# cannot answer without the indexer are left out: `users`, `uses`, `reach`,
# `rename --dry-run` (every case of it, failures included), `diff` without --no-deps,
# `city --deps`, `show --deps` and `index --deps`. With the flag scip-python and node must be on PATH, or the script stops.
#
# What is changed in what is written, so that two recordings of one program are equal:
#   - OUT's own path, as the program prints it, becomes <OUT>; each corpus clone's path
#     becomes <CORPORA>/NAME, and CORPORA's <CORPORA>, where it is followed by a / or
#     the end of the line (a longer name that merely starts with it is left alone);
#   - a line that holds a time is dropped. There is one kind: on stderr, the line
#       checks: read back N.NNN s[, indexed again N.NNN s]
#     which `leyline rename --dry-run` writes (its words are in
#     crates/leyline-cli/src/adapters/stderr_notes.rs), and so only with --with-indexer.
#     Nothing else the program writes holds a time.
#
# Nothing is written into a corpus clone: every store, the home folder and every page
# are under OUT, and `rename` is only run with --dry-run. The script checks that
# `git status --short` of each clone is the same before and after, and says so if not.
# The stores and the working folders are removed at the end; the pages the `city`
# commands wrote stay, in OUT/pages/, and are part of the recording.
#
# The program reads with the tests' grammars, never the user's: LEYLINE_GRAMMARS must be
# set, not empty, an absolute path, and name a folder that is there (the one
# `scripts/test-grammars.sh` builds), or the script stops with exit 1 before the program
# is started. Unset, the program would fetch grammars over the network into the user's
# cache, and its first recorded stderr would say so.
#
# Usage: scripts/record-answers.sh PROGRAM CORPORA OUT [--with-indexer]
#   PROGRAM  a built leyline (target/release/leyline)
#   CORPORA  the folder holding the clones httpx, olifant and django (target/corpora)
#   OUT      a folder that is not there, or is empty
# Exit 0 when the recording is made; 1 when it could not be; 2 on a wrong call.
set -euo pipefail

with_indexer=0
positional=()
for arg in "$@"; do
  case $arg in
    --with-indexer) with_indexer=1 ;;
    -*) echo "record-answers.sh: no option $arg" >&2; exit 2 ;;
    *) positional+=("$arg") ;;
  esac
done
if [ "${#positional[@]}" -ne 3 ]; then
  echo "usage: scripts/record-answers.sh PROGRAM CORPORA OUT [--with-indexer]" >&2
  exit 2
fi
PROGRAM=${positional[0]}
CORPORA=${positional[1]}
OUT=${positional[2]}

case ${LEYLINE_GRAMMARS:-} in
  /*) [ -d "$LEYLINE_GRAMMARS" ] ;;
  *) false ;;
esac || {
  echo "record-answers.sh: LEYLINE_GRAMMARS must name, as an absolute path, the folder of grammars scripts/test-grammars.sh builds (it is \"${LEYLINE_GRAMMARS:-}\"); without it the program would fetch grammars over the network into the user's cache" >&2
  exit 1
}

[ -x "$PROGRAM" ] || { echo "record-answers.sh: $PROGRAM is not a program" >&2; exit 1; }
PROGRAM=$(cd "$(dirname "$PROGRAM")" && pwd)/$(basename "$PROGRAM")
for c in httpx olifant django; do
  [ -e "$CORPORA/$c/.git" ] || { echo "record-answers.sh: $CORPORA/$c is not a clone" >&2; exit 1; }
done
CORPORA=$(cd "$CORPORA" && pwd)
scip_python=/nonexistent/leyline-record/scip-python
if [ "$with_indexer" -eq 1 ]; then
  scip_python=$(command -v scip-python) || { echo "record-answers.sh: --with-indexer needs scip-python on PATH" >&2; exit 1; }
  command -v node >/dev/null || { echo "record-answers.sh: --with-indexer needs node on PATH" >&2; exit 1; }
fi

if [ -e "$OUT" ] && [ -n "$(ls -A "$OUT")" ]; then
  echo "record-answers.sh: $OUT is not empty" >&2
  exit 1
fi
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)

WORK=$OUT/.work
STORES=$WORK/stores
mkdir -p "$STORES" "$WORK/cwd" "$WORK/home" "$OUT/pages"
trap 'rm -rf "$WORK"' EXIT
export LEYLINE_SCIP_PYTHON=$scip_python
export LEYLINE_HOME=$WORK/home
export LC_ALL=C
printf 'this is a text file, not a store\n' > "$OUT/.work/not-a-store.txt"

# The sed program that makes what is written the same in two OUT folders: the longest
# paths first, each in the form given and the form with its links resolved. A path is
# replaced when a slash, a colon, a quote or a space follows it, or when it ends the line.
escape() { printf '%s' "$1" | sed 's/[][\|.*^$&]/\\&/g'; }
sedfile=$WORK/paths.sed
after="[/:\"' ]"
: > "$sedfile"
{
  for c in httpx olifant django; do
    echo "$(cd "$CORPORA/$c" && pwd -P)|<CORPORA>/$c"
    echo "$CORPORA/$c|<CORPORA>/$c"
  done
  echo "$CORPORA|<CORPORA>"
} | awk '{ print length($0) "\t" $0 }' | sort -rn | cut -f2- | while IFS='|' read -r from to; do
  printf 's|%s\\(%s\\)|%s\\1|g\ns|%s$|%s|g\n' "$(escape "$from")" "$after" "$to" "$(escape "$from")" "$to" >> "$sedfile"
done
{
  echo "$(cd "$OUT" && pwd -P)"
  echo "$OUT"
} | sort -u | while IFS= read -r from; do
  printf 's|%s|<OUT>|g\n' "$(escape "$from")" >> "$sedfile"
done

clone_state() {
  for c in httpx olifant django; do
    echo "== $c"
    GIT_OPTIONAL_LOCKS=0 git -C "$CORPORA/$c" status --short
    GIT_OPTIONAL_LOCKS=0 git -C "$CORPORA/$c" rev-parse HEAD
  done
}
clone_state > "$WORK/clones-before.txt"

n=0
# rec NAME ARG...: runs `leyline -C CORPUS --store STORE ARG...`, CORPUS being the one the list is of, from an empty
# folder and records it. STORE=PATH before the call names another store. The word
# @PAGES@ in ARG is the folder of the pages this entry writes.
rec() {
  local name=$1 corpus=$CUR
  shift
  n=$((n + 1))
  local id
  id=$(printf '%03d-%s-%s' "$n" "$corpus" "$name")
  local args=()
  local a
  for a in "$@"; do
    case $a in
      @PAGES@) args+=("$OUT/pages/$id") ;;
      *) args+=("$a") ;;
    esac
  done
  local code=0
  ( cd "$WORK/cwd" && "$PROGRAM" -C "$CORPORA/$corpus" --store "${STORE:-$STORES/$corpus.db}" "${args[@]}" \
      > "$WORK/stdout" 2> "$WORK/stderr" ) || code=$?
  sed -f "$sedfile" "$WORK/stdout" > "$OUT/$id.stdout"
  sed -f "$sedfile" "$WORK/stderr" | { grep -v '^checks: read back ' || true; } > "$OUT/$id.stderr"
  echo "$code" > "$OUT/$id.exit"
}

# The list of one corpus. REV is the revision most is read at; A and B two revisions
# to compare; TARGET an address and NAME its last word; SHAPE a prefix of its shape;
# COPIES an address whose copies are asked; FILE and DIR a file and a directory.
corpus_list() {
  local c=$1 REV=$2 A=$3 B=$4 TARGET=$5 NAME=$6 SHAPE=$7 COPIES=$8 FILE=$9 DIR=${10} IGNORED=${11}
  CUR=$c
  local STORE_FILE=$OUT/.work/not-a-store.txt

  rec index index "$REV"
  rec index-json index "$REV" --json
  rec index-head index
  rec defs-dir defs --at "$REV" "$DIR"
  rec defs-dir-json defs --at "$REV" --json "$DIR"
  rec defs-file defs --at "$REV" "$FILE"
  rec defs-file-json defs --at "$REV" --json "$FILE"
  rec defs-head-file defs "$FILE"
  rec show show --at "$REV" "$TARGET"
  rec show-json show --at "$REV" --json "$TARGET"
  rec show-head show "$TARGET"
  rec show-shape show --at "$REV" "$SHAPE"
  rec show-name show --at "$REV" "$NAME"
  rec show-name-json show --at "$REV" --json "$NAME"
  rec lineage lineage --at "$REV" "$TARGET"
  rec lineage-json lineage --at "$REV" --json "$TARGET"
  rec lineage-all lineage --at "$REV" --all "$TARGET"
  rec lineage-all-json lineage --at "$REV" --all --json "$TARGET"
  rec diff diff --no-deps "$A" "$B"
  rec diff-json diff --no-deps --json "$A" "$B"
  rec diff-all diff --no-deps --all "$A" "$B"
  rec diff-all-json diff --no-deps --all --json "$A" "$B"
  rec diff-head diff --no-deps "$A"
  rec dupes dupes --at "$REV"
  rec dupes-json dupes --at "$REV" --json
  rec dupes-dir dupes --at "$REV" "$DIR"
  rec dupes-dir-json dupes --at "$REV" --json "$DIR"
  rec dupes-identical dupes --at "$REV" --level identical
  rec dupes-values-data dupes --at "$REV" --level values --data
  rec dupes-names dupes --at "$REV" --level names
  # --ignore-file: the path is relative to the current directory of the run, which is
  # WORK/cwd; the file names IGNORED, a file of DIR, and has its own store.
  printf '/%s\n' "$IGNORED" > "$WORK/cwd/ignore-$c.txt"
  STORE=$STORES/$c-ignore.db rec defs-dir-ignore-file defs --ignore-file "ignore-$c.txt" --at "$REV" "$DIR"
  STORE=$STORES/$c-ignore.db rec defs-ignored-file defs --ignore-file "ignore-$c.txt" --at "$REV" "$IGNORED"
  if [ "$c" = httpx ]; then
    STORE=$STORES/$c-ignore.db rec defs-dir-ignore-file-json defs --ignore-file "ignore-$c.txt" --at "$REV" --json "$DIR"
    rec dupes-names-json dupes --at "$REV" --level names --json
  fi
  rec changed changed "$A" "$B"
  rec changed-json changed "$A" "$B" --json
  rec changed-dir changed "$A" "$B" "$DIR"
  rec changed-dir-json changed "$A" "$B" "$DIR" --json
  rec changed-folder changed
  rec changed-folder-json changed --json
  rec changes changes --at "$REV" "$TARGET"
  rec changes-json changes --at "$REV" --json "$TARGET"
  rec changes-since changes --at "$REV" --since "$A" "$TARGET"
  rec changes-since-json changes --at "$REV" --since "$A" --json "$TARGET"
  rec origin origin --at "$REV" "$TARGET"
  rec origin-json origin --at "$REV" --json "$TARGET"
  rec copies copies --at "$REV" "$COPIES"
  rec copies-json copies --at "$REV" --json "$COPIES"
  rec city city "$A" "$B" --out @PAGES@
  rec city-no-code city "$A" "$B" --no-code --out @PAGES@
  rec city-dir city "$A" "$B" "$DIR" --out @PAGES@
  rec city-json city "$A" "$B" --json
  rec city-no-code-json city "$A" "$B" --no-code --json
  rec city-dir-json city "$A" "$B" "$DIR" --json
  rec city-folder-json city --json
  if [ "$c" = httpx ]; then
    # --code-limit: 1000 bytes of line text is far under the code of this change, so
    # the answer is the refusal that names the limit.
    rec city-code-limit-json city "$A" "$B" --code-limit 1000 --json
    rec city-code-limit city "$A" "$B" --code-limit 1000 --out @PAGES@
    # --file-budget, on a store of their own (a budget is spent on a file analysed, not
    # on one read from the store): 5e-324 s, the least a number of seconds can be, is
    # spent by definition (it is a zero length of time, where 0 would mean no limit), so
    # the first file is named whatever the speed of the machine; an hour is not spent.
    STORE=$STORES/$c-budget.db rec defs-file-budget-spent defs --file-budget 5e-324 --at "$REV" "$FILE"
    STORE=$STORES/$c-budget.db rec index-file-budget-spent index --file-budget 5e-324 "$REV"
    STORE=$STORES/$c-budget.db rec defs-file-budget-generous defs --file-budget 3600 --at "$REV" "$FILE"
  fi

  # The failures.
  if [ "$c" = django ]; then
    # A name that more than one definition has: the answer is the list of them.
    rec show-name-ambiguous show --at "$REV" filter
    rec show-name-ambiguous-json show --at "$REV" --json filter
  fi
  rec no-target-show show --at "$REV" "$FILE:NoSuchThing.nowhere"
  rec no-target-show-json show --at "$REV" --json "$FILE:NoSuchThing.nowhere"
  rec no-target-lineage lineage --at "$REV" "$FILE:NoSuchThing.nowhere"
  rec no-target-lineage-json lineage --at "$REV" --json "$FILE:NoSuchThing.nowhere"
  rec no-target-origin origin --at "$REV" "$FILE:NoSuchThing.nowhere"
  rec no-target-origin-json origin --at "$REV" --json "$FILE:NoSuchThing.nowhere"
  rec no-target-changes changes --at "$REV" "$FILE:NoSuchThing.nowhere"
  rec no-target-changes-json changes --at "$REV" --json "$FILE:NoSuchThing.nowhere"
  rec no-target-copies copies --at "$REV" "$FILE:NoSuchThing.nowhere"
  rec no-target-copies-json copies --at "$REV" --json "$FILE:NoSuchThing.nowhere"
  rec no-target-short-shape show --at "$REV" 123
  rec no-rev-defs defs --at no-such-revision
  rec no-rev-defs-json defs --at no-such-revision --json
  rec no-rev-show show --at no-such-revision "$TARGET"
  rec no-rev-lineage lineage --at no-such-revision "$TARGET"
  rec no-rev-diff diff --no-deps "$A" no-such-revision
  rec no-rev-diff-first diff --no-deps no-such-revision "$B"
  rec no-rev-dupes dupes --at no-such-revision
  rec no-rev-changed changed "$A" no-such-revision
  rec no-rev-changed-json changed "$A" no-such-revision --json
  rec no-rev-changes changes --at no-such-revision "$TARGET"
  rec no-rev-since changes --at "$REV" --since no-such-revision "$TARGET"
  rec no-rev-origin origin --at no-such-revision "$TARGET"
  rec no-rev-copies copies --at no-such-revision "$COPIES"
  rec no-rev-city city "$A" no-such-revision --out @PAGES@
  rec no-rev-city-json city "$A" no-such-revision --json
  rec no-rev-index index no-such-revision
  rec outside-defs defs --at "$REV" ../elsewhere
  rec outside-defs-abs defs --at "$REV" /etc
  rec outside-dupes dupes --at "$REV" ../elsewhere
  rec outside-changed changed "$A" "$B" ../elsewhere
  rec outside-city city "$A" "$B" ../elsewhere --json
  rec outside-city-out city "$A" "$B" ../elsewhere --out @PAGES@
  STORE=$STORE_FILE rec store-file-defs defs --at "$REV" "$FILE"
  STORE=$STORE_FILE rec store-file-show show --at "$REV" "$TARGET"
  STORE=$STORE_FILE rec store-file-index index "$REV"
  STORE=$STORE_FILE rec store-file-index-json index --json "$REV"
  STORE=$STORE_FILE rec store-file-lineage lineage --at "$REV" "$TARGET"
  STORE=$STORE_FILE rec store-file-diff diff --no-deps "$A" "$B"
  STORE=$STORE_FILE rec store-file-dupes dupes --at "$REV"
  STORE=$STORE_FILE rec store-file-changed changed "$A" "$B"
  STORE=$STORE_FILE rec store-file-changes changes --at "$REV" "$TARGET"
  STORE=$STORE_FILE rec store-file-origin origin --at "$REV" "$TARGET"
  STORE=$STORE_FILE rec store-file-copies copies --at "$REV" "$COPIES"
  STORE=$STORE_FILE rec store-file-city city "$A" "$B" --json
  STORE=$WORK rec store-dir-defs defs --at "$REV" "$FILE"
}

# httpx: 0.28.1 is the pinned commit.
corpus_list httpx 26d48e0634e6ee9cdc0533996db289ce4b430177 0.27.0 0.28.1 \
  'httpx/_urls.py:URL.host' host 79117fc5e736 'httpx/_api.py:patch' \
  httpx/_urls.py httpx/_transports httpx/_transports/asgi.py
# olifant: the commit that renamed Draft to Conjure, and its parent.
corpus_list olifant ea15e113f825e8219918bd155ea30e1372ee0e2f \
  9d5aa54438f44903016862e76b8820adf1b87448^ 9d5aa54438f44903016862e76b8820adf1b87448 \
  'src/Olifant/Server/Conjure.hs:conjureAt' conjureAt e804844e8d23 \
  'packs/python-htmx/fixtures/app/src/bistro/booking/commands/create_booking.py:CreateBooking' \
  src/Olifant/Server/Conjure.hs src/Olifant/Server src/Olifant/Server/Conjure.hs
# django: shallow, with only the tags 5.1a1, 5.1b1, 5.1rc1 and 5.1.
corpus_list django 5.1 5.1b1 5.1 \
  'django/db/models/query.py:QuerySet.filter' DatabaseDefault 2bc660324b9d \
  'django/db/models/fields/__init__.py:DateField.formfield' \
  django/db/models/query.py django/db/models/sql django/db/models/sql/query.py

# The dependency half, on httpx.
if [ "$with_indexer" -eq 1 ]; then
  CUR=httpx
  H=26d48e0634e6ee9cdc0533996db289ce4b430177
  T='httpx/_urls.py:URL.host'
  U='httpx/_client.py:Client._send_single_request'
  rec users users --at "$H" "$T"
  rec users-json users --at "$H" --json "$T"
  rec users-all users --at "$H" --all --remainder "$T"
  rec users-path users --at "$H" "$T" httpx/_client.py
  rec users-fresh-json users --at "$H" --fresh --json "$T"
  rec uses uses --at "$H" "$U"
  rec uses-json uses --at "$H" --json "$U"
  rec uses-all uses --at "$H" --all --remainder "$U"
  rec reach reach --at "$H" 'httpx/_client.py:Client.get' "$T"
  rec reach-json reach --at "$H" --json 'httpx/_client.py:Client.get' "$T"
  rec reach-none reach --at "$H" "$T" 'httpx/_client.py:Client.get'
  rec show-deps show --at "$H" --deps "$T"
  rec show-deps-json show --at "$H" --deps --json "$T"
  rec index-deps index --deps "$H"
  rec index-deps-json index --deps --json "$H"
  rec index-deps-retry index --deps --retry "$H"
  rec diff-deps diff 0.27.0 0.28.1
  rec diff-deps-json diff --json 0.27.0 0.28.1
  rec diff-deps-all diff --all 0.27.0 0.28.1
  rec city-deps city 0.27.0 0.28.1 --deps --out @PAGES@
  rec city-deps-json city 0.27.0 0.28.1 --deps --json
  rec rename rename --dry-run 'httpx/_client.py:Client.send' send_renamed
  rec rename-json rename --dry-run --json 'httpx/_client.py:Client.send' send_renamed
  rec rename-class rename --dry-run 'httpx/_urls.py:URL' URL_renamed
  rec no-target-users users --at "$H" 'httpx/_urls.py:NoSuchThing.nowhere'
  rec no-target-uses uses --at "$H" 'httpx/_urls.py:NoSuchThing.nowhere'
  rec no-target-reach reach --at "$H" 'httpx/_urls.py:NoSuchThing.nowhere' "$T"
  rec no-target-rename rename --dry-run 'httpx/_urls.py:NoSuchThing.nowhere' nothing
  rec no-rev-users users --at no-such-revision "$T"
  rec no-rev-uses uses --at no-such-revision "$U"
  rec no-rev-reach reach --at no-such-revision "$T" "$U"
  rec no-rev-diff-deps diff 0.27.0 no-such-revision
  rec no-rev-city-deps city 0.27.0 no-such-revision --deps --json
  rec outside-users users --at "$H" "$T" ../elsewhere
  rec outside-city-deps city 0.27.0 0.28.1 ../elsewhere --deps --json
  STORE=$OUT/.work/not-a-store.txt rec store-file-users users --at "$H" "$T"
  STORE=$OUT/.work/not-a-store.txt rec store-file-uses uses --at "$H" "$U"
  STORE=$OUT/.work/not-a-store.txt rec store-file-reach reach --at "$H" "$T" "$U"
  STORE=$OUT/.work/not-a-store.txt rec store-file-rename rename --dry-run "$T" host_renamed
  STORE=$OUT/.work/not-a-store.txt rec store-file-diff-deps diff 0.27.0 0.28.1
  STORE=$OUT/.work/not-a-store.txt rec store-file-city-deps city 0.27.0 0.28.1 --deps --json
fi

clone_state > "$WORK/clones-after.txt"
status=0
if ! cmp -s "$WORK/clones-before.txt" "$WORK/clones-after.txt"; then
  echo "record-answers.sh: a corpus clone changed while recording:" >&2
  diff "$WORK/clones-before.txt" "$WORK/clones-after.txt" >&2 || true
  status=1
fi
echo "recorded $n entries in $OUT" >&2
exit $status
