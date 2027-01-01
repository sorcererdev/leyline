#!/usr/bin/env bash
# The dependency rule between layers. A layered crate keeps its source in five
# layer directories under src/, from the inside out: domain/, ports/, usecases/,
# adapters/, cli/. Code may use its own layer and the layers inside it, never one
# outside it: domain uses no other layer; ports may use domain; usecases may use
# domain and ports; adapters may use all but cli.
#
# scripts/layered-crates.txt names every directory under crates/ once, after one of
# three words: `layered NAME` (this script reads it), `pending NAME` (it will get
# layers; not read yet) or `flat NAME REASON...` (it will not get layers). A crate
# missing from the list, or listed twice, is refused.
#
# In a layered crate, every .rs file under src/ is in a layer directory or bin/, or
# is src/lib.rs, src/main.rs or src/error.rs, or one of the two files named below.
# Each file in a layer directory is read up to a `#[cfg(test)]` line followed by
# `mod tests` and a `{` on that line (blank lines between are allowed); comment lines
# are skipped. A `#[cfg(test)]` followed by `mod tests;` is left out and the rest of
# the file is read; the tests.rs that line names is read as layer code like any other
# file, which errs toward refusing. Refused:
#   - in every layer: a path to an outer layer of the same crate, written as
#     crate::LAYER (in a `use` or an expression), as an item of a `use crate::{...}`
#     group (on one line or several), or as a super:: chain that climbs to src/
#     and then names the layer;
#   - in domain/, ports/ and usecases/: after crate:: (or a super:: chain that
#     climbs to src/) or sorcerer_leyline_NAME::, any name that is not a layer the
#     file may use, or error, budget, tuning (so `use crate::Repo;`, a root
#     re-export, is refused there);
#   - in domain/ and usecases/: std::fs, std::process, std::env, std::net,
#     std::time::SystemTime, Instant::now, Utc::now, Local::now, std::io::stdin,
#     reqwest, canonicalize (also as items of a `use std::{...}` group);
#   - in domain/, ports/ and usecases/: println!, print!, eprintln!, eprint!, dbg!,
#     io::stdout, io::stderr;
#   - in domain/, ports/ and usecases/: sorcerer_core::adapters, where the core loads
#     grammars and reaches the disk and the network (also as an item of a
#     `use sorcerer_core::{...}` group). The core's domain and ports pass.
#
# The check matches text, not meanings. A refused name in a string, or in a comment
# at the end of a line of code outside a `use`, is refused all the same. An alias
# passes: after `use std::time;`, the line `time::SystemTime::now()` is not refused.
# Calls that reach the disk under other names, such as `Path::exists`, and other
# crates' libraries for git or the database, are not on its list.
#
# Forms it misreads, none of which the repository has: an inline `mod inner { ... }`
# shifts the depth of a super:: chain inside it by one; a `/* ... */` comment inside
# a one-line `use crate::{...}` group drops the items after it; `#[cfg(unix)] use ...`
# with the attribute on the same line is not read as a `use`, so the items of its
# group are not judged (a path written out in full still is); a line of the list
# naming a crate directory that does not exist passes.
#
# Usage: scripts/check-layers.sh [ROOT]   (ROOT defaults to the repository)
# Exit 0 when nothing is refused; otherwise exit 1 after printing each refusal as
# `FILE:LINE: LAYER may not use WHAT` or `FILE: WHY`.
set -euo pipefail
root=${1:-$(cd "$(dirname "$0")/.." && pwd)}
cd "$root"
perl -e '
use strict;
use warnings;
use File::Find;

