#!/usr/bin/env bash
# Tests scripts/check-layers.sh. It builds a scratch repository in a temporary
# folder, with its own scripts/layered-crates.txt and small crates, plants one
# file for each case, runs the check on it, and looks for the exact line the
# check prints for that case (or for no line about the file, when the case is
# one that passes). It prints one line a case and exits 1 if any case went wrong.
#
# Usage: scripts/check-layers-test.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
check="$here/check-layers.sh"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT

cases=0
failed=0
expected=""

# put FILE LINE...   writes the lines to FILE under the scratch root.
put() {
  local file="$root/$1"
  shift
  mkdir -p "$(dirname "$file")"
  printf '%s\n' "$@" > "$file"
}

ok() { cases=$((cases + 1)); echo "ok $cases - $1"; }
bad() { cases=$((cases + 1)); failed=1; echo "FAIL $cases - $1: $2"; }

# refused CASE LINE   the check must print exactly LINE.
refused() {
  expected="$expected$2"$'\n'
  if printf '%s\n' "$output" | grep -Fxq -- "$2"; then
    ok "$1"
  else
    bad "$1" "expected the line: $2"
  fi
}

# passes CASE PATH   the check must print nothing about PATH (a file or a directory).
passes() {
  local line
  while IFS= read -r line; do
    case "$line" in
      "$2:"* | "$2/"*)
        bad "$1" "expected nothing about $2, got: $line"
        return
        ;;
    esac
  done <<< "$output"
  ok "$1"
}

run_check() {
  set +e
  output=$("$check" "$root" 2>&1)
  status=$?
  set -e
}

# ---------------------------------------------------------------------------
# The first scratch root holds every case. Most files sit in leyline-lang.
root="$scratch/all"
L=crates/leyline-lang/src
layers="domain ports usecases adapters cli"

put scripts/layered-crates.txt \
  "# a comment line" \
  "" \
  "layered leyline-lang" \
  "layered leyline-store" \
  "layered leyline-history" \
  "flat leyline-flat everything here is adapter code" \
  "pending leyline-pending" \
  "layered leyline-twice" \
  "pending leyline-twice" \
  "sideways leyline-odd" \
  "flat leyline-bare"

# Where files may live.
put $L/lib.rs "pub mod domain;" "pub mod ports;" "pub mod usecases;" "pub mod adapters;" "pub mod cli;" \
  "pub use crate::adapters::Repo;"
put $L/main.rs 'fn main() { println!("x"); }'
put $L/error.rs "pub struct Error;"
put $L/bin/x.rs 'fn main() { let _ = std::fs::read("x"); println!("x"); }'
put $L/helper.rs "pub fn helper() {}"
put $L/util/deep.rs "pub fn deep() {}"
put $L/budget.rs "pub struct Budget;"
put crates/leyline-store/src/lib.rs "pub mod domain;"
put crates/leyline-store/src/budget.rs "pub struct Budget;"
put crates/leyline-history/src/lib.rs "pub mod domain;"
put crates/leyline-history/src/tuning.rs "pub struct Tuning;"
put crates/leyline-store/src/tuning.rs "pub struct Tuning;"

# Clean code in every layer.
put $L/domain/mod.rs "pub mod clean;"
put $L/domain/clean.rs \
  "use std::collections::HashMap;" \
  "use crate::domain::other::Thing;" \
  "use crate::error::Error;" \
  "use crate::budget::Budget;" \
  "use crate::tuning::Tuning;" \
  "use super::other;" \
  "use sorcerer_leyline_store::domain::Shape;" \
  "use crate::{domain::a, error::Error};" \
  'pub fn f() -> String { format!("x") }'
put $L/ports/clean.rs "use crate::domain::a;" "use crate::ports::b;" "use sorcerer_leyline_store::ports::c;"
put $L/usecases/clean.rs "use crate::domain::a;" "use crate::ports::b;" "use crate::usecases::c;" \
  "use crate::{" "    domain::a," "    ports::b," "    usecases::c," "};"
