"""Which file Python imports for a module reference: an oracle.

    python3 -I oracle.py TREE LISTING [--names]

LISTING is tab-separated, one module reference a line:

    path  line  column  end_column  name  file

`line` counts from 1; `column` and `end_column` are bytes of the file's raw line
(a byte-order mark counts on line 1), from 0, end exclusive; `file` is a path
relative to TREE, or `-` for none.

For each row the oracle answers a file, `-` (no file), or `?` (not decided here),
and compares it with the row's `file`. A row whose path the tree does not have
(or that is absolute, or leaves the tree) counts as DISAGREE, answered
`!no such file`. With `--names` it prints one line a row:

    agree|DISAGREE|undecided  path:line:column  name  listing's file  oracle's answer

Without `--names` only the DISAGREE lines are printed. The last line is always

    decided D, agree A, disagree X, undecided U; bar: MET|NOT MET

the bar being X <= max(2, D / 1000). The exit status is 0 whatever the bar.

Nothing of the tree is imported or executed: files are read with `ast` and
`tokenize`; the level arithmetic is `importlib.util.resolve_name`; modules are
looked for with `importlib.machinery.FileFinder`, one directory at a time, with
source suffixes only. A file's base directory is the nearest directory at or above
its own that is not a package (holds no `__init__.py`, or failing a source no
`__init__.pyi`); package names are made from the directories below it. A relative
name is looked for from the base directory; an absolute one from the base
directory, then from the tree's root. Where Python's machinery alone does not
settle the answer, the oracle declines (`?`).
"""

import ast
import io
import keyword
import os
import sys
import tokenize
from importlib.machinery import (
    EXTENSION_SUFFIXES,
    SOURCE_SUFFIXES,
    FileFinder,
    SourceFileLoader,
)
from importlib.util import resolve_name

NO_FILE = "-"
UNDECIDED = "?"
NO_SUCH_FILE = "!no such file"
BOM = b"\xef\xbb\xbf"

FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)
COMPREHENSIONS = (ast.ListComp, ast.SetComp, ast.GeneratorExp, ast.DictComp)


def is_name(text):
    """A name an import statement can spell: an identifier, not a keyword."""
    return text.isidentifier() and not keyword.iskeyword(text)


# --------------------------------------------------------------------------
# Reading a source file: its syntax tree, its tokens, and its scopes
# --------------------------------------------------------------------------


class Token:
    """A NAME or OP token, its positions as (line, UTF-8 byte column) as `ast`
    counts them (after any byte-order mark)."""

    def __init__(self, kind, text, start, end):
        self.kind = kind
        self.text = text
        self.start = start
        self.end = end


class Source:
    """One file of the tree, parsed; `ok` is False if it cannot be read or parsed,
    or if its raw bytes and `ast`'s columns could disagree (an encoding other than
    UTF-8, or a lone carriage return, which `ast` counts as a line end)."""

    def __init__(self, path):
        self.ok = False
        try:
            with open(path, "rb") as handle:
                raw = handle.read()
            encoding, _ = tokenize.detect_encoding(io.BytesIO(raw).readline)
            if encoding not in ("utf-8", "utf-8-sig"):
                return
            if b"\r" in raw.replace(b"\r\n", b""):
                return
            self.bom = raw.startswith(BOM)
            text = raw[len(BOM) if self.bom else 0 :].decode("utf-8")
            self.module = ast.parse(text)
        except (OSError, SyntaxError, UnicodeDecodeError, ValueError):
            return
        self.lines = text.split("\n")
        self.tokens = self._tokens(text)
        self.scan = Scan(self.module)
        self.ok = True

    def to_ast(self, line, column):
        """A raw-byte position as `ast` counts it (the mark is not counted)."""
        if self.bom and line == 1:
            return (line, column - len(BOM))
        return (line, column)

    def byte_column(self, line, char_column):
        return len(self.lines[line - 1][:char_column].encode("utf-8"))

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

    def top_level(self):
        if not hasattr(self, "_top_level"):
            self._top_level = TopLevel(self.module)
        return self._top_level

    def tokens_between(self, start, end):
        """The NAME and OP tokens lying within [start, end)."""
        return [t for t in self.tokens if start <= t.start and t.end <= end]