my $list = "scripts/layered-crates.txt";
my @layers = qw(domain ports usecases adapters cli);
my %rank;
@rank{@layers} = (0 .. $#layers);
# Names under a crate root that every layer may use.
my %shared = map { $_ => 1 } qw(error budget tuning);
# Files that may sit at the root of src/ in one crate only.
my %root_file = (
  # The time budget reads the clock and is used all through the domain, as the
  # monorepo core keeps its shared stop flag at its root.
  "leyline-lang/src/budget.rs" => 1,
  # Compiled only under the `tuning` feature, which no shipped build has.
  "leyline-history/src/tuning.rs" => 1,
);
my $where = "is not in a layer directory (domain, ports, usecases, adapters, cli, bin)"
  . " and is not lib.rs, main.rs or error.rs";

# Per file: its name, layer, text, and how many super:: steps reach src/.
my ($file, $layer, $text, $depth, $inner, @found);

my @out;
my %said;
sub refuse { my ($m) = @_; push @out, $m unless $said{$m}++ }

# The list of crates.
my (%status, %count);
if (open my $fh, "<", $list) {
  my $n = 0;
  while (my $line = <$fh>) {
    $n++;
    $line =~ s/\r?\n\z//;
    next if $line =~ /^\s*(?:#|$)/;
    if ($line =~ /^\s*(layered|pending)\s+(\S+)\s*$/ || $line =~ /^\s*(flat)\s+(\S+)\s+\S/) {
      $status{$2} = $1;
      $count{$2}++;
    } else {
      refuse("$list:$n: is not \"layered NAME\", \"pending NAME\" or \"flat NAME REASON\"");
    }
  }
  close $fh;
} else {
  refuse("$list: is missing; it names every crate under crates/");
}
for my $name (sort keys %count) {
  refuse("$list: $name is listed more than once") if $count{$name} > 1;
}

my @crates;
if (opendir my $d, "crates") {
  @crates = sort grep { !/^\./ && -d "crates/$_" } readdir $d;
  closedir $d;
}
for my $crate (@crates) {
  if (!$count{$crate}) { refuse("crates/$crate: is not on $list"); next }
  next if $count{$crate} > 1 || $status{$crate} ne "layered";
  my $src = "crates/$crate/src";
  next unless -d $src;
  my @files;
  find({ no_chdir => 1, wanted => sub { push @files, $_ if /\.rs\z/ && -f $_ } }, $src);
  for my $file (sort @files) {
    (my $rel = $file) =~ s{^\Q$src\E/}{};
    if ($rel =~ m{^(domain|ports|usecases|adapters|cli)/}) {
      check_file($file, $1, $rel);
    } elsif ($rel =~ m{^bin/} || $rel =~ /^(?:lib|main|error)\.rs\z/ || $root_file{"$crate/src/$rel"}) {
      next;
    } else {
      refuse("$file: $where");
    }
  }
}


sub line_of { my ($off) = @_; return (substr($text, 0, $off) =~ tr/\n//) + 1 }
sub found { my ($off, $what) = @_; push @found, [line_of($off), "$file:" . line_of($off) . ": $layer may not use $what"] }

# A path into this crate: NAME is the first name after the crate root.
sub own {
  my ($name, $off, $written) = @_;
  return if $name eq "self" || $name eq "super" || $name eq "crate";
  my $bad = exists $rank{$name} ? $rank{$name} > $rank{$layer} : ($inner && !$shared{$name});
  return unless $bad;
  found($off, "crate::$name" . (defined $written ? " (written $written)" : ""));
}

# A path into another crate of the workspace, judged in the three inner layers only.
sub other {
  my ($crate, $name, $off) = @_;
  return unless $inner;
  return if $name eq "self";
  return if exists $rank{$name} && $rank{$name} <= $rank{$layer};
  return if $shared{$name};
  found($off, "${crate}::$name");
}

# Names that reach the outside world or the terminal, in one path of a use tree.
sub io_names {
  my @p = @_;
  my @n = map { $_->[0] } @p;
  return unless @n;
  my $outside = $layer eq "domain" || $layer eq "usecases";
  if ($n[0] eq "std" && @n > 1) {
    if ($outside && $n[1] =~ /^(?:fs|process|env|net)\z/) { found($p[1][1], "std::$n[1]") }
    if (@n > 2 && $n[1] eq "time" && $n[2] eq "SystemTime" && $outside) { found($p[2][1], "std::time::SystemTime") }
    if (@n > 2 && $n[1] eq "io" && $n[2] eq "stdin" && $outside) { found($p[2][1], "std::io::stdin") }
    if (@n > 2 && $n[1] eq "io" && $n[2] =~ /^(stdout|stderr)\z/ && $inner) { found($p[2][1], "io::$1") }
  }
  if ($outside) {
    found($p[0][1], "reqwest") if $n[0] eq "reqwest";
    for my $s (@p) { found($s->[1], "canonicalize") if $s->[0] eq "canonicalize" }
  }
}

# One flattened path of a use tree: a list of [name, offset in the text].
sub judge_path {
  my @p = @_;
  return unless @p;
  my @n = map { $_->[0] } @p;
  if ($n[0] eq "crate" || $n[0] eq "\$crate") {
    own($n[1], $p[1][1]) if @p > 1;
  } elsif ($n[0] eq "super" || ($n[0] eq "self" && @n > 1 && $n[1] eq "super")) {
    my $i = $n[0] eq "self" ? 1 : 0;
    my $k = 0;
    while ($i < @n && $n[$i] eq "super") { $i++; $k++ }
    own($n[$i], $p[$i][1], join("::", ("super") x $k, $n[$i])) if $k == $depth && $i < @n;
  } elsif ($n[0] =~ /^sorcerer_leyline(?:_\w+)?\z/) {
    other($n[0], $n[1], $p[1][1]) if @p > 1;
  } elsif ($n[0] eq "sorcerer_core" && @n > 1 && $n[1] eq "adapters" && $inner) {
    found($p[0][1], "sorcerer_core::adapters");
  }
  io_names(@p);
}

# A small reader of use trees: `a::b::{c, d::{e, f}}` gives a::b::c, a::b::d::e, a::b::d::f.
our ($S, $B);
sub ws { $S =~ /\G\s*/gc }
sub tree {
  my @path = @_;
  ws();
  $S =~ /\G::/gc;
  while (1) {
    ws();
    return list(@path) if $S =~ /\G\{/gc;
    return \@path unless $S =~ /\G(\$?\w+|\*)/gc;
    push @path, [$1, $B + $-[1]];
    ws();
    next if $S =~ /\G::/gc;
    $S =~ /\Gas\s+\w+/gc;
    return \@path;
  }
}
sub list {
  my @prefix = @_;
  my @paths;
  while (1) {
    ws();
    return @paths if $S =~ /\G\}/gc;
    my $before = pos($S) // 0;
    push @paths, tree(@prefix);
    ws();
    $S =~ /\G,/gc;
    return @paths if (pos($S) // 0) == $before;
  }
}

sub check_file {
  ($file, $layer, my $rel) = @_;
  $inner = $rank{$layer} <= $rank{usecases};
  my @parts = split m{/}, $rel;
  $depth = @parts - ($parts[-1] eq "mod.rs" ? 1 : 0);
  @found = ();

  open my $fh, "<", $file or die "$file: $!";
  my @lines = map { s/\r?\n\z//r } <$fh>;
  close $fh;

  # Stop at #[cfg(test)] followed, after blank lines, by mod tests opening a block on
  # that line. For mod tests; blank both lines and read on.
  my $end = @lines;
  for my $i (0 .. $#lines) {
    next unless $lines[$i] =~ /^\s*#\[cfg\(test\)\]\s*$/;
    my $k = $i + 1;
    $k++ while $k < @lines && $lines[$k] =~ /^\s*$/;
    next unless $k < @lines && $lines[$k] =~ /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+tests\b(.*)/;
    my $rest = $1;
    $rest =~ s{//.*}{};
    if ($rest =~ /\{/) { $end = $i; last }
    if ($rest =~ /^\s*;/) { $lines[$i] = ""; $lines[$k] = "" }
  }

  # Comment lines become empty lines, so line numbers stay as they are.
  my @kept;
  my $in_block = 0;
  for my $line (@lines[0 .. $end - 1]) {
    if ($in_block) {
      if ($line =~ m{\*/}) { $in_block = 0; $line =~ s{^.*?\*/}{}; push @kept, $line } else { push @kept, "" }
      next;
    }
    if ($line =~ m{^\s*//}) { push @kept, ""; next }
    if ($line =~ m{^\s*/\*}) {
      if ($line =~ m{\*/}) { $line =~ s{^.*?\*/}{} } else { $in_block = 1; $line = "" }
    }
    push @kept, $line;
  }
  $text = join("\n", @kept) . "\n";

  # Paths written out in full, in a use or in an expression.
  while ($text =~ /(?<!\w)crate::(\w+|\*)/g) { own($1, $-[1]) }
  while ($text =~ /(?<![\w:])(?:self::)?((?:super::)+)(\w+|\*)/g) {
    my ($chain, $name, $off) = ($1, $2, $-[2]);
    my $k = () = $chain =~ /super/g;
    own($name, $off, "$chain$name") if $k == $depth;
  }
  while ($text =~ /(?<!\w)(sorcerer_leyline(?:_\w+)?)::(\w+|\*)/g) { other($1, $2, $-[2]) }
  if ($inner) {
    while ($text =~ /(?<!\w)sorcerer_core::adapters\b/g) { found($-[0], "sorcerer_core::adapters") }
  }
  if ($layer eq "domain" || $layer eq "usecases") {
    while ($text =~ /\bstd::(fs|process|env|net)\b/g) { found($-[0], "std::$1") }
    for my $name ("std::time::SystemTime", "Instant::now", "Utc::now", "Local::now",
                  "std::io::stdin", "reqwest", "canonicalize") {
      while ($text =~ /\b\Q$name\E\b/g) { found($-[0], $name) }
    }
  }
  if ($inner) {
    while ($text =~ /(?<!\w)(println|print|eprintln|eprint|dbg)!/g) { found($-[0], "$1!") }
    while ($text =~ /\bio::(stdout|stderr)\b/g) { found($-[0], "io::$1") }
  }

  # Use declarations, read as trees, so each item of a group is judged on its own line.
  while ($text =~ /^[ \t]*(?:pub(?:\([^)]*\))?\s+)?use\s+/mg) {
    my $start = pos($text);
    my $semi = index($text, ";", $start);
    $semi = length($text) if $semi < 0;
    local $B = $start;
    local $S = substr($text, $start, $semi - $start);
    $S =~ s{//[^\n]*}{" " x length($&)}ge;
    pos($S) = 0;
    judge_path(@$_) for tree();
    pos($text) = $semi;
  }

  my %seen;
  for my $f (sort { $a->[0] <=> $b->[0] } @found) { refuse($f->[1]) unless $seen{$f->[1]}++ }
}

print "$_\n" for @out;
exit(@out ? 1 : 0);
'