put $L/adapters/clean.rs "use crate::domain::a;" "use crate::usecases::c;" "use std::fs;" 'pub fn f() { println!("x"); }'
put $L/cli/clean.rs "use crate::adapters::a;" "use crate::Repo;" 'pub fn f() { println!("x"); }'

# A flat crate full of the refused forms, and a pending crate the same.
for kind in flat pending; do
  put crates/leyline-$kind/src/helper.rs 'pub fn f() { println!("x"); let _ = std::fs::read("x"); }'
  put crates/leyline-$kind/src/domain/x.rs "use crate::adapters::x;" "use std::fs;" 'pub fn f() { println!("x"); }'
done
put crates/leyline-unlisted/src/lib.rs "pub fn f() {}"
put crates/leyline-twice/src/lib.rs "pub fn f() {}"

# Each pair of layers, outward and inward.
i=0
for from in $layers; do
  j=0
  for to in $layers; do
    if [ "$j" -gt "$i" ]; then
      put $L/$from/out_$to.rs "use crate::$to::x;"
    elif [ "$j" -lt "$i" ]; then
      put $L/$from/in_$to.rs "use crate::$to::x;"
    fi
    j=$((j + 1))
  done
  i=$((i + 1))
done

# Each written form for one pair, use case to adapter.
put $L/usecases/form_use.rs "use crate::adapters::x;"
put $L/usecases/form_pub_crate.rs "pub(crate) use crate::adapters::x;"
put $L/usecases/form_expr.rs "pub fn f() {" "    crate::adapters::x::f();" "}"
put $L/usecases/form_group_one.rs "use crate::{domain::a, adapters::b};"
put $L/usecases/form_group_three.rs "use crate::{" "    domain::a, adapters::b," "};"
put $L/usecases/form_group_four.rs "use crate::{" "    domain::a," "    adapters::b," "};"
put $L/usecases/form_group_nested.rs "use crate::{domain::{a, b}, adapters::{c, d}};"
# usecases/a/mod.rs is the module crate::usecases::a: two steps up is the crate root.
put $L/usecases/a/mod.rs "pub mod b;" "use super::super::adapters::x;"
# usecases/a/b.rs is the module crate::usecases::a::b: three steps up is the crate root,
# and two steps up is still crate::usecases.
put $L/usecases/a/b.rs "use super::super::super::adapters::x;"
put $L/usecases/a/c.rs "use super::super::adapters::x;"
put $L/usecases/a/d.rs "use super::super::super::{domain::x, adapters::y};"
put $L/usecases/a/e.rs "pub fn f() { super::super::super::adapters::x::f(); }"
put $L/usecases/a/self_super.rs "use self::super::super::super::adapters::x;"
put $L/usecases/root_by_super.rs "use super::super::Repo;"
put $L/usecases/near_super.rs "use super::Repo;"
put $L/usecases/form_dollar_crate.rs 'macro_rules! m { () => { $crate::adapters::x::f() }; }'
put $L/usecases/form_indented.rs "pub fn f() {" "    use crate::{domain::a, adapters::b};" "}"
put $L/usecases/form_as.rs "use crate::{domain::a as b, adapters::c as d};"
put $L/usecases/form_glob.rs "use crate::*;"
put $L/usecases/form_group_comment.rs "use crate::{" "    domain::a, // then adapters::b" "    adapters::c," "};"

# Root re-exports and other crates.
put $L/usecases/reexport_crate.rs "use crate::Repo;"
put $L/usecases/reexport_other.rs "use sorcerer_leyline_history::Repo;"
put $L/usecases/other_ports.rs "use sorcerer_leyline_history::ports::x;"
put $L/usecases/error_path.rs "pub fn f() -> crate::error::Error { todo!() }"
put $L/domain/platform_files.rs "use sorcerer_leyline_platform::files::x;"
put $L/adapters/platform_files.rs "use sorcerer_leyline_platform::files::x;"
put $L/domain/store_usecases.rs "use sorcerer_leyline_store::usecases::x;"
put $L/usecases/store_usecases.rs "use sorcerer_leyline_store::usecases::x;"
put $L/ports/reexport_group.rs "use sorcerer_leyline_store::{ports::x, Store};"
put $L/domain/other_budget.rs "use sorcerer_leyline_lang::budget::Budget;"

