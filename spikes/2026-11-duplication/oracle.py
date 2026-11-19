#!/usr/bin/env python3
"""An independent oracle for the exact levels of the duplication measurement.

Usage: python3 -I oracle.py TREE LISTING [--names]

LISTING is tab-separated, one function a line:
    path<TAB>first_line<TAB>last_line<TAB>data<TAB>set

The oracle reads the source of TREE with `ast` and `tokenize` only (it never
imports or executes anything of the tree), computes for every listed function a
canonical text that is "the same but for names and values", groups the listed
functions by that text, and compares its grouping with the listing's `set`
column.

The canonical text:
- decorators included; docstrings and other bare string statements left out;
- every name (variables, attributes, parameters, keyword-argument names,
  imported names, names of nested definitions, a call to the function itself)
  numbered by first occurrence, one numbering per function shared by all names
  of the same spelling; dotted imported names are numbered part by part;
- the function's own name in its `def` line is one fixed mark;
- every number written as its type (int, float, complex);
- every string written as its prefix letters, lower case, in the order written,
  read from the tokens, and nothing else; an f-string is one value: its prefix
  letters and its interpolated expressions as code (with their conversions),
  its pieces of text left out whatever their number and place;
- True, False, None (and Ellipsis) kept as they are;
- for a function the listing marks as data (data = 1), every constant is kept
  as written: a number as its token text; a string as its prefix letters and
  the text between its quotes as written; an f-string as its prefix letters,
  the text of each constant piece as written in the source, and its
  expressions as code (declined when a piece's text cannot be recovered).

The data flag changes how a function's constants are written, so a data = 1
function is never together with a data = 0 one. That is intended: the engine
gives equal code the same flag, so it cannot list them together either.

A function with two string literals side by side (implicit concatenation) is
declined, and so is one using a construct the specification does not settle
(an f-string format spec or `=` self-documenting field, a template string, a
bare f-string or bytes statement). Every function of a file on which
`ast.parse` fails, or whose walk overflows the stack, is undecided too. A
declined function is "undecided" and takes no part in the comparison.
"""

import ast
import bisect
import hashlib
import io
import os
import posixpath
import sys
import tokenize

USAGE = "usage: python3 -I oracle.py TREE LISTING [--names]"

STRING_START = {tokenize.STRING}
STRING_END = {tokenize.STRING}
for _n in ("FSTRING_START", "TSTRING_START"):
    if hasattr(tokenize, _n):
        STRING_START.add(getattr(tokenize, _n))
for _n in ("FSTRING_END", "TSTRING_END"):
    if hasattr(tokenize, _n):
        STRING_END.add(getattr(tokenize, _n))
FSTRING_START = getattr(tokenize, "FSTRING_START", None)
FSTRING_END = getattr(tokenize, "FSTRING_END", None)
TSTRING_START = getattr(tokenize, "TSTRING_START", None)
TSTRING_END = getattr(tokenize, "TSTRING_END", None)
SKIPPED_TOKENS = {tokenize.NL, tokenize.COMMENT}

# Fields whose string values are not names.
NOT_NAME_FIELDS = {"type_comment", "kind", "tag"}
# Fields whose string values are dotted names, numbered part by part.
DOTTED_FIELDS = {("alias", "name"), ("ImportFrom", "module")}


class InputError(Exception):
    pass


class Undecided(Exception):
    pass


def prefix_of(token_text):
    """The prefix letters of a string token, lower case, in the order written."""
    i = 0
    while i < len(token_text) and token_text[i] not in "'\"":
        i += 1
    return token_text[:i].lower()


def newlines(text):
    """Line endings as Python reads them: CRLF and a lone CR become LF."""
    return text.replace("\r\n", "\n").replace("\r", "\n")


