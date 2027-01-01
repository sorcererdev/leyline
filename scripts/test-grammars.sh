#!/usr/bin/env bash
# Builds the grammars the tests load, into target/test-grammars (or the folder named by
# CARGO_TARGET_DIR, in its test-grammars folder): the core (sorcerer-core) fetches each of
# the languages' grammars at the commit it pins, with git, and compiles it with a C
# compiler. A no-op for a grammar already built. This is the second thing in the project
# that uses the network (the first is scripts/fetch-corpora.sh).
#
# Needs: git and a C compiler (cc, gcc or clang) on PATH. Run it again when the core's
# version changes (crates/leyline-testkit/Cargo.toml). The tests find the folder through
# LEYLINE_GRAMMARS, which .cargo/config.toml sets to target/test-grammars. With
# CARGO_TARGET_DIR set, that value is wrong: set LEYLINE_GRAMMARS to
# $CARGO_TARGET_DIR/test-grammars, where this script builds them.
#
# Usage: scripts/test-grammars.sh
set -euo pipefail
cd "$(dirname "$0")/.."
cargo run -q -p sorcerer-leyline-testkit --bin leyline-test-grammars -- \
  "${CARGO_TARGET_DIR:-target}/test-grammars"