def start_of(node):
    return (node.lineno, node.col_offset)


def end_of(node):
    return (node.end_lineno, node.end_col_offset)


class Scan:
    """One walk of a file, keeping what rule 5 needs:

    - `imports`: every import statement, with its scope chain;
    - `loads`: every `ast.Name` in load position, by its exact span, with its
      scope chain;
    - `bound`: every name with a binding that is not an import (assignment,
      augmented and annotated targets, arguments, `def` and `class` names,
      `for`/`with`/`except`/comprehension/`match`/walrus targets, `global`,
      `nonlocal`, `del`, type parameters);
    - `star`: whether the file has a star import.

    A scope chain is the tuple of functions, lambdas, classes and comprehensions
    around a node. Decorators, defaults, annotations and class bases are walked
    in the enclosing scope, as Python evaluates them there; so is a
    comprehension's first iterable."""

    def __init__(self, module):
        self.imports = []
        self.loads = {}
        self.bound = set()
        self.star = False
        self.visit_all(module.body, ())

    def visit(self, node, chain):
        if isinstance(node, (*FUNCTIONS, ast.Lambda)):
            self.visit_function(node, chain)
        elif isinstance(node, ast.ClassDef):
            self.bound.add(node.name)
            self.visit_type_params(node)
            self.visit_all(node.decorator_list + node.bases + node.keywords, chain)
            self.visit_all(node.body, chain + (node,))
        elif isinstance(node, COMPREHENSIONS):
            first, inner = node.generators[0], chain + (node,)
            self.visit(first.iter, chain)
            self.visit(first.target, inner)
            self.visit_all(first.ifs, inner)
            self.visit_all(node.generators[1:], inner)
            for part in ("elt", "key", "value"):
                if hasattr(node, part):
                    self.visit(getattr(node, part), inner)
        else:
            self.note(node, chain)
            self.visit_all(ast.iter_child_nodes(node), chain)

    def visit_all(self, nodes, chain):
        for node in nodes:
            self.visit(node, chain)

    def visit_function(self, node, chain):
        args = node.args
        every = args.posonlyargs + args.args + args.kwonlyargs
        every += [a for a in (args.vararg, args.kwarg) if a]
        self.bound.update(a.arg for a in every)
        outer = list(args.defaults) + [d for d in args.kw_defaults if d]
        if not isinstance(node, ast.Lambda):
            self.bound.add(node.name)
            self.visit_type_params(node)
            outer += node.decorator_list
            outer += [a.annotation for a in every if a.annotation]
            outer += [node.returns] if node.returns else []
        self.visit_all(outer, chain)
        body = node.body if isinstance(node.body, list) else [node.body]
        self.visit_all(body, chain + (node,))

    def visit_type_params(self, node):
        for param in getattr(node, "type_params", []):
            self.bound.add(param.name)

    def note(self, node, chain):
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            self.imports.append((node, chain))
            if any(alias.name == "*" for alias in node.names):
                self.star = True
        elif isinstance(node, ast.Name):
            if isinstance(node.ctx, ast.Load):
                self.loads[(start_of(node), end_of(node))] = (node, chain)
            else:
                self.bound.add(node.id)  # a store or a `del`
        elif isinstance(node, (ast.Global, ast.Nonlocal)):
            self.bound.update(node.names)
        elif isinstance(node, (ast.ExceptHandler, ast.MatchAs, ast.MatchStar)):
            if node.name:
                self.bound.add(node.name)
        elif isinstance(node, ast.MatchMapping) and node.rest:
            self.bound.add(node.rest)


