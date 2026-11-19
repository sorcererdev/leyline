# Spike: likeness as multiset Jaccard over runs of K tokens with names and literals blanked.
import ast, sys, os, io, tokenize, keyword, collections, subprocess, hashlib
root = sys.argv[1]; MINTOK = int(sys.argv[2]); SHOW = sys.argv[3] if len(sys.argv) > 3 else ''
files = [p for p in subprocess.run(['git', '-C', root, 'ls-files', '*.py'], capture_output=True, text=True).stdout.split('\n') if p]
def is_test(p):
    parts = p.split('/'); b = parts[-1]
    return any(x in ('tests', 'test', 'testing') for x in parts[:-1]) or b.startswith('test_') or b.endswith('_test.py') or b in ('tests.py', 'conftest.py')
SKIP = {tokenize.NL, tokenize.NEWLINE, tokenize.INDENT, tokenize.DEDENT, tokenize.COMMENT, tokenize.ENCODING, tokenize.ENDMARKER}
funcs = []
for p in files:
    try:
        src = open(os.path.join(root, p), encoding='utf-8').read(); tree = ast.parse(src)
        toks = list(tokenize.generate_tokens(io.StringIO(src).readline))
    except Exception: continue
    byline = collections.defaultdict(list)
    prev = None
    for i, t in enumerate(toks):
        if t.type in SKIP: prev = t if t.type != tokenize.COMMENT else prev; continue
        if t.type == tokenize.STRING and (prev is None or prev.type in (tokenize.NEWLINE, tokenize.INDENT, tokenize.DEDENT, tokenize.NL)) and i + 1 < len(toks) and toks[i + 1].type == tokenize.NEWLINE:
            prev = t; continue                     # a bare string statement: a docstring
        if t.type == tokenize.NAME: b = t.string if keyword.iskeyword(t.string) else '$'; n = t.string
        elif t.type in (tokenize.NUMBER, tokenize.STRING) or t.type >= 59: b = 'K'; n = 'K'   # 3.12 f-string parts fall here
        else: b = t.string; n = t.string
        byline[t.start[0]].append((b, n)); prev = t
    stack = [(tree, '')]
    while stack:
        nd, q = stack.pop()
        for c in ast.iter_child_nodes(nd):
            if isinstance(c, (ast.FunctionDef, ast.AsyncFunctionDef)):
                tk = [x for l in range(c.lineno, c.end_lineno + 1) for x in byline.get(l, [])]
                if len(tk) < MINTOK: continue
                blank = [x[0] for x in tk]
                # tier one: names numbered by first occurrence, literals blanked
                num = {}; t1 = []
                for b, n in tk:
                    if b == '$': t1.append(num.setdefault(n, f"${len(num)}"))
                    else: t1.append(b)
                funcs.append(dict(path=p, name=q + c.name, lines=c.end_lineno - c.lineno + 1, blank=blank, t1=hash(tuple(t1)), test=is_test(p)))
            elif isinstance(c, ast.ClassDef): stack.append((c, q + c.name + '.'))
def shingles(seq, k): return collections.Counter(hash(tuple(seq[i:i + k])) for i in range(len(seq) - k + 1))
def pairs(pop, k, floor):
    for f in pop: f['sh'] = shingles(f['blank'], k)
    df = collections.Counter(s for f in pop for s in f['sh'])
    inv = collections.defaultdict(list)
    for i, f in enumerate(pop):
        for s in f['sh']:
            if df[s] <= 60: inv[s].append(i)
    out = []
    for i, f in enumerate(pop):
        cand = set()
        for s in f['sh']:
            if df[s] <= 60: cand.update(j for j in inv[s] if j > i)
        tf = sum(f['sh'].values())
        for j in cand:
            g = pop[j]; tg = sum(g['sh'].values())
            if min(tf, tg) / max(tf, tg) < floor: continue
            inter = sum((f['sh'] & g['sh']).values()); sc = inter / (tf + tg - inter)
            if sc >= floor: out.append((sc, i, j))
    return out
def complete_link(pop, ps, thr):
    # merge in descending score; two clusters join only if every cross pair is at least thr
    score = {(i, j): s for s, i, j in ps}
    cl = {i: [i] for i in range(len(pop))}; of = {i: i for i in range(len(pop))}
    for s, i, j in sorted(ps, key=lambda x: (-x[0], x[1], x[2])):
        if s < thr: break
        a, b = of[i], of[j]
        if a == b: continue
        if all(score.get((min(x, y), max(x, y)), 0) >= thr for x in cl[a] for y in cl[b]):
            cl[a] += cl[b]
            for y in cl[b]: of[y] = a
            del cl[b]
    return [[pop[i] for i in v] for v in cl.values() if len(v) >= 2]
def stats(fs): return f"{len(fs):3d} fam, {sum(len(v) for v in fs):4d} fn, ~{sum(sum(sorted(x['lines'] for x in v)[:-1]) for v in fs):5d} lines, largest {max((len(v) for v in fs), default=0)}"
pop = [f for f in funcs if not f['test']]
print(f"non-test functions of at least {MINTOK} tokens: {len(pop)}")
t1 = collections.defaultdict(list)
for f in pop: t1[f['t1']].append(f)
print("  tier one (names numbered, literals blanked):", stats([v for v in t1.values() if len(v) > 1]))
for k in (3, 5, 8):
    ps = pairs(pop, k, 0.4)
    hist = collections.Counter(min(int(s * 10), 9) for s, _, _ in ps)
    print(f"  k={k}: pairs by score", ' '.join(f"{b/10:.1f}:{hist[b]}" for b in range(4, 10)))
    for thr in (0.5, 0.6, 0.7, 0.8):
        fs = complete_link(pop, ps, thr)
        beyond = [v for v in fs if len({x['t1'] for x in v}) > 1]
        print(f"     at {thr}: {stats(fs)} | beyond tier one: {stats(beyond)}")
    if SHOW and str(k) == SHOW.split(':')[0]:
        thr = float(SHOW.split(':')[1])
        fs = [v for v in complete_link(pop, ps, thr) if len({x['t1'] for x in v}) > 1]
        fs.sort(key=lambda v: -sum(x['lines'] for x in v))
        sc = {(i, j): s for s, i, j in ps}; ix = {id(f): i for i, f in enumerate(pop)}
        for v in fs[:40]:
            ids = sorted(ix[id(x)] for x in v)
            lo = min(sc.get((a, b), 0) for a in ids for b in ids if a < b)
            print(f"       {lo:.2f} {len(v)} fn, lines {[x['lines'] for x in v[:4]]}:", '; '.join(f"{x['path'].split('/')[-1]}:{x['name']}" for x in v[:4]))
