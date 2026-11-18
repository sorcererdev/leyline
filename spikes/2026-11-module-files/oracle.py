"""Which file Python imports for a module reference: an oracle.

    python3 -I oracle.py TREE LISTING [--names]

LISTING is tab-separated, one module reference a line:

    path  line  column  end_column  name  file

`line` counts from 1; `column` and `end_column` are UTF-8 bytes from the start of
the line, from 0, end exclusive; `file` is a path relative to TREE, or `-` for none.

For each row the oracle answers a file, `-` (no file), or `?` (not decided here),
and compares it with the row's `file`. With `--names` it prints one line a row:

    agree|DISAGREE|undecided  path:line:column  name  listing's file  oracle's answer

Without `--names` only the DISAGREE lines are printed. The last line is always

    decided D, agree A, disagree X, undecided U; bar: MET|NOT MET

the bar being X <= max(2, D / 1000). The exit status is 0 whatever the bar.

Nothing of the tree is imported or executed: files are read with `ast` and
`tokenize`; the level arithmetic is `importlib.util.resolve_name`; modules are
looked for with `importlib.machinery.FileFinder`, one directory at a time, from the
tree's root, with source suffixes only. The tree's root is the one place absolute
names are looked for.
"""

import ast
import io
import os
import sys
import tokenize
from importlib.machinery import SOURCE_SUFFIXES, FileFinder, SourceFileLoader
from importlib.util import resolve_name

NO_FILE = "-"
UNDECIDED = "?"


# --------------------------------------------------------------------------
# Reading a source file: its syntax tree and its tokens, positioned in bytes
# --------------------------------------------------------------------------


class Token:
    """A NAME or OP token, its positions as (line, UTF-8 byte column)."""

    def __init__(self, kind, text, start, end):
        self.kind = kind
        self.text = text
        self.start = start
        self.end = end


class Source:
    """One file of the tree, parsed; `ok` is False if it cannot be read or parsed."""

    def __init__(self, path):
        self.ok = False
        try:
            with open(path, "rb") as handle:
                raw = handle.read()
            encoding, _ = tokenize.detect_encoding(io.BytesIO(raw).readline)
            text = raw.decode(encoding)
            self.module = ast.parse(text)
        except (OSError, SyntaxError, UnicodeDecodeError, ValueError):
            return
        self.lines = text.split("\n")
        self.tokens = self._tokens(text)
        self.ok = True

    def byte_column(self, line, char_column):
        return len(self.lines[line - 1][:char_column].encode("utf-8"))

    def line_bytes(self, line):
        return self.lines[line - 1].encode("utf-8")

    def _tokens(self, text):
        tokens = []
        for tok in tokenize.generate_tokens(io.StringIO(text).readline):
            if tok.type in (tokenize.NAME, tokenize.OP):
                (sl, sc), (el, ec) = tok.start, tok.end
                tokens.append(
                    Token(
                        tok.type,
                        tok.string,
                        (sl, self.byte_column(sl, sc)),
                        (el, self.byte_column(el, ec)),
                    )
                )
        return tokens

    def tokens_between(self, start, end):
        """The NAME and OP tokens lying within [start, end)."""
        return [t for t in self.tokens if start <= t.start and t.end <= end]

    def token_before(self, position):
        """The last NAME or OP token that ends at or before `position`."""
        before = None
        for t in self.tokens:
            if t.end <= position:
                before = t
            else:
                break
        return before

    def import_statements(self):
        """Every `import` and `from ... import` statement, anywhere in the file."""
        return [
            node
            for node in ast.walk(self.module)
            if isinstance(node, (ast.Import, ast.ImportFrom))
        ]


def start_of(node):
    return (node.lineno, node.col_offset)


def end_of(node):
    return (node.end_lineno, node.end_col_offset)


# --------------------------------------------------------------------------
# The file of a module: rule 2
# --------------------------------------------------------------------------


