#!/usr/bin/env bash
# Clones the two real corpora, with full history, into target/corpora/ and checks out the
# pinned commit detached. A no-op for a directory already at its commit. This script is the
# only thing in the project that uses the network.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/corpora

fetch() {
  local dir=$1 url=$2 commit=$3
  local path="target/corpora/$dir"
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