class SourceFile:
    """One file of the tree, parsed once."""

    def __init__(self, full_path):
        with open(full_path, "rb") as f:
            raw = f.read()
        self.error = None
        try:
            encoding, _ = tokenize.detect_encoding(io.BytesIO(raw).readline)
            text = raw.decode(encoding)
            if text.startswith("﻿"):
                text = text[1:]
            self.lines = io.StringIO(text).readlines()
            self.tree = ast.parse(text)
            self.tokens = list(tokenize.generate_tokens(io.StringIO(text).readline))
        except Exception as exc:  # anything ast.parse or tokenize raises,
            # RecursionError and MemoryError included
            self.error = "file does not parse with this Python: %s" % type(exc).__name__
            self.functions = {}
            return
        # Token text at each (line, byte column) for strings and numbers.
        self.token_lines = [t.start[0] for t in self.tokens]
        self.literal_at = {}
        for tok in self.tokens:
            if tok.type in STRING_START or tok.type == tokenize.NUMBER:
                self.literal_at[(tok.start[0], self.byte_col(tok.start))] = tok
        self.functions = {}
        for node in ast.walk(self.tree):
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                first = node.decorator_list[0].lineno if node.decorator_list else node.lineno
                self.functions.setdefault(first, node)

    def ends_at(self, fn, last):
        """The listed last line is the function's last line by `ast`, or later
        with only blank or comment-only lines in between."""
        if last == fn.end_lineno:
            return True
        if last < fn.end_lineno or last > len(self.lines):
            return False
        for line in self.lines[fn.end_lineno:last]:
            stripped = line.strip()
            if stripped and not stripped.startswith("#"):
                return False
        return True

    def byte_col(self, pos):
        line, col = pos
        if line - 1 < len(self.lines):
            return len(self.lines[line - 1][:col].encode("utf-8"))
        return col

    def text_between(self, line, col, end_line, end_col):
        """Source text between two (line, UTF-8 byte column) positions."""
        if line < 1 or end_line > len(self.lines) or end_line < line:
            return None
        chunk = [l.encode("utf-8") for l in self.lines[line - 1:end_line]]
        if len(chunk) == 1:
            piece = chunk[0][col:end_col]
        else:
            piece = chunk[0][col:] + b"".join(chunk[1:-1]) + chunk[-1][:end_col]
        try:
            return piece.decode("utf-8")
        except UnicodeDecodeError:
            return None

    def tokens_between(self, first_line, last_line):
        lo = bisect.bisect_left(self.token_lines, first_line)
        hi = bisect.bisect_right(self.token_lines, last_line)
        return [t for t in self.tokens[lo:hi] if t.end[0] <= last_line]


def check_tokens(tokens):
    """Decline implicit concatenation and f-string `=` fields."""
    significant = [t for t in tokens if t.type not in SKIPPED_TOKENS]
    fdepth = 0
    for i, tok in enumerate(significant):
        nxt = significant[i + 1] if i + 1 < len(significant) else None
        if tok.type in STRING_END and nxt is not None and nxt.type in STRING_START:
            raise Undecided("declined: string literals side by side, line %d" % tok.start[0])
        if tok.type in (FSTRING_START, TSTRING_START) and tok.type is not None:
            fdepth += 1
        elif tok.type in (FSTRING_END, TSTRING_END) and tok.type is not None:
            fdepth -= 1
        elif (fdepth > 0 and tok.type == tokenize.OP and tok.string == "="
              and nxt is not None and nxt.type == tokenize.OP
              and nxt.string in ("}", "!", ":")):
            raise Undecided("f-string '=' field, line %d" % tok.start[0])


def is_bare_text(stmt):
    return (isinstance(stmt, ast.Expr) and isinstance(stmt.value, ast.Constant)
            and isinstance(stmt.value.value, str))