class Tree:
    def __init__(self, root):
        self.root = os.path.abspath(root)
        self._sources = {}
        self._finders = {}

    def source(self, rel):
        if rel not in self._sources:
            self._sources[rel] = Source(os.path.join(self.root, rel))
        return self._sources[rel]

    def package_of(self, rel):
        """The importing file's package, its name made from the directories."""
        parts = rel.split("/")
        # A package's `__init__` is in its own package; any other file is in
        # the package of its directory. Either way: the directories.
        return ".".join(parts[:-1])

    def file_of(self, importer, level, dotted):
        """The file of the module at `level` with dotted path `dotted`, imported
        from the file `importer`: a path relative to the root, or NO_FILE."""
        try:
            name = resolve_name("." * level + dotted, self.package_of(importer))
        except ImportError:
            return NO_FILE  # a level above the tree's root
        if not name:
            return NO_FILE
        found = self._find(name.split("."))
        if found is None:
            return NO_FILE
        return os.path.relpath(found, self.root).replace(os.sep, "/")

    def _finder(self, directory):
        if directory not in self._finders:
            self._finders[directory] = FileFinder(
                directory, (SourceFileLoader, SOURCE_SUFFIXES)
            )
        return self._finders[directory]

    def _find(self, components):
        """Component by component from the root, one directory at a time."""
        directory = self.root
        for index, component in enumerate(components):
            last = index == len(components) - 1
            spec = self._finder(directory).find_spec(component)
            if last:
                if spec is not None and spec.has_location:
                    return spec.origin  # a module, or a package's `__init__.py`
                # Nothing found, or a namespace package (a directory with no
                # `__init__`), which has no file: only a stub can give one.
                return self._stub(directory, component)
            if spec is None:
                return None
            if spec.submodule_search_locations is None:
                return None  # a plain module has no sub-modules
            directory = spec.submodule_search_locations[0]
        return None

    def _stub(self, directory, component):
        """Where the finder finds nothing: `<name>/__init__.pyi`, then `<name>.pyi`."""
        package = os.path.join(directory, component)
        if exact_entry(directory, component) and exact_entry(package, "__init__.pyi"):
            return os.path.join(package, "__init__.pyi")
        if exact_entry(directory, component + ".pyi"):
            return os.path.join(directory, component + ".pyi")
        return None

    # ----------------------------------------------------------------------
    # What a module's top level binds
    # ----------------------------------------------------------------------

    def binds(self, rel, name):
        """Whether the top level of the file `rel` binds `name`: True, False, or
        None when that cannot be told from the parser alone."""
        if rel == NO_FILE:
            return False
        source = self.source(rel)
        if not source.ok:
            return None
        names, open_ended = top_level_bindings(source.module)
        if name in names:
            return True
        return None if open_ended else False


def exact_entry(directory, entry):
    """`entry` exists in `directory` with that exact case (the file system may
    ignore case; Python's finder does not)."""
    try:
        return entry in os.listdir(directory)
    except OSError:
        return False


def top_level_bindings(module):
    """The names the module's top level binds, read with `ast`: assignment, `def`,
    `class`, `import`, `for` and `with` targets, and the other binding targets
    (`except ... as`, `:=`, `match` captures, `type`, `global` in a function).
    Statements nested in `if`, `try`, loops and `with` count; bodies of functions
    and classes do not. Also says whether the module may bind names that cannot
    be listed (`from x import *`, a module `__getattr__`)."""
    names = set()
    open_ended = False

    def visit(node):
        nonlocal open_ended
        for child in ast.iter_child_nodes(node):
            if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                names.add(child.name)
                if child.name == "__getattr__" and not isinstance(child, ast.ClassDef):
                    open_ended = True
                continue  # its body is another scope
            if isinstance(child, ast.Lambda):
                continue
            if isinstance(child, ast.Import):
                for alias in child.names:
                    names.add(alias.asname or alias.name.split(".")[0])
            elif isinstance(child, ast.ImportFrom):
                for alias in child.names:
                    if alias.name == "*":
                        open_ended = True
                    else:
                        names.add(alias.asname or alias.name)
            elif isinstance(child, ast.Name) and isinstance(child.ctx, ast.Store):
                names.add(child.id)
            elif isinstance(child, ast.ExceptHandler) and child.name:
                names.add(child.name)
            elif isinstance(child, (ast.MatchAs, ast.MatchStar)) and child.name:
                names.add(child.name)
            elif isinstance(child, ast.MatchMapping) and child.rest:
                names.add(child.rest)
            visit(child)

    visit(module)
    # A function may assign a module global through `global`.
    for node in ast.walk(module):
        if isinstance(node, ast.Global):
            names.update(node.names)
    return names, open_ended


# --------------------------------------------------------------------------
# The answer for a row inside an import statement: rules 3 and 4
# --------------------------------------------------------------------------


def from_import_module_part(source, statement):
    """The span of `<L><M>` in `from <L><M> import ...`: from the first token after
    `from` to the last before `import`."""
    tokens = source.tokens_between(start_of(statement), end_of(statement))
    # tokens[0] is `from`; the module part runs to the `import` keyword.
    part = []
    for t in tokens[1:]:
        if t.kind == tokenize.NAME and t.text == "import":
            break
        part.append(t)
    return part[0].start, part[-1].end


def imported_name_answer(tree, importer, statement, alias):
    """`from <L><M> import a`, at `a`: the sub-module `M.a` if its file exists and
    `M`'s top level binds no `a`; the module `M` if only the binding exists; else
    not decided."""
    if alias.name == "*":
        return UNDECIDED
    level, module = statement.level, statement.module or ""
    module_file = tree.file_of(importer, level, module)
    dotted = module + "." + alias.name if module else alias.name
    sub_file = tree.file_of(importer, level, dotted)
    sub_exists = sub_file != NO_FILE
    binding = tree.binds(module_file, alias.name)
    if sub_exists and binding is False:
        return sub_file
    if not sub_exists and binding is True:
        return module_file
    return UNDECIDED  # both, neither, or a binding that cannot be read