def encloses(binding_chain, row_chain):
    """Whether a binding made in `binding_chain` is visible at a row in
    `row_chain`: the binding's scope encloses the row's, and a class's names are
    seen only in the class body itself."""
    if row_chain[: len(binding_chain)] != binding_chain:
        return False
    if binding_chain and isinstance(binding_chain[-1], ast.ClassDef):
        return row_chain == binding_chain
    return True


# --------------------------------------------------------------------------
# The file of a module: rule 2
# --------------------------------------------------------------------------


class Tree:
    def __init__(self, root):
        self.root = os.path.abspath(root)
        self._sources = {}
        self._finders = {}

    def has_file(self, rel):
        """The listing's path names a file of the tree (exact case, inside it)."""
        if not rel or os.path.isabs(rel):
            return False
        parts = rel.split("/")
        if any(part in ("", ".", "..") for part in parts):
            return False
        directory = self.root
        for part in parts:
            if not exact_entry(directory, part):
                return False
            directory = os.path.join(directory, part)
        return os.path.isfile(directory)

    def source(self, rel):
        if rel not in self._sources:
            self._sources[rel] = Source(os.path.join(self.root, rel))
        return self._sources[rel]

    def is_package(self, directory):
        """A directory holding `__init__.py` (or, failing a source, `__init__.pyi`)."""
        return exact_entry(directory, "__init__.py") or exact_entry(
            directory, "__init__.pyi"
        )

    def base_and_package(self, rel):
        """The importing file's base directory, the nearest directory at or above
        its own that is not a package (at most the root), and its package, the
        name made from the directories between the base and the file (a
        package's `__init__` is in its own package; any other file is in the
        package of its directory: either way, the directories)."""
        directories = rel.split("/")[:-1]
        cut = len(directories)
        while cut > 0 and self.is_package(os.path.join(self.root, *directories[:cut])):
            cut -= 1
        base = os.path.join(self.root, *directories[:cut])
        return base, ".".join(directories[cut:])

    def file_of(self, importer, level, dotted):
        """The file of the module at `level` with dotted path `dotted`, imported
        from the file `importer`: a path relative to the root, NO_FILE, or
        UNDECIDED. A relative name is looked for from the importing file's base
        directory; an absolute one from the base directory, then the root."""
        base, package = self.base_and_package(importer)
        if level and package and not all(map(is_name, package.split("."))):
            return UNDECIDED  # the importing file's package is not importable
        try:
            name = resolve_name("." * level + dotted, package)
        except ImportError:
            return NO_FILE  # a level above the base directory's top-level package
        if not name:
            return NO_FILE
        components = name.split(".")
        if not all(map(is_name, components)):
            return UNDECIDED
        first = components[0]
        if level:
            starts = [base]
        else:
            starts = [d for d in dict.fromkeys([base, self.root]) if not self.is_package(d)]
        if level == 0 and first in sys.stdlib_module_names:
            # Only an absolute name can reach the interpreter's own module (built
            # in, frozen); a relative one is settled by the package's directory.
            for start in starts:
                if self._finder(start).find_spec(first) is not None:
                    return UNDECIDED
                if self._stub(start, first) is not None:
                    return UNDECIDED
        start = self._start(starts, first)
        if start is None or start == UNDECIDED:
            return NO_FILE if start is None else UNDECIDED
        found = self._find(components, start)
        if found is None or found == UNDECIDED:
            return NO_FILE if found is None else UNDECIDED
        return os.path.relpath(found, self.root).replace(os.sep, "/")

    def _start(self, starts, first):
        """The directory, of `starts` in order, the first part is looked for from:
        the first where it is a module or a regular package (Python prefers one in
        a later path entry to a namespace portion in an earlier one); else the one
        place where it is a namespace package or a stub (two such: not decided);
        else the first, where nothing will be found."""
        regular, anything = [], []
        for start in starts:
            if compiled_beside(start, first):
                return UNDECIDED
            spec = self._finder(start).find_spec(first)
            if spec is not None and spec.has_location:
                regular.append(start)
            if spec is not None or self._stub(start, first) is not None:
                anything.append(start)
        if regular:
            return regular[0]
        if len(anything) > 1:
            return UNDECIDED
        if anything:
            return anything[0]
        return starts[0] if starts else None

    def _finder(self, directory):
        if directory not in self._finders:
            self._finders[directory] = FileFinder(
                directory, (SourceFileLoader, SOURCE_SUFFIXES)
            )
        return self._finders[directory]

    def _find(self, components, directory):
        """Component by component from `directory`, one directory at a time: a
        path, None for no file, or UNDECIDED."""
        for index, component in enumerate(components):
            last = index == len(components) - 1
            if compiled_beside(directory, component):
                return UNDECIDED  # Python's own finder would weigh the compiled file
            spec = self._finder(directory).find_spec(component)
            if spec is None:
                # Nothing at all: only a stub can give a file.
                return self._stub(directory, component) if last else None
            if last:
                if spec.has_location:
                    return spec.origin  # a module, or a package's `__init__.py`
                # A namespace package (a directory with no `__init__`): no file,
                # unless a stub describes it, which Python does not settle.
                if self._stub(directory, component) is not None:
                    return UNDECIDED
                return None
            if spec.submodule_search_locations is None:
                return None  # a plain module has no sub-modules
            directory = spec.submodule_search_locations[0]
        return None

    def _stub(self, directory, component):
        """`<name>/__init__.pyi`, then `<name>.pyi`."""
        package = os.path.join(directory, component)
        if exact_entry(directory, component) and exact_entry(package, "__init__.pyi"):
            return os.path.join(package, "__init__.pyi")
        if exact_entry(directory, component + ".pyi"):
            return os.path.join(directory, component + ".pyi")
        return None