# The core's adapters, where it loads grammars, and its domain.
for layer in domain ports usecases adapters; do
  put $L/$layer/core_adapters.rs "use sorcerer_core::adapters::grammar::load;"
done
put $L/domain/core_adapters_group.rs "use sorcerer_core::{domain::language::Languages, adapters::grammar};"
put $L/usecases/core_adapters_expr.rs "pub fn f() {" "    sorcerer_core::adapters::grammar::load();" "}"
put $L/domain/core_domain.rs "use sorcerer_core::domain::language::Languages;"

# Each I/O name: slug, the name the check prints, and a line using it.
io_names="fs process env net systemtime instant utc local stdin reqwest canonicalize"
io_what() {
  case "$1" in
    fs) echo "std::fs" ;; process) echo "std::process" ;; env) echo "std::env" ;;
    net) echo "std::net" ;; systemtime) echo "std::time::SystemTime" ;;
    instant) echo "Instant::now" ;; utc) echo "Utc::now" ;; local) echo "Local::now" ;;
    stdin) echo "std::io::stdin" ;; reqwest) echo "reqwest" ;; canonicalize) echo "canonicalize" ;;
  esac
}
io_line() {
  case "$1" in
    fs) echo "use std::fs;" ;;
    process) echo "use std::process::Command;" ;;
    env) echo 'pub fn f() { let _ = std::env::var("X"); }' ;;
    net) echo "use std::net::TcpStream;" ;;
    systemtime) echo "use std::time::SystemTime;" ;;
    instant) echo "pub fn f() { let _ = Instant::now(); }" ;;
    utc) echo "pub fn f() { let _ = chrono::Utc::now(); }" ;;
    local) echo "pub fn f() { let _ = chrono::Local::now(); }" ;;
    stdin) echo "pub fn f() { let _ = std::io::stdin(); }" ;;
    reqwest) echo "use reqwest::Client;" ;;
    canonicalize) echo "pub fn f(p: &Path) { let _ = p.canonicalize(); }" ;;
  esac
}
for slug in $io_names; do
  for layer in domain usecases adapters; do
    put $L/$layer/io_$slug.rs "$(io_line $slug)"
  done
done
put $L/domain/io_group.rs "use std::{fs, io};"
put $L/domain/io_time_group.rs "use std::time::{Duration, SystemTime};"
put $L/domain/io_io_group.rs "use std::io::{self, stdin};"
put $L/ports/io_fs.rs "use std::fs;"

# Each terminal form: slug, the name the check prints, and a line using it.
term_names="println print eprintln eprint dbg stdout stderr"
term_what() {
  case "$1" in
    println) echo 'println!' ;; print) echo 'print!' ;; eprintln) echo 'eprintln!' ;;
    eprint) echo 'eprint!' ;; dbg) echo 'dbg!' ;; stdout) echo 'io::stdout' ;; stderr) echo 'io::stderr' ;;
  esac
}
term_line() {
  case "$1" in
    stdout | stderr) echo "pub fn f() { let _ = std::io::$1(); }" ;;
    *) echo "pub fn f() { $1!(\"x\"); }" ;;
  esac
}
for slug in $term_names; do
  for layer in domain ports usecases adapters; do
    put $L/$layer/term_$slug.rs "$(term_line $slug)"
  done
done

# The same forms on comment lines, and inside the tests module.
put $L/domain/commented.rs \
  "// use crate::adapters::x;" \
  "    // crate::Repo and sorcerer_leyline_store::Store" \
  "/// std::fs, std::process, Instant::now(), println!(\"x\")" \
  "//! io::stdout and reqwest" \
  "/* use crate::cli::x;" \
  "   std::env and eprintln!(\"x\") */" \
  "pub fn f() {}"
put $L/domain/with_tests.rs \
  "pub fn f() {}" \
  "" \
  "#[cfg(test)]" \
  "mod tests {" \
  "    use crate::adapters::x;" \
  "    use std::fs;" \
  "    fn g() { println!(\"x\"); let _ = std::io::stdout(); }" \
  "}"
