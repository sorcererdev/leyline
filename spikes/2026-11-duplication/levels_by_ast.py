# Estimate, from Python's own ast (never executes the tree), how many functions are
# copies at four levels: exact, names abstracted, names+literals abstracted, and
# "most statements shared". Read-only.
import ast, sys, os, hashlib, collections, subprocess
root = sys.argv[1]; MINNODES = int(sys.argv[2]); SHOW = int(sys.argv[3]) if len(sys.argv) > 3 else 0
files = subprocess.run(['git', '-C', root, 'ls-files', '*.py'], capture_output=True, text=True).stdout.split('\n')
def is_test(p):
    parts = p.split('/'); b = parts[-1]
    return any(x in ('tests', 'test', 'testing') for x in parts[:-1]) or b.startswith('test_') or b.endswith('_test.py') or b in ('tests.py', 'conftest.py')
def strip_doc(body):
    if body and isinstance(body[0], ast.Expr) and isinstance(getattr(body[0], 'value', None), ast.Constant) and isinstance(body[0].value.value, str):
        return body[1:] or [ast.Pass()]
    return body
def fp(node, names, lits):
    """A canonical string of the node. names: dict for positional renaming or None. lits: abstract constants."""
    out = []
    def name(s):
        if names is None: return s
        if s not in names: names[s] = f"${len(names)+1}"
        return names[s]
    def go(n):
        if isinstance(n, ast.AST):
            out.append(type(n).__name__); out.append('(')
            for f, v in ast.iter_fields(n):
                if f in ('ctx', 'type_comment', 'kind'): continue
                if isinstance(n, ast.Constant) and f == 'value':
                    out.append('K' if lits else repr(v)); continue
                if isinstance(v, str) and f in ('id', 'attr', 'arg', 'name', 'asname', 'module'):
                    out.append(name(v)); out.append(','); continue
                if f == 'names' and isinstance(v, list) and v and isinstance(v[0], str):
                    out.extend(name(s) for s in v); continue
                if f == 'body' and isinstance(v, list): v = strip_doc(v)
                go(v); out.append(',')
            out.append(')')
        elif isinstance(v := n, list):
            out.append('[')
            for x in v: go(x); out.append(';')
            out.append(']')
        else:
            out.append(repr(n))
    go(node)
    return ''.join(out)
def h(s): return hashlib.blake2b(s.encode(), digest_size=10).hexdigest()
def fp_head(s):
    # statement with nested statement lists emptied; names positional per statement, literals abstracted
    names = {}
    out = []
    def name(x):
        if x not in names: names[x] = f"${len(names)+1}"
        return names[x]
    def go(n):
        if isinstance(n, ast.AST):
            out.append(type(n).__name__ + '(')
            for f, v in ast.iter_fields(n):
                if f in ('ctx', 'type_comment', 'kind'): continue
                if isinstance(v, list) and v and isinstance(v[0], ast.stmt): continue
                if isinstance(n, ast.Constant) and f == 'value': out.append('K'); continue
                if isinstance(v, str): out.append(name(v) + ','); continue
                go(v); out.append(',')
            out.append(')')
        elif isinstance(n, list):
            for x in n: go(x); out.append(';')
        else: out.append(repr(n))
    go(s); return ''.join(out)