def exact_entry(directory, entry):
    """`entry` exists in `directory` with that exact case (the file system may
    ignore case; Python's finder does not)."""
    try:
        return entry in os.listdir(directory)
    except OSError:
        return False


def compiled_beside(directory, component):
    """A compiled module or package for `component` in `directory` (an extension
    of any of EXTENSION_SUFFIXES, or a `.pyc` with no source), which Python's own
    finder would consider and this one does not."""
    try:
        entries = set(os.listdir(directory))
    except OSError:
        return False
    if any(component + suffix in entries for suffix in EXTENSION_SUFFIXES):
        return True
    if component + ".pyc" in entries and component + ".py" not in entries:
        return True
    package = os.path.join(directory, component)
    if component in entries and os.path.isdir(package):
        inside = set(os.listdir(package))
        if any("__init__" + suffix in inside for suffix in EXTENSION_SUFFIXES):
            return True
        if "__init__.pyc" in inside and "__init__.py" not in inside:
            return True
    return False


class TopLevel:
    """How a module's top level binds names, read with `ast`.

    - `names`: name -> its bindings, each an import clause `(statement, alias)`
      or None for any other binding (assignment, `def`, `class`, `for` and `with`
      targets, `except ... as`, `:=`, `match` captures, `global` in a function);
    - `stars`: the star imports;
    - `getattr`: whether the module defines `__getattr__`.

    Statements nested in `if`, `try`, loops and `with` count; bodies of functions
    and classes do not."""

    def __init__(self, module):
        self.names = {}
        self.stars = []
        self.getattr = False
        self.visit(module)
        for node in ast.walk(module):  # a function may assign a global
            if isinstance(node, ast.Global):
                for name in node.names:
                    self.add(name, None)

    def add(self, name, clause):
        self.names.setdefault(name, []).append(clause)

    def visit(self, node):
        for child in ast.iter_child_nodes(node):
            if isinstance(child, (*FUNCTIONS, ast.ClassDef)):
                self.add(child.name, None)
                if child.name == "__getattr__" and isinstance(child, FUNCTIONS):
                    self.getattr = True
                continue  # its body is another scope
            if isinstance(child, ast.Lambda):
                continue
            if isinstance(child, (ast.Import, ast.ImportFrom)):
                for alias in child.names:
                    if alias.name == "*":
                        self.stars.append(child)
                    elif isinstance(child, ast.Import):
                        self.add(alias.asname or alias.name.split(".")[0], (child, alias))
                    else:
                        self.add(alias.asname or alias.name, (child, alias))
            elif isinstance(child, ast.Name) and isinstance(child.ctx, ast.Store):
                self.add(child.id, None)
            elif isinstance(child, (ast.ExceptHandler, ast.MatchAs, ast.MatchStar)):
                if child.name:
                    self.add(child.name, None)
            elif isinstance(child, ast.MatchMapping) and child.rest:
                self.add(child.rest, None)
            self.visit(child)