put $L/usecases/with_pub_tests.rs \
  "pub fn f() {}" \
  "#[cfg(test)]" \
  "" \
  "pub mod tests {" \
  "    use crate::Repo;" \
  "    use std::time::SystemTime;" \
  "}"
# mod tests; names a file: the two lines are left out and the rest is read, and so is
# the tests.rs it names. mod tests { opens the module: nothing after it is read.
put $L/domain/tests_file.rs \
  "#[cfg(test)]" \
  "mod tests;" \
  "use crate::adapters::x;" \
  "use std::fs;" \
  "pub fn f() { println!(\"x\"); }"
put $L/domain/tests.rs "pub fn g() { println!(\"x\"); }"
put $L/domain/tests_block.rs \
  "#[cfg(test)]" \
  "mod tests {" \
  "use crate::adapters::x;" \
  "use std::fs;" \
  "pub fn f() { println!(\"x\"); }" \
  "}"
put $L/domain/tests_file_comment.rs \
  "#[cfg(test)]" \
  "mod tests; // see {" \
  "use crate::adapters::x;"
put $L/domain/tests_block_comment.rs \
  "#[cfg(test)]" \
  "mod tests { // x" \
  "use crate::adapters::x;" \
  "}"
put $L/domain/test_helper.rs \
  "#[cfg(test)]" \
  "fn helper() {" \
  "    println!(\"x\");" \
  "}"

run_check

# ---------------------------------------------------------------------------
if [ "$status" -eq 1 ]; then ok "the check exits 1 when it refuses something"; else
  bad "the check exits 1 when it refuses something" "exit status $status"; fi

passes "a flat crate full of refused forms passes" crates/leyline-flat
passes "a pending crate is not read" crates/leyline-pending
refused "a crate missing from the list is refused by name" \
  "crates/leyline-unlisted: is not on scripts/layered-crates.txt"
refused "a crate listed twice is refused" \
  "scripts/layered-crates.txt: leyline-twice is listed more than once"
refused "a list line with an unknown word is refused" \
  "scripts/layered-crates.txt:10: is not \"layered NAME\", \"pending NAME\" or \"flat NAME REASON\""
refused "a flat line with no reason is refused" \
  "scripts/layered-crates.txt:11: is not \"layered NAME\", \"pending NAME\" or \"flat NAME REASON\""

where="is not in a layer directory (domain, ports, usecases, adapters, cli, bin) and is not lib.rs, main.rs or error.rs"
refused "src/helper.rs in a layered crate is refused" "$L/helper.rs: $where"
refused "src/util/deep.rs in a layered crate is refused" "$L/util/deep.rs: $where"
passes "src/lib.rs is allowed" $L/lib.rs
passes "src/main.rs is allowed" $L/main.rs
passes "src/error.rs is allowed" $L/error.rs
passes "src/bin/x.rs is allowed and not read" $L/bin/x.rs
passes "budget.rs is allowed in leyline-lang" $L/budget.rs
refused "budget.rs is refused in another crate" "crates/leyline-store/src/budget.rs: $where"
passes "tuning.rs is allowed in leyline-history" crates/leyline-history/src/tuning.rs
refused "tuning.rs is refused in another crate" "crates/leyline-store/src/tuning.rs: $where"

for layer in $layers; do
  passes "clean code in $layer passes" $L/$layer/clean.rs
done
passes "the domain's mod.rs passes" $L/domain/mod.rs

i=0
for from in $layers; do
  j=0
  for to in $layers; do
    if [ "$j" -gt "$i" ]; then
      refused "$from may not use $to" "$L/$from/out_$to.rs:1: $from may not use crate::$to"
    elif [ "$j" -lt "$i" ]; then
      passes "$from may use $to" $L/$from/in_$to.rs
    fi
    j=$((j + 1))
  done
  i=$((i + 1))
done