class Canon:
    def __init__(self, src, keep_values):
        self.src = src
        self.keep = keep_values
        self.out = []
        self.names = {}

    def name(self, s):
        n = self.names.get(s)
        if n is None:
            n = self.names[s] = len(self.names)
        self.out.append("n%d" % n)

    def literal_token(self, node):
        key = (node.lineno, node.col_offset)
        tok = self.src.literal_at.get(key)
        if tok is None:
            raise Undecided("no token for a literal at line %d" % node.lineno)
        return tok

    def constant(self, node):
        v = node.value
        if v is None or v is True or v is False or v is Ellipsis:
            self.out.append("K" + repr(v))
        elif isinstance(v, (str, bytes)):
            tok = self.literal_token(node)
            if self.keep:
                prefix = prefix_of(tok.string)
                body = tok.string[len(prefix):]
                q = 3 if body[:3] in ('"""', "'''") else 1
                self.out.append("S=" + prefix + ":" + newlines(body[q:-q]))
            else:
                self.out.append("S:" + prefix_of(tok.string))
        elif isinstance(v, (int, float, complex)):
            if self.keep:
                tok = self.literal_token(node)
                self.out.append("N=" + tok.string)
            else:
                self.out.append("N:" + type(v).__name__)
        else:
            raise Undecided("constant of type %s" % type(v).__name__)

    def joined(self, node):
        # An f-string is one value: its prefix letters and its expressions as
        # code. Its pieces of text are left out, unless the function is data,
        # where each is kept as written in the source.
        tok = self.literal_token(node)
        prefix = prefix_of(tok.string)
        quote = tok.string[len(prefix):]
        self.out.append(("F=" if self.keep else "F:") + prefix)
        self.out.append("(")
        for part in node.values:
            if isinstance(part, ast.Constant):
                if self.keep:
                    self.out.append("P=" + self.piece_as_written(part, prefix, quote))
            elif isinstance(part, ast.FormattedValue):
                if part.format_spec is not None:
                    raise Undecided("f-string format spec, line %d" % part.lineno)
                self.out.append("FV%d" % part.conversion)
                self.walk(part.value)
            else:
                raise Undecided("f-string part %s" % type(part).__name__)
        self.out.append(")")

    def piece_as_written(self, part, prefix, quote):
        """The source text of a constant piece of an f-string, checked
        against its value; declined when it cannot be recovered."""
        text = None
        if getattr(part, "end_lineno", None) is not None:
            text = self.src.text_between(part.lineno, part.col_offset,
                                         part.end_lineno, part.end_col_offset)
        if text is not None:
            text = newlines(text)
        ok = False
        if text is not None and quote in ('"', "'", '"""', "'''"):
            literal = (prefix.replace("f", "") + quote
                       + text.replace("{{", "{").replace("}}", "}") + quote)
            try:
                ok = ast.literal_eval(literal) == part.value
            except Exception:
                ok = False
        if not ok:
            raise Undecided("text of an f-string piece not recoverable, line %d" % part.lineno)
        return text

    def stmt_list(self, items):
        self.out.append("[")
        for item in items:
            if isinstance(item, ast.stmt) and isinstance(item, ast.Expr):
                v = item.value
                if is_bare_text(item):
                    continue
                if isinstance(v, ast.JoinedStr) or (
                        isinstance(v, ast.Constant) and isinstance(v.value, bytes)):
                    raise Undecided("bare f-string or bytes statement, line %d" % item.lineno)
            self.walk(item)
        self.out.append("]")

    def value(self, owner, field, v):
        if isinstance(v, ast.AST):
            self.walk(v)
        elif isinstance(v, list):
            if v and isinstance(v[0], ast.stmt):
                self.stmt_list(v)
            else:
                self.out.append("[")
                for item in v:
                    self.value(owner, field, item)
                self.out.append("]")
        elif v is None:
            self.out.append("~")
        elif isinstance(v, str):
            if (owner, field) in DOTTED_FIELDS:
                if v == "*":
                    self.out.append("*")
                else:
                    parts = v.split(".")
                    self.out.append("D%d" % len(parts))
                    for p in parts:
                        self.name(p)
            else:
                self.name(v)
        elif isinstance(v, (bool, int)):
            self.out.append("i" + repr(v))
        else:
            raise Undecided("field %s.%s of type %s" % (owner, field, type(v).__name__))

    def walk(self, node):
        if isinstance(node, ast.Constant):
            self.constant(node)
            return
        if isinstance(node, ast.JoinedStr):
            self.joined(node)
            return
        kind = type(node).__name__
        if kind in ("TemplateStr", "Interpolation"):
            raise Undecided("template string, line %d" % getattr(node, "lineno", 0))
        if isinstance(node, (ast.expr_context,)):
            return
        self.out.append(kind)
        self.out.append("{")
        for field in node._fields:
            if field == "ctx" or field in NOT_NAME_FIELDS:
                continue
            self.value(kind, field, getattr(node, field, None))
        self.out.append("}")

    def function(self, fn):
        self.out.append(type(fn).__name__)
        self.out.append("@")
        self.value(type(fn).__name__, "decorator_list", fn.decorator_list)
        self.out.append("SELF")
        for field in fn._fields:
            if field in ("name", "decorator_list", "type_comment"):
                continue
            self.out.append(field)
            self.value(type(fn).__name__, field, getattr(fn, field, None))
        return hashlib.sha256("\x1f".join(self.out).encode("utf-8")).hexdigest()


