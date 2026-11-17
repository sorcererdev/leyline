#!/usr/bin/env python3
"""Usage: python3 -I modrefs.py INDEX.json TREE [--list]

Step 4 of the part-3 spike: occurrences of module symbols (descriptor ending in
`/__init__:`) in the project's own package (not `python-stdlib`), classified as
definition / inside an import statement / elsewhere, and matched to files by `match`.
Import statements are found with the standard library's `ast` (their whole line span).
"""
import ast, collections, json, os, sys

idx = json.load(open(sys.argv[1]))
tree = sys.argv[2]
LIST = '--list' in sys.argv
files = {d['relative_path'] for d in idx['documents']}

mod_def = {}  # module symbol -> defining file (definition occurrence at 0:0)
for doc in idx['documents']:
    for o in doc['occurrences']:
        if o['symbol'].endswith('/__init__:') and o['symbol_roles'] & 1:
            assert o['range'][:2] == [0, 0], (doc['relative_path'], o)
            mod_def[o['symbol']] = doc['relative_path']


def desc(sym):
    return sym.split(' ', 4)[4]


def pkg(sym):
    return sym.split(' ', 4)[2]


def module_name(sym):
    """`a.b.c`/__init__: or a/__init__:  ->  'a.b.c'"""
    d = desc(sym)[: -len('/__init__:')]
    return d[1:-1] if d.startswith('`') else d


def existing(base):
    return [f for f in (base + '.py', base + '.pyi', base + '/__init__.py', base + '/__init__.pyi') if f in files]


defined_names = {module_name(sym): f for sym, f in mod_def.items()}


def up(referring_file, level):
    d = os.path.dirname(referring_file)
    for _ in range(level - 1):
        d = os.path.dirname(d)
    return (d + '/') if d else ''


def match(sym, referring_file, imp, local):
    """The rule, in order:
    1. defined: the symbol has a definition occurrence (always at 0:0 of a file): that file.
    2. relative: the occurrence is in a relative import (`from .x import y`, level = number
       of dots): from the referring file's directory, go up (level - 1) directories, and
       take the descriptor's dotted name as a path from there (x.py, x.pyi, x/__init__.py),
       else <from-module>/<name> from there (`from .pkg import sub`).
    3. same file: the same symbol occurs in an import statement of the same file that
       rule 2 matched: that file.
    4. suffix: exactly one defined module's dotted name equals the descriptor's name or
       ends with '.' + it: that module's file ('ambiguous' if several).
    5. otherwise unmatched."""
    if sym in mod_def:
        return mod_def[sym], 'defined'
    name = module_name(sym).replace('.', '/')
    if imp is not None and isinstance(imp, ast.ImportFrom) and imp.level > 0:
        base = up(referring_file, imp.level)
        f = existing(base + name)
        if not f and imp.module:
            f = existing(base + imp.module.replace('.', '/') + '/' + name)
        if f:
            return f[0], 'relative'
    if imp is None and sym in local:
        return local[sym], 'same-file import'
    hits = [f for n, f in defined_names.items() if n == module_name(sym) or n.endswith('.' + module_name(sym))]
    if len(hits) == 1:
        return hits[0], 'suffix'
    return None, 'unmatched' if not hits else 'ambiguous'


counts = collections.Counter()
forms = collections.defaultdict(collections.Counter)
unmatched, others = [], []
stdlib = collections.Counter()
spans = collections.Counter()
for doc in idx['documents']:
    p = doc['relative_path']
    src = open(os.path.join(tree, p), encoding='utf-8').read()
    lines = src.split('\n')
    imps = [n for n in ast.walk(ast.parse(src)) if isinstance(n, (ast.Import, ast.ImportFrom))]

    def imp_at(line):
        for n in imps:
            if n.lineno - 1 <= line <= n.end_lineno - 1:
                return n
        return None

    occs = [o for o in doc['occurrences']
            if not o['symbol'].startswith('local') and o['symbol'].endswith('/__init__:')]
    local = {}
    # import statements first, so rule 3 can use what rule 2 found in this file
    occs.sort(key=lambda o: imp_at(o['range'][0]) is None)
    for o in occs:
        s = o['symbol']
        line = o['range'][0]
        imp = imp_at(line)
        if pkg(s) == 'python-stdlib':
            stdlib['import' if imp else 'elsewhere'] += 1
            continue
        kind = 'definition' if o['symbol_roles'] & 1 else ('import' if imp else 'elsewhere')
        r = o['range']
        text = lines[r[0]][r[1]:r[2]] if len(r) == 3 else '<multi-line>'
        f, how = match(s, p, imp, local)
        if how == 'relative':
            local[s] = f
        counts[(kind, how)] += 1
        if kind != 'definition':
            spans[(kind, 'one identifier' if text.isidentifier() else
                   'dotted or relative name' if text.lstrip('.').replace('.', '').isidentifier() or text.strip('.') == '' else 'other')] += 1
        if f is None:
            unmatched.append((p, r, desc(s), text, how))
        else:
            forms[f][(kind, how, desc(s))] += 1
        if kind == 'elsewhere':
            others.append((p, r, desc(s), text, f, how, lines[r[0]].strip()))

print('module-symbol occurrences in the project package, by (kind, matched by):')
for k, v in sorted(counts.items()):
    print(f'  {k}: {v}')
print(f'  total: {sum(counts.values())}')
print(f'standard-library module symbols (not the repository): {dict(stdlib)}')
print('source text under each non-definition occurrence:', dict(spans))
print(f'unmatched: {len(unmatched)}')
for u in unmatched:
    print('  UNMATCHED', u)
print(f'elsewhere (outside import statements): {len(others)}; by matched-by:',
      dict(collections.Counter(o[5] for o in others)))
print('elsewhere, by (descriptor, source text, file, matched by):')
for (d, t, f, h), v in collections.Counter((d, t, f, h) for _, _, d, t, f, h, _ in others).most_common(40):
    print(f'  {v:5d}  {d}  text={t!r}  -> {f}  [{h}]')
print('elsewhere, by referring file:', dict(collections.Counter(
    'tests' if o[0].startswith('tests') else 'not tests' for o in others)))
if LIST:
    for o in others:
        print('  ELSEWHERE', o)
print('symbol forms per module file (kind, matched by, descriptor): count')
for f in sorted(forms):
    print(' ', f)
    for k, v in sorted(forms[f].items()):
        print(f'      {k}: {v}')
