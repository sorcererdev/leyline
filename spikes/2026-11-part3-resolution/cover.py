"""cover.py index.json srcroot : how many call sites does the index resolve?"""
import json, sys, os, tokenize, keyword, collections
idx = json.load(open(sys.argv[1])); root = sys.argv[2]
defs = set()
for doc in idx['documents']:
    for o in doc['occurrences']:
        if o['symbol_roles'] & 1 and not o['symbol'].startswith('local'):
            defs.add(o['symbol'])
def klass(sym):
    if sym.startswith('local'): return 'local'
    if sym in defs: return 'repo'
    p = sym.split(' ', 4)
    return 'stdlib' if len(p) > 2 and p[2] == 'python-stdlib' else 'outside'
tot = collections.Counter(); files = 0
for doc in idx['documents']:
    path = os.path.join(root, doc['relative_path'])
    occ = {}
    for o in doc['occurrences']:
        r = o['range']; occ[(r[0], r[1])] = klass(o['symbol'])
    try:
        toks = list(tokenize.generate_tokens(open(path, encoding='utf-8').readline))
    except Exception:
        continue
    files += 1
    istest = 'test' in doc['relative_path'].lower()
    sig = [t for t in toks if t.type not in (tokenize.NL, tokenize.NEWLINE, tokenize.COMMENT, tokenize.INDENT, tokenize.DEDENT)]
    for i, t in enumerate(sig):
        if t.type != tokenize.NAME or keyword.iskeyword(t.string): continue
        prev = sig[i-1].string if i else ''; nxt = sig[i+1].string if i+1 < len(sig) else ''
        if prev in ('def', 'class') or nxt != '(': continue
        kind = 'method call x.f(' if prev == '.' else 'plain call f('
        got = occ.get((t.start[0]-1, t.start[1]), 'unresolved')
        tot[('tests' if istest else 'code', kind, got)] += 1
print('files', files)
for where in ('code', 'tests'):
    for kind in ('plain call f(', 'method call x.f('):
        n = sum(v for k, v in tot.items() if k[0] == where and k[1] == kind)
        if not n: continue
        parts = ', '.join(f"{g} {tot[(where, kind, g)]/n:.1%}" for g in ('repo', 'local', 'stdlib', 'outside', 'unresolved'))
        print(f"{where:5} {kind:17} n={n:6}  {parts}")