u="usecases may not use"
refused "form: use crate::adapters::x" "$L/usecases/form_use.rs:1: $u crate::adapters"
refused "form: pub(crate) use" "$L/usecases/form_pub_crate.rs:1: $u crate::adapters"
refused "form: a path in an expression" "$L/usecases/form_expr.rs:2: $u crate::adapters"
refused "form: a group on one line" "$L/usecases/form_group_one.rs:1: $u crate::adapters"
refused "form: a group over three lines" "$L/usecases/form_group_three.rs:2: $u crate::adapters"
refused "form: a group over four lines" "$L/usecases/form_group_four.rs:3: $u crate::adapters"
refused "form: nested groups" "$L/usecases/form_group_nested.rs:1: $u crate::adapters"
refused "form: super::super from usecases/a/mod.rs" \
  "$L/usecases/a/mod.rs:2: $u crate::adapters (written super::super::adapters)"
refused "form: super::super::super from usecases/a/b.rs" \
  "$L/usecases/a/b.rs:1: $u crate::adapters (written super::super::super::adapters)"
passes "super::super from usecases/a/c.rs stays in crate::usecases" $L/usecases/a/c.rs
refused "form: a group after a super chain" \
  "$L/usecases/a/d.rs:1: $u crate::adapters (written super::super::super::adapters)"
refused "form: a super chain in an expression" \
  "$L/usecases/a/e.rs:1: $u crate::adapters (written super::super::super::adapters)"
refused "a super chain to a root name is refused" \
  "$L/usecases/root_by_super.rs:1: $u crate::Repo (written super::super::Repo)"
passes "a super chain that stays in the layer passes" $L/usecases/near_super.rs
refused "form: self::super::super::super from usecases/a/self_super.rs" \
  "$L/usecases/a/self_super.rs:1: $u crate::adapters (written super::super::super::adapters)"
refused "form: \$crate:: in a macro" "$L/usecases/form_dollar_crate.rs:1: $u crate::adapters"
refused "form: an indented use in a function body" "$L/usecases/form_indented.rs:2: $u crate::adapters"
refused "form: as inside a use tree" "$L/usecases/form_as.rs:1: $u crate::adapters"
refused "form: use crate::*" "$L/usecases/form_glob.rs:1: $u crate::*"
refused "form: a trailing // comment in a group is left out, the next item is read" \
  "$L/usecases/form_group_comment.rs:3: $u crate::adapters"
passes "the crate root may re-export" $L/lib.rs
passes "cli may use a root re-export" $L/cli/clean.rs

refused "use crate::Repo in a use case is refused" "$L/usecases/reexport_crate.rs:1: $u crate::Repo"
refused "use sorcerer_leyline_history::Repo in a use case is refused" \
  "$L/usecases/reexport_other.rs:1: $u sorcerer_leyline_history::Repo"
passes "sorcerer_leyline_history::ports in a use case passes" $L/usecases/other_ports.rs
passes "crate::error::Error passes" $L/usecases/error_path.rs
refused "sorcerer_leyline_platform::files in a domain file is refused" \
  "$L/domain/platform_files.rs:1: domain may not use sorcerer_leyline_platform::files"
passes "sorcerer_leyline_platform::files in an adapter passes" $L/adapters/platform_files.rs
refused "sorcerer_leyline_store::usecases in a domain file is refused" \
  "$L/domain/store_usecases.rs:1: domain may not use sorcerer_leyline_store::usecases"
passes "sorcerer_leyline_store::usecases in a use case passes" $L/usecases/store_usecases.rs
refused "a root name in a group of another crate is refused" \
  "$L/ports/reexport_group.rs:1: ports may not use sorcerer_leyline_store::Store"
passes "another crate's budget in a domain file passes" $L/domain/other_budget.rs

for layer in domain ports usecases; do
  refused "sorcerer_core::adapters in $layer is refused" \
    "$L/$layer/core_adapters.rs:1: $layer may not use sorcerer_core::adapters"
done
passes "sorcerer_core::adapters in adapters passes" $L/adapters/core_adapters.rs
refused "sorcerer_core::adapters in a group is refused" \
  "$L/domain/core_adapters_group.rs:1: domain may not use sorcerer_core::adapters"
refused "sorcerer_core::adapters in an expression is refused" \
  "$L/usecases/core_adapters_expr.rs:2: usecases may not use sorcerer_core::adapters"
passes "sorcerer_core::domain in a domain file passes" $L/domain/core_domain.rs