funcs = []
for p in files:
    if not p: continue
    try: tree = ast.parse(open(os.path.join(root, p), encoding='utf-8').read())
    except Exception: continue
    stack = [(tree, '')]
    while stack:
        n, q = stack.pop()
        for c in ast.iter_child_nodes(n):
            if isinstance(c, (ast.FunctionDef, ast.AsyncFunctionDef)):
                nodes = sum(1 for _ in ast.walk(c))
                body = strip_doc(c.body)
                stm = []
                for s in ast.walk(c):
                    if isinstance(s, ast.stmt) and s is not c and not isinstance(s, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                        # one statement's header: drop nested bodies so a block counts by its lines
                        cp = s
                        stm.append(h(fp_head(cp)))
                funcs.append(dict(path=p, name=q + c.name, line=c.lineno, lines=(c.end_lineno - c.lineno + 1), nodes=nodes,
                                  exact=h(fp(c, None, False)), names=h(fp(c, {}, False)), lits=h(fp(c, {}, True)), stm=stm, test=is_test(p)))
            elif isinstance(c, ast.ClassDef):
                stack.append((c, q + c.name + '.'))
# rerun collection now that fp_head exists (function defined after use above only at call time: fine)
def fams(pop, key):
    g = collections.defaultdict(list)
    for f in pop:
        if f['nodes'] >= MINNODES: g[f[key]].append(f)
    return [v for v in g.values() if len(v) >= 2]
def stats(fs):
    return f"{len(fs):4d} families, {sum(len(v) for v in fs):5d} functions, ~{sum(sum(sorted(x['lines'] for x in v)[:-1]) for v in fs):6d} lines repeated"
def fuzzy(pop, thr=0.8, minst=4):
    big = [f for f in pop if f['nodes'] >= MINNODES and len(f['stm']) >= minst]
    inv = collections.defaultdict(list)
    for i, f in enumerate(big):
        f['ms'] = collections.Counter(f['stm'])
        for s in f['ms']: inv[s].append(i)
    parent = list(range(len(big)))
    def find(a):
        while parent[a] != a: parent[a] = parent[parent[a]]; a = parent[a]
        return a
    pairs = 0
    for i, f in enumerate(big):
        cand = collections.Counter()
        for s in f['ms']:
            l = inv[s]
            if len(l) > 200: continue      # a statement shape everybody has says nothing
            for j in l:
                if j > i: cand[j] += 1
        for j, c in cand.items():
            g = big[j]
            inter = sum((f['ms'] & g['ms']).values()); union = sum((f['ms'] | g['ms']).values())
            if inter / union >= thr:
                pairs += 1; parent[find(i)] = find(j)
    comp = collections.defaultdict(list)
    for i, f in enumerate(big): comp[find(i)].append(f)
    return [v for v in comp.values() if len(v) >= 2], len(big)
for label, pop in (("non-test", [f for f in funcs if not f['test']]), ("test", [f for f in funcs if f['test']])):
    print(f"{label}: {len(pop)} functions, {sum(1 for f in pop if f['nodes']>=MINNODES)} of at least {MINNODES} nodes, {sum(f['lines'] for f in pop)} lines")
    for key, lab in (('exact', 'exact'), ('names', 'same up to names'), ('lits', 'same up to names and literals')):
        print(f"  {lab:32s}", stats(fams(pop, key)))
    fz, nbig = fuzzy(pop)
    print(f"  {'80% of statements shared':32s}", stats(fz), f"(among {nbig} with 4+ statements)")
    # how many of the fuzzy families are new, i.e. not all one lits-family
    new = [v for v in fz if len({x['lits'] for x in v}) > 1]
    print(f"  {'  of them not same-up-to-lits':32s}", stats(new))
    if SHOW and label == 'non-test':
        new.sort(key=lambda v: -sum(x['lines'] for x in v))
        for v in new[:SHOW]:
            print(f"   -- {len(v)} functions, {v[0]['lines']} lines:", '; '.join(f"{x['path'].split('/')[-1]}:{x['name']}" for x in v[:4]))
print("---- detail")
pop = [f for f in funcs if not f['test']]
L = fams(pop, 'lits'); L = [v for v in L if len({x['names'] for x in v}) > 1]
L.sort(key=lambda v: -sum(x['lines'] for x in v))
print("literal-only families (non-test):", len(L))
for v in L[:12]:
    print(f"   -- {len(v)} functions, {v[0]['lines']} lines:", '; '.join(f"{x['path'].split('/')[-1]}:{x['name']}" for x in v[:5]))
for thr in (0.6, 0.7, 0.8, 0.9):
    fz, _ = fuzzy(pop, thr)
    new = [v for v in fz if len({x['lits'] for x in v}) > 1]
    print(f"  threshold {thr}: all {stats(fz)}; beyond literals {stats(new)}; largest family {max((len(v) for v in fz), default=0)}")
fz, _ = fuzzy(pop, 0.8); new = [v for v in fz if len({x['lits'] for x in v}) > 1]
new.sort(key=lambda v: -sum(x['lines'] for x in v))
for v in new[:12]:
    print(f"   == {len(v)} functions, lines {[x['lines'] for x in v[:5]]}:", '; '.join(f"{x['path'].split('/')[-1]}:{x['name']}" for x in v[:5]))