# --------------------------------------------------------------------------
# The answer for a row inside an import statement: rules 3 and 4
# --------------------------------------------------------------------------


def from_import_module_part(source, statement):
    """The tokens of `<L><M>` in `from <L><M> import ...`."""
    tokens = source.tokens_between(start_of(statement), end_of(statement))
    part = []
    for t in tokens[1:]:  # tokens[0] is `from`
        if t.kind == tokenize.NAME and t.text == "import":
            break
        part.append(t)
    return part


MAX_FOLLOW = 8


def imported_name_answer(tree, importer, statement, alias, trail=()):
    """`from <L><M> import a`, at `a`, by how the top level of `M`'s file binds `a`:

    - no binding: the sub-module `M.a` if its file exists, else not decided;
    - only bindings that are not imports: the module `M` (a name of it) if no
      sub-module file `M.a` exists, else not decided;
    - import clauses only: follow them, as if the row were on each in `M`'s file
      (a package's `from . import a` thus gives its sub-module); they must all
      give one answer; a cycle, or more than MAX_FOLLOW steps: not decided; and
      if a sub-module file `M.a` exists, the answer must be that file, else not
      decided (loading the sub-module rebinds the package's `a`);
    - imports and other bindings: not decided;
    - a star import or a module `__getattr__`: not decided, unless exactly one
      import clause and nothing else binds `a`, after every star import.

    `trail` is the clauses followed so far."""
    if alias.name == "*" or len(trail) >= MAX_FOLLOW:
        return UNDECIDED
    here = (importer, start_of(alias))
    if here in trail:
        return UNDECIDED  # a cycle
    trail += (here,)
    level, module = statement.level, statement.module or ""
    module_file = tree.file_of(importer, level, module)
    dotted = module + "." + alias.name if module else alias.name
    sub_file = tree.file_of(importer, level, dotted)
    if UNDECIDED in (module_file, sub_file):
        return UNDECIDED
    sub_exists = sub_file != NO_FILE
    if module_file == NO_FILE:  # a namespace package binds nothing
        return sub_file if sub_exists else UNDECIDED
    source = tree.source(module_file)
    if not source.ok:
        return UNDECIDED
    top = source.top_level()
    # In a package's own `from . import a`, the clause itself is not yet a
    # binding of `a` when it runs.
    bindings = [
        b
        for b in top.names.get(alias.name, [])
        if not (module_file == importer and b is not None and b[1] is alias)
    ]
    clauses = [b for b in bindings if b is not None]
    others = len(bindings) - len(clauses)
    if top.stars or top.getattr:
        last_star = max((start_of(s) for s in top.stars), default=(0, 0))
        if not (len(clauses) == 1 and not others and start_of(clauses[0][0]) > last_star):
            return UNDECIDED
    if not bindings:
        return sub_file if sub_exists else UNDECIDED
    if clauses and others:
        return UNDECIDED
    if others:
        return UNDECIDED if sub_exists else module_file
    answers = {
        clause_binding(tree, module_file, clause, a, trail)[1] for clause, a in clauses
    }
    if len(answers) != 1:
        return UNDECIDED
    followed = answers.pop()
    if sub_exists and followed != sub_file:
        # Once the sub-module `M.a` has been loaded, by whatever ran before, the
        # package's attribute `a` is that sub-module: what ran decides.
        return UNDECIDED
    return followed