def read_listing(path):
    rows = []
    try:
        with open(path, encoding="utf-8") as f:
            for n, line in enumerate(f, 1):
                line = line.rstrip("\r\n")
                if not line.strip():
                    continue
                fields = line.split("\t")
                if len(fields) != 5:
                    raise InputError("listing row %d: expected 5 tab-separated fields" % n)
                p, first, last, data, group = fields
                if not p or os.path.isabs(p) or p.startswith("/"):
                    raise InputError("listing row %d: path %r is absolute or empty" % (n, p))
                p = posixpath.normpath(p)
                if p == ".." or p.startswith("../") or p == ".":
                    raise InputError("listing row %d: path %r leaves the tree" % (n, fields[0]))
                try:
                    first, last = int(first), int(last)
                except ValueError:
                    raise InputError("listing row %d: lines are not numbers" % n)
                if data not in ("0", "1"):
                    raise InputError("listing row %d: data is not 0 or 1" % n)
                if group != "-" and not group.strip():
                    raise InputError("listing row %d: empty set" % n)
                rows.append({"row": n, "path": p, "first": first, "last": last,
                             "data": data == "1", "set": None if group == "-" else group})
    except (OSError, UnicodeDecodeError) as exc:
        raise InputError("cannot read listing: %s" % exc)
    seen = {}
    for r in rows:
        key = (r["path"], r["first"])
        if key in seen:
            raise InputError("listing row %d: %s:%d is already listed on row %d"
                             % (r["row"], r["path"], r["first"], seen[key]))
        seen[key] = r["row"]
    return rows


def main(argv):
    args = [a for a in argv if a != "--names"]
    names = len(args) != len(argv)
    if len(args) != 2 or any(a.startswith("-") for a in args):
        print(USAGE, file=sys.stderr)
        return 2
    tree, listing = args
    if not os.path.isdir(tree):
        print("input error: %s is not a directory" % tree, file=sys.stderr)
        return 2
    try:
        rows = read_listing(listing)
        files = {}
        for r in rows:
            if r["path"] not in files:
                full = os.path.join(tree, r["path"])
                try:
                    files[r["path"]] = SourceFile(full)
                except OSError as exc:
                    raise InputError("listing row %d: cannot read %s: %s"
                                     % (r["row"], r["path"], exc))
            src = files[r["path"]]
            r["id"] = "%s:%d" % (r["path"], r["first"])
            if src.error:
                r["undecided"] = src.error
                continue
            fn = src.functions.get(r["first"])
            if fn is None:
                raise InputError("listing row %d: no function at %s line %d"
                                 % (r["row"], r["path"], r["first"]))
            if not src.ends_at(fn, r["last"]):
                raise InputError("listing row %d: the function at %s line %d ends at line %d,"
                                 " not %d" % (r["row"], r["path"], r["first"],
                                             fn.end_lineno, r["last"]))
            try:
                check_tokens(src.tokens_between(r["first"], fn.end_lineno))
                r["key"] = Canon(src, r["data"]).function(fn)
                r["undecided"] = None
            except Undecided as exc:
                r["undecided"] = str(exc)
            except (RecursionError, MemoryError) as exc:
                src.walk_error = "walk of the file failed: %s" % type(exc).__name__
    except InputError as exc:
        print("input error: %s" % exc, file=sys.stderr)
        return 2
    # A file whose walk overflowed: every function of it is undecided.
    for r in rows:
        walk_error = getattr(files[r["path"]], "walk_error", None)
        if walk_error:
            r["undecided"] = walk_error

    decided = [r for r in rows if not r["undecided"]]
    by_key, by_set = {}, {}
    for r in decided:
        by_key.setdefault(r["key"], []).append(r["id"])
        if r["set"] is not None:
            by_set.setdefault(r["set"], []).append(r["id"])
    all_by_set = {}
    for r in rows:
        if r["set"] is not None:
            all_by_set.setdefault(r["set"], []).append(r["id"])

    family = agree = disagree = 0
    lines = []
    for r in rows:
        if r["undecided"]:
            listed = [i for i in all_by_set.get(r["set"], []) if i != r["id"]] if r["set"] else []
            lines.append("undecided\t%s\t%s\t? %s" % (r["id"], ",".join(listed) or "-", r["undecided"]))
            continue
        listed = sorted(i for i in by_set.get(r["set"], []) if i != r["id"]) if r["set"] else []
        mine = sorted(i for i in by_key[r["key"]] if i != r["id"])
        same = listed == mine
        if listed or mine:
            family += 1
            if same:
                agree += 1
            else:
                disagree += 1
        lines.append("%s\t%s\t%s\t%s" % ("agree" if same else "DISAGREE", r["id"],
                                         ",".join(listed) or "-", ",".join(mine) or "-"))
    undecided = len(rows) - len(decided)
    met = disagree <= max(2, family / 100)
    if names:
        for line in lines:
            print(line)
    print("in a family %d, agree %d, disagree %d, undecided %d; bar: %s"
          % (family, agree, disagree, undecided, "MET" if met else "NOT MET"))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
