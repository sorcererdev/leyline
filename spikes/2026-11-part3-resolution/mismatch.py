"""mismatch.py index.json srcroot [show]: references to repository definitions whose text is not the symbol's own name."""
import json, sys, re, collections
d = json.load(open(sys.argv[1])); root = sys.argv[2]; show = len(sys.argv) > 3
defs = set()
for doc in d['documents']:
    for o in doc['occurrences']:
        if o['symbol_roles'] & 1 and not o['symbol'].startswith('local'): defs.add(o['symbol'])
def own(sym):
    desc = sym.split(' ', 4)[4]
    m = re.search(r'`?([A-Za-z_0-9]+)`?(?:#|\(\)\.|\.|:)$', desc)
    if desc.endswith('/__init__:'):
        m = re.search(r'`?([A-Za-z_0-9.]+)`?/__init__:$', desc); return m.group(1).split('.')[-1] if m else None
    return m.group(1) if m else None
tot = collections.Counter(); ex = collections.Counter()
for doc in d['documents']:
    try: lines = open(root + '/' + doc['relative_path'], encoding='utf-8').read().split('\n')
    except Exception: continue
    where = 'tests' if 'test' in doc['relative_path'].lower() else 'code'
    for o in doc['occurrences']:
        s = o['symbol']
        if o['symbol_roles'] & 1 or s.startswith('local') or s not in defs: continue
        r = o['range']; line = lines[r[0]]; t = line[r[1]:r[2] if len(r) == 3 else r[3]]
        n = own(s)
        if n is None or '.' in t: continue
        after_dot = r[1] > 0 and line[r[1]-1] == '.'
        kind = 'after a dot' if after_dot else 'bare'
        tot[(where, kind, 'all')] += 1
        if t != n:
            tot[(where, kind, 'mismatch')] += 1
            ex[(t, n)] += 1
for k in sorted(tot):
    if k[2] == 'all':
        mm = tot[(k[0], k[1], 'mismatch')]
        print(f"{k[0]:5} {k[1]:12} references {tot[k]:6}  text differs from the symbol's name {mm:5} ({mm/tot[k]:.1%})")
if show:
    for (t, n), c in ex.most_common(25): print(f"   {c:4}  {t} -> {n}")
else:
    print('distinct (text, name) pairs:', len(ex))