for slug in $io_names; do
  what=$(io_what $slug)
  refused "$what in domain is refused" "$L/domain/io_$slug.rs:1: domain may not use $what"
  refused "$what in usecases is refused" "$L/usecases/io_$slug.rs:1: usecases may not use $what"
  passes "$what in adapters passes" $L/adapters/io_$slug.rs
done
refused "use std::{fs, io} in domain is refused" "$L/domain/io_group.rs:1: domain may not use std::fs"
refused "use std::time::{Duration, SystemTime} in domain is refused" \
  "$L/domain/io_time_group.rs:1: domain may not use std::time::SystemTime"
refused "use std::io::{self, stdin} in domain is refused" \
  "$L/domain/io_io_group.rs:1: domain may not use std::io::stdin"
passes "std::fs in ports passes" $L/ports/io_fs.rs

for slug in $term_names; do
  what=$(term_what $slug)
  for layer in domain ports usecases; do
    refused "$what in $layer is refused" "$L/$layer/term_$slug.rs:1: $layer may not use $what"
  done
  passes "$what in adapters passes" $L/adapters/term_$slug.rs
done

passes "the refused forms on comment lines pass" $L/domain/commented.rs
passes "the refused forms after #[cfg(test)] mod tests pass" $L/domain/with_tests.rs
passes "the refused forms after #[cfg(test)], a blank line and pub mod tests pass" \
  $L/usecases/with_pub_tests.rs
refused "after #[cfg(test)] mod tests; the use of an adapter is read" \
  "$L/domain/tests_file.rs:3: domain may not use crate::adapters"
refused "after #[cfg(test)] mod tests; std::fs is read" \
  "$L/domain/tests_file.rs:4: domain may not use std::fs"
refused "after #[cfg(test)] mod tests; println! is read" \
  "$L/domain/tests_file.rs:5: domain may not use println!"
refused "the tests.rs that mod tests; names is read as layer code" \
  "$L/domain/tests.rs:1: domain may not use println!"
passes "the same lines after #[cfg(test)] mod tests { pass" $L/domain/tests_block.rs
refused "a { in a comment after mod tests; does not stop the reading" \
  "$L/domain/tests_file_comment.rs:3: domain may not use crate::adapters"
passes "a comment after mod tests { does not stop it from stopping the reading" \
  $L/domain/tests_block_comment.rs
refused "#[cfg(test)] on an item that is not mod tests is still read" \
  "$L/domain/test_helper.rs:3: domain may not use println!"

# Every printed line must be one this test expected.
unexpected=$(printf '%s\n' "$output" | grep -v '^$' | grep -Fxv -- "$(printf '%s' "$expected")" || true)
if [ -z "$unexpected" ]; then ok "the check printed no line this test did not expect"; else
  bad "the check printed no line this test did not expect" "got: $unexpected"; fi

# ---------------------------------------------------------------------------
# The second scratch root holds only clean code: the check prints nothing and exits 0.
root="$scratch/clean"
put scripts/layered-crates.txt "layered leyline-lang" "flat leyline-flat a reason"
put $L/lib.rs "pub mod domain;"
put $L/error.rs "pub struct Error;"
put $L/budget.rs "pub struct Budget;"
for layer in $layers; do
  put $L/$layer/mod.rs "pub mod clean;"
done
put $L/domain/clean.rs "use crate::error::Error;" "use crate::budget::Budget;"
put $L/ports/clean.rs "use crate::domain::a;"
put $L/usecases/clean.rs "use crate::{domain::a, ports::b};"
put $L/adapters/clean.rs "use crate::usecases::c;" "use std::fs;"
put $L/cli/clean.rs "use crate::adapters::a;" 'pub fn f() { println!("x"); }'
put crates/leyline-flat/src/domain/x.rs "use crate::adapters::x;"
run_check
if [ "$status" -eq 0 ] && [ -z "$output" ]; then ok "clean code in every layer: exit 0, nothing printed"; else
  bad "clean code in every layer: exit 0, nothing printed" "exit $status, output: $output"; fi

echo "$cases cases"
if [ "$failed" -ne 0 ]; then
  echo "check-layers-test: some cases failed" >&2
  exit 1
fi
