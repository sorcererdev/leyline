#!/usr/bin/env bash
# Platform code lives in one crate: crates/leyline-platform/.
# Everywhere else under crates/ (src, tests, examples and test modules alike),
# code may not ask which operating system it runs on or reach past std's
# portable API. Refused forms:
#   cfg(unix)  cfg(windows)  cfg(target_os …)   (also inside not(…), any(…))
#   cfg(target_family …)  cfg(target_env …)  cfg(target_vendor …)
#   cfg!(…) and cfg_attr(…, …) of any of these
#   std::os::  os::unix / os::windows (as in `use std::{fs, os::unix::…}`)
#   .canonicalize(  fs::canonicalize(  "HOME"  process_group  Command::new("kill"
#   "/dev/null"   (the Unix null device by name; a test names an empty file instead)
# Comment lines are skipped.
#
# Usage: scripts/check-platform.sh [ROOT]   (ROOT defaults to the repository)
set -euo pipefail
root=${1:-$(cd "$(dirname "$0")/.." && pwd)}
cd "$root"
find crates -name '*.rs' -print0 2>/dev/null | sort -z | perl -0 -ne '
  BEGIN {
    $adapter = "crates/leyline-platform/";
    @plain = ("std::os::", ".canonicalize(", "fs::canonicalize(", "\"HOME\"", "process_group", "Command::new(\"kill\"",
              "\"/dev/null\"");
    $bad = 0;
  }
  chomp(my $file = $_);
  next if index($file, $adapter) == 0;
  open my $fh, "<", $file or die "$file: $!";
  my $n = 0;
  local $/ = "\n";
  while (my $line = <$fh>) {
    $n++;
    next if $line =~ m{^\s*//};
    my @found;
    while ($line =~ /\b(cfg_attr|cfg!?)\(([^)\n]*?)\b(unix|windows|target_(?:os|family|env|vendor))\b/g) {
      my ($macro, $what) = ($1, $3);
      push @found,
          $macro eq "cfg_attr"    ? "cfg_attr($what"
        : $what =~ /^target_/     ? "$macro($what"
        :                           "$macro($what)";
    }
    # an os module reached other than as std::os:: (which is named below)
    while ($line =~ /(?<!std::)\bos::(unix|windows)\b/g) { push @found, "os::$1" }
    for my $form (@plain) {
      push @found, $form if index($line, $form) >= 0;
    }
    for my $form (@found) {
      print "$file:$n: platform code outside $adapter: $form\n";
      $bad = 1;
    }
  }
  close $fh;
  END { exit $bad }
'
