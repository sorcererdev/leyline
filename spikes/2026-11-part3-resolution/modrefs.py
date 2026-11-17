#!/usr/bin/env python3
"""Usage: python3 -I modrefs.py INDEX.json TREE [--list] [--check] [--names]

Step 4 of the part-3 spike: occurrences of module symbols (descriptor ending in
`/__init__:`) in the project's own package (not `python-stdlib`), classified as
definition / inside an import statement / elsewhere, and matched to files by `match`.
Import statements are found with the standard library's `ast` (their whole line span).

--check adds two things (see the end of the file): an independent resolution of every
module reference by Python's import rules, checked against the rule's file; and the
position-only rule (no syntax tree) for references outside import statements, checked
against both. --names prints each disagreement (use it only for the public project).
"""
import ast, collections, json, os, sys

idx = json.load(open(sys.argv[1]))
tree = sys.argv[2]
LIST = '--list' in sys.argv
CHECK = '--check' in sys.argv
NAMES = '--names' in sys.argv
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
records = []  # every non-definition module occurrence of the project package
asts = {}
for doc in idx['documents']:
    p = doc['relative_path']
    src = open(os.path.join(tree, p), encoding='utf-8').read()
    lines = src.split('\n')
    asts[p] = ast.parse(src)
    imps = [n for n in ast.walk(asts[p]) if isinstance(n, (ast.Import, ast.ImportFrom))]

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
        if kind != 'definition':
            records.append(dict(p=p, r=r, sym=s, text=text, kind=kind, imp=imp, f=f, how=how,
                                line=lines[r[0]]))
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

if not CHECK:
    sys.exit(0)

# ---------------------------------------------------------------------------------------
# Independent resolution: Python's import rules, from the import statement that binds the
# name in the referring file. The tree root is the only import root (sys.path[0]).

def mod_file(dotted, base=''):
    """dotted module name -> file, from directory `base` ('' = tree root). A package with
    no __init__ (namespace package) has no file: returns None."""
    if dotted == '':
        f = existing(base.rstrip('/')) if base else []
        return f[0] if f else None
    f = existing(base + dotted.replace('.', '/'))
    return f[0] if f else None


def from_module_file(n, p):
    if n.level:
        return mod_file(n.module or '', up(p, n.level))
    return mod_file(n.module or '')


def imported_name(n, p, name):
    """`from M import name`: the submodule M.name if it is a file, else the name in M."""
    if n.level:
        base = up(p, n.level)
        sub = mod_file(((n.module + '.') if n.module else '') + name, base)
    else:
        sub = mod_file((n.module + '.' + name) if n.module else name)
    if sub:
        return sub, 'module'
    f = from_module_file(n, p)
    return (f, 'name') if f else (None, 'outside')


def bindings(p, name):
    """Every import in file p that binds `name`, resolved."""
    out = set()
    for n in ast.walk(asts[p]):
        if isinstance(n, ast.Import):
            for a in n.names:
                if a.asname == name:
                    f = mod_file(a.name); out.add((f, 'module' if f else 'outside'))
                elif a.asname is None and a.name.split('.')[0] == name:
                    f = mod_file(name); out.add((f, 'module' if f else 'outside'))
        elif isinstance(n, ast.ImportFrom):
            for a in n.names:
                if (a.asname or a.name) == name:
                    out.add(imported_name(n, p, a.name))
    return out