def path_components(source, alias):
    """The NAME tokens of the dotted path of `import a.b.c [as d]`."""
    components = []
    for t in source.tokens_between(start_of(alias), end_of(alias)):
        if t.kind == tokenize.NAME and t.text == "as":
            break
        if t.kind == tokenize.NAME:
            components.append(t)
    return components


def answer_inside(tree, importer, source, statement, start, end):
    """The answer for a row lying inside an import statement. A row must start
    and end on the tokens' boundaries; anything else is not decided."""
    if isinstance(statement, ast.ImportFrom):
        part = from_import_module_part(source, statement)
        names = [t for t in part if t.kind == tokenize.NAME]
        starts = {part[0].start} | {t.start for t in names}
        if start in starts and end == part[-1].end:
            # On the module part: all of it, or from one of its names to its end.
            return tree.file_of(importer, statement.level, statement.module or "")
        for alias in statement.names:
            name_end = (alias.lineno, alias.col_offset + len(alias.name.encode("utf-8")))
            if start == start_of(alias) and end in (name_end, end_of(alias)):
                return imported_name_answer(tree, importer, statement, alias)
        return UNDECIDED

    for alias in statement.names:  # import a.b.c [as d]
        if (start, end) == (start_of(alias), end_of(alias)):
            return tree.file_of(importer, 0, alias.name)  # the whole clause
        components = path_components(source, alias)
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


def clause_binding(tree, importer, statement, alias, trail=()):
    """The name an import clause binds, and its answer."""
    if isinstance(statement, ast.Import):
        if alias.asname:
            return alias.asname, tree.file_of(importer, 0, alias.name)
        first = alias.name.split(".")[0]
        return first, tree.file_of(importer, 0, first)
    name = alias.asname or alias.name
    return name, imported_name_answer(tree, importer, statement, alias, trail)


def answer_outside(tree, importer, source, start, end):
    """Only a row that is exactly an `ast.Name` in load position is answered, and
    only when import statements alone bind that name in the file. Among the
    scopes enclosing the row that import it, the innermost decides (a class
    body's imports enclose only rows in that body); its imports must give one
    file."""
    scan = source.scan
    found = scan.loads.get((start, end))
    if found is None:
        return UNDECIDED  # not a name read here (a keyword, text, part of a name)
    node, row_chain = found
    if node.id in scan.bound or scan.star:
        return UNDECIDED  # another binding, or a star import, may give it
    by_scope = {}  # the scope chain of each import the row sees -> its answers
    for statement, chain in scan.imports:
        if not encloses(chain, row_chain):
            continue  # an import the row cannot see is ignored
        for alias in statement.names:
            if alias.name == "*":
                continue
            name, given = clause_binding(tree, importer, statement, alias)
            if name == node.id:
                by_scope.setdefault(chain, []).append(given)
    if not by_scope:
        return UNDECIDED  # no import the row sees
    # The innermost scope that imports the name decides: a name a function
    # binds is local to the whole function.
    answers = set(by_scope[max(by_scope, key=len)])
    if len(answers) == 1:
        return answers.pop()
    return UNDECIDED  # several imports in that scope, giving different files


# --------------------------------------------------------------------------
# A row
# --------------------------------------------------------------------------


def answer(tree, path, line, column, end_column):
    if not tree.has_file(path):
        return NO_SUCH_FILE
    source = tree.source(path)
    if not source.ok:
        return UNDECIDED
    start, end = source.to_ast(line, column), source.to_ast(line, end_column)
    if start[1] < 0:
        return UNDECIDED  # on the byte-order mark
    for statement, _ in source.scan.imports:
        if start_of(statement) <= start and end <= end_of(statement):
            return answer_inside(tree, path, source, statement, start, end)
    return answer_outside(tree, path, source, start, end)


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
