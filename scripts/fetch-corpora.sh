#!/usr/bin/env bash
# Clones the three real corpora, with full history, into target/corpora/ and checks out the
# pinned commit detached. A no-op for a directory already at its commit. This script is the
# only thing in the project that uses the network; the third corpus, this repository's own
# history, is cloned from the checkout the script runs in (a worktree too), with none.
#
# Usage: scripts/fetch-corpora.sh [NAME...]   (NAME: olifant, httpx, montjoie; none: all
# three). A job that reads one corpus fetches that one alone.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/corpora

for name in "$@"; do
  case $name in
    olifant | httpx | montjoie) ;;
    *) echo "no corpus named $name (olifant, httpx, montjoie)" >&2; exit 2 ;;
  esac
done
# The names asked for, each between spaces; empty when all are.
wanted=""
[ $# -eq 0 ] || wanted=" $* "

fetch() {
  local dir=$1 url=$2 commit=$3
  local path="target/corpora/$dir"
  if [ -n "$wanted" ] && [[ $wanted != *" $dir "* ]]; then
    return
  fi
  if [ ! -d "$path/.git" ]; then
    git clone --quiet "$url" "$path"
  fi
  if [ "$(git -C "$path" rev-parse HEAD)" = "$commit" ]; then
    echo "$dir: already at $commit"
    return
  fi
  git -C "$path" cat-file -e "$commit^{commit}" 2>/dev/null || git -C "$path" fetch --quiet origin
  git -C "$path" checkout --quiet --detach "$commit"
  echo "$dir: checked out $commit"
}

fetch olifant https://github.com/sorcererdev/olifant ea15e113f825e8219918bd155ea30e1372ee0e2f
# tag 0.28.1
fetch httpx https://github.com/encode/httpx 26d48e0634e6ee9cdc0533996db289ce4b430177
# This repository itself, from the local checkout: its history must hold the commit (a
# shallow clone does not; CI checks out with fetch-depth 0 for the corpus job).
fetch montjoie "$(pwd)" 5b83f47183284a5484ad04221995c214d8865607