def path_components(source, alias):
    """The NAME tokens of the dotted path of `import a.b.c [as d]`."""
    tokens = source.tokens_between(start_of(alias), end_of(alias))
    components = []
    for t in tokens:
        if t.kind == tokenize.NAME and t.text == "as":
            break
        if t.kind == tokenize.NAME:
            components.append(t)
    return components


def answer_inside(tree, importer, source, statement, start, end):
    """The answer for a row lying inside an import statement."""
    if isinstance(statement, ast.ImportFrom):
        part_start, part_end = from_import_module_part(source, statement)
        if part_start <= start and end == part_end:
            # On the module part (all of it, or ending where it ends).
            return tree.file_of(importer, statement.level, statement.module or "")
        for alias in statement.names:
            name_end = (alias.lineno, alias.col_offset + len(alias.name.encode("utf-8")))
            if start == start_of(alias) and end in (name_end, end_of(alias)):
                return imported_name_answer(tree, importer, statement, alias)
        return UNDECIDED

    for alias in statement.names:  # import a.b.c [as d]
        components = path_components(source, alias)
        if (start, end) == (start_of(alias), end_of(alias)):
            return tree.file_of(importer, 0, alias.name)  # the whole clause
        if components and start == components[0].start:
            for count, component in enumerate(components, 1):
                if end == component.end:
                    # The leading names the row covers (all of them: the path).
                    dotted = ".".join(c.text for c in components[:count])
                    return tree.file_of(importer, 0, dotted)
    return UNDECIDED


# --------------------------------------------------------------------------
# The answer for a row outside import statements: rule 5
# --------------------------------------------------------------------------


def bindings_by_import(tree, importer, source):
    """name -> the answers of every import statement clause binding it."""
    bound = {}
    for statement in source.import_statements():
        for alias in statement.names:
            if isinstance(statement, ast.Import):
                if alias.asname:
                    name, answer = alias.asname, tree.file_of(importer, 0, alias.name)
                else:
                    first = alias.name.split(".")[0]
                    name, answer = first, tree.file_of(importer, 0, first)
            else:
                if alias.name == "*":
                    continue
                name = alias.asname or alias.name
                answer = imported_name_answer(tree, importer, statement, alias)
            bound.setdefault(name, []).append(answer)
    return bound


def answer_outside(tree, importer, source, line, column, end_column):
    text = source.line_bytes(line)[column:end_column].decode("utf-8", "replace")
    if not text.isidentifier():
        return UNDECIDED
    before = source.token_before((line, column))
    if before is not None and before.kind == tokenize.OP and before.text == ".":
        return UNDECIDED  # a name that follows the separator
    answers = bindings_by_import(tree, importer, source).get(text)
    if not answers:
        return UNDECIDED  # no import statement binds it
    if len(set(answers)) == 1:
        return answers[0]
    return UNDECIDED  # several statements, not all the same file


# --------------------------------------------------------------------------
# A row
# --------------------------------------------------------------------------


def answer(tree, path, line, column, end_column):
    source = tree.source(path)
    if not source.ok:
        return UNDECIDED
    start, end = (line, column), (line, end_column)
    for statement in source.import_statements():
        if start_of(statement) <= start and end <= end_of(statement):
            return answer_inside(tree, path, source, statement, start, end)
    return answer_outside(tree, path, source, line, column, end_column)


def read_listing(path):
    rows = []
    with open(path, encoding="utf-8") as handle:
        for raw in handle:
            raw = raw.rstrip("\n")
            if not raw.strip() or raw.startswith("#"):
                continue
            fields = raw.split("\t")
            if len(fields) != 6:
                raise SystemExit(f"oracle: not six fields: {raw!r}")
            rel, line, column, end_column, name, file = fields
            rows.append((rel, int(line), int(column), int(end_column), name, file))
    return rows


def main(argv):
    args = [a for a in argv if a != "--names"]
    names = "--names" in argv
    if len(args) != 2:
        print(__doc__.strip().splitlines()[2].strip(), file=sys.stderr)
        return 2
    tree = Tree(args[0])
    agree = disagree = undecided = 0
    for rel, line, column, end_column, name, file in read_listing(args[1]):
        given = answer(tree, rel, line, column, end_column)
        if given == UNDECIDED:
            verdict = "undecided"
            undecided += 1
        elif given == file:
            verdict = "agree"
            agree += 1
        else:
            verdict = "DISAGREE"
            disagree += 1
        if names or verdict == "DISAGREE":
            print(f"{verdict}\t{rel}:{line}:{column}\t{name}\t{file}\t{given}")
    decided = agree + disagree
    bar = "MET" if disagree <= max(2, decided / 1000) else "NOT MET"
    print(
        f"decided {decided}, agree {agree}, disagree {disagree}, "
        f"undecided {undecided}; bar: {bar}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
