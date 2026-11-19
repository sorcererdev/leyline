import json, sys, hashlib, re, collections
d = json.load(open(sys.argv[1]))['definitions']
MIN = int(sys.argv[2]) if len(sys.argv) > 2 else 20
def is_test(p):
    parts = p.split('/')
    b = parts[-1]
    return any(x in ('tests', 'test', 'testing') for x in parts[:-1]) or b.startswith('test_') or b.endswith('_test.py') or b in ('tests.py', 'conftest.py')
# parent by name prefix within a file; names like A.b, top#2
byfile = collections.defaultdict(list)
for x in d: byfile[x['path']].append(x)
for p, ds in byfile.items():
    idx = {x['name']: x for x in ds}
    for x in ds:
        x['children'] = []
    for x in ds:
        n = x['name']
        par = None
        if x['kind'] != 'module':
            if '.' in n:
                par = idx.get(n.rsplit('.', 1)[0])
        x['parent'] = par
        if par is not None: par['children'].append(x)
def whole(x):
    if 'whole' not in x:
        x['whole'] = x['size'] + sum(whole(c) for c in x['children'])
        x['lines'] = x['end_line'] - x['start_line'] + 1
    return x['whole']
def sktree(x):
    if 'sktree' not in x:
        h = hashlib.blake2b(digest_size=16)
        h.update(bytes.fromhex(x['skeleton']))
        for c in sorted(x['children'], key=lambda c: c['start_byte']):
            h.update(bytes.fromhex(sktree(c)))
        x['sktree'] = h.hexdigest()
    return x['sktree']
defs = [x for x in d if x['kind'] != 'module']
for x in defs: whole(x); sktree(x)
def in_grouped(x, grouped):
    p = x['parent']
    while p is not None:
        if id(p) in grouped: return True
        p = p['parent']
    return False
def families(pop, key):
    g = collections.defaultdict(list)
    for x in pop:
        if x['whole'] >= MIN: g[(x[key], x['kind'])].append(x)
    g = {k: v for k, v in g.items() if len(v) >= 2}
    grouped = {id(x) for v in g.values() for x in v}
    out = [v for v in g.values() if any(not in_grouped(x, grouped) for x in v)]
    return out
def report(label, pop):
    ex = families(pop, 'tree')
    sk = families(pop, 'sktree')
    exset = {id(x) for v in ex for x in v}
    # skeleton families that are not purely one exact family
    near = [v for v in sk if len({x['tree'] for x in v}) > 1]
    def stats(fs):
        mem = sum(len(v) for v in fs)
        dup = sum(v[0]['whole'] * (len(v) - 1) for v in fs)
        lines = sum(sum(sorted(x['lines'] for x in v)[:-1]) for v in fs)
        return f"{len(fs)} families, {mem} members, {dup} items repeated, ~{lines} lines"
    tot = sum(x['size'] for x in pop)
    print(f"{label}: {len(pop)} definitions, {tot} items")
    print("  exact (tree):      ", stats(ex))
    print("  same up to names:  ", stats(sk), "(includes exact)")
    print("  of them not exact: ", stats(near))
    kinds = collections.Counter(v[0]['kind'] for v in near)
    print("  not-exact families by kind:", dict(kinds))
    return near
t = [x for x in defs if is_test(x['path'])]
n = [x for x in defs if not is_test(x['path'])]
near_n = report("non-test", n)
near_t = report("test", t)
if len(sys.argv) > 3:
    near_n.sort(key=lambda v: -v[0]['whole'] * (len(v) - 1))
    for v in near_n[:int(sys.argv[3])]:
        print(f"-- {len(v)} members, size {v[0]['whole']}, {len({x['tree'] for x in v})} distinct texts")
        for x in v[:6]: print("   ", x['address'], x['start_line'])