def top_level_binding(f, name):
    """What module file f binds `name` to at its top level (last binding wins); walks into
    if/try/with blocks, not into functions or classes."""
    if f not in asts:
        return None
    found = None

    def visit(body):
        nonlocal found
        for st in body:
            if isinstance(st, ast.ImportFrom):
                for a in st.names:
                    if (a.asname or a.name) == name:
                        found = imported_name(st, f, a.name)
            elif isinstance(st, ast.Import):
                for a in st.names:
                    if a.asname == name or (a.asname is None and a.name.split('.')[0] == name):
                        g = mod_file(a.name if a.asname else name); found = (g, 'module' if g else 'outside')
            elif isinstance(st, (ast.Assign, ast.AnnAssign, ast.AugAssign)):
                ts = st.targets if isinstance(st, ast.Assign) else [st.target]
                if any(isinstance(t, ast.Name) and t.id == name for t in ts):
                    found = (f, 'name')
            elif isinstance(st, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                if st.name == name:
                    found = (f, 'name')
            for attr in ('body', 'orelse', 'finalbody', 'handlers'):
                if isinstance(st, (ast.If, ast.Try, ast.With, ast.ExceptHandler)) or attr == 'handlers':
                    sub = getattr(st, attr, None)
                    if sub and not isinstance(st, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                        visit(sub)
    visit(asts[f].body)
    return found


def attribute(target, name):
    """The attribute `name` of a resolved module target."""
    f, kind = target
    if f is None or kind != 'module':
        return (None, 'outside') if f is None else (None, 'attribute of a non-module')
    b = top_level_binding(f, name)
    if b:
        return b
    if os.path.basename(f).startswith('__init__.'):
        sub = mod_file(name, os.path.dirname(f) + '/')
        if sub:
            return sub, 'module'
    return None, 'no such attribute'


def utf16_to_index(line, col):
    return len(line.encode('utf-16-le')[: 2 * col].decode('utf-16-le'))


def independent(rec):
    p, r, text, line, n = rec['p'], rec['r'], rec['text'], rec['line'], rec['imp']
    if rec['kind'] == 'import':
        text = text.split()[0] if text.split() else text  # `x as y` spans: the name is x
    c0 = utf16_to_index(line, r[1])
    if rec['kind'] == 'import':
        if isinstance(n, ast.ImportFrom):
            kw = line.find(' import', n.col_offset) if r[0] == n.lineno - 1 else -1
            if kw != -1 and c0 < kw:
                f = from_module_file(n, p)
                return (f, 'module') if f else (None, 'outside')
            for a in n.names:
                if text in (a.name, a.asname):
                    return imported_name(n, p, a.name)
            return None, 'name not in statement'
        for a in n.names:
            if text == a.asname:
                f = mod_file(a.name); return (f, 'module') if f else (None, 'outside')
            if a.name == text or a.name.startswith(text + '.'):
                f = mod_file(text); return (f, 'module') if f else (None, 'outside')
        return None, 'name not in statement'
    m = re.search(r'((?:[A-Za-z_]\w*\s*\.\s*)*)$', line[:c0])
    chain = [x.strip() for x in m.group(1).split('.') if x.strip()]
    first = chain[0] if chain else text
    b = bindings(p, first)
    if not b:
        return None, 'no import binds it'
    if len(b) > 1:
        return None, 'bound to several targets'
    t = b.pop()
    for name in chain[1:] + ([text] if chain else []):
        t = attribute(t, name)
    return t


import re

STEP = {'defined': 1, 'relative': 2, 'same-file import': 3, 'suffix': 4}


def rel(a, b):
    if a == b:
        return 'agree'
    if a is None:
        return 'rule unmatched'
    if b is None:
        return 'independent finds no file'
    return 'different files'


print()
print('== syntax-aware rule against the independent resolution (by file)')
tab = collections.Counter()
dis = []
for rec in records:
    if rec['how'] not in STEP:
        continue
    ind = independent(rec)
    rec['ind'] = ind
    tab[(rec['kind'], rec['how'], rel(rec['f'], ind[0]), ind[1])] += 1
    if ind[0] != rec['f']:
        dis.append(rec)
for k, v in sorted(tab.items()):
    print(f'  {k}: {v}')
# kinds of disagreement, nameless
kinds = collections.Counter()
for rec in dis:
    kinds[(rec['kind'], rec['how'], rel(rec['f'], rec['ind'][0]), rec['ind'][1])] += 1
print('  disagreements by (where, step, relation, independent target kind):', dict(kinds))
if NAMES:
    for rec in dis:
        print('   DIS', rec['p'], rec['r'], desc(rec['sym']), repr(rec['text']), 'rule->', rec['f'],
              f"[{rec['how']}]", 'independent->', rec['ind'], '|', rec['line'].strip()[:90])


def position_only(sym, referring_file):
    """1. defined; 2. descriptor's dotted name as a path, from the referring file's
    directory up to the root, first found; 3. unique suffix; 4. unmatched."""
    if sym in mod_def:
        return mod_def[sym], 'defined'
    name = module_name(sym).replace('.', '/')
    d = os.path.dirname(referring_file)
    while True:
        f = existing((d + '/' if d else '') + name)
        if f:
            return f[0], 'walk up'
        if not d:
            break
        d = os.path.dirname(d)
    mn = module_name(sym)
    hits = [f for n, f in defined_names.items() if n == mn or n.endswith('.' + mn)]
    if len(hits) == 1:
        return hits[0], 'suffix'
    return None, 'unmatched' if not hits else 'ambiguous'


print()
print('== position-only rule, references outside import statements')
tab = collections.Counter()
pdis = []
for rec in records:
    if rec['kind'] != 'elsewhere':
        continue
    pf, ph = position_only(rec['sym'], rec['p'])
    ind = rec.get('ind') or independent(rec)
    a = 'agree' if pf == rec['f'] else 'differ'
    b = 'agree' if pf == ind[0] else 'differ'
    tab[(ph, 'vs syntax-aware: ' + a, 'vs independent: ' + b, ind[1])] += 1
    if a == 'differ' or b == 'differ':
        pdis.append((rec, pf, ph, ind))
tot = sum(tab.values())
print(f'  total outside imports: {tot}; position-only matched: '
      f'{sum(v for k, v in tab.items() if k[0] not in ("unmatched", "ambiguous"))}')
for k, v in sorted(tab.items()):
    print(f'  {k}: {v}')
if NAMES:
    for rec, pf, ph, ind in pdis:
        print('   PDIS', rec['p'], rec['r'], desc(rec['sym']), repr(rec['text']), 'position->', pf, f'[{ph}]',
              'syntax-aware->', rec['f'], f"[{rec['how']}]", 'independent->', ind, '|', rec['line'].strip()[:80])
