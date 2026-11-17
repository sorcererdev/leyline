"""bound.py index.json srcroot : of the method calls the index leaves unresolved, how many carry the name of a method the repository defines?"""
import json, sys, os, tokenize, keyword, re, collections
idx = json.load(open(sys.argv[1])); root = sys.argv[2]
meth = set()
for doc in idx['documents']:
    for o in doc['occurrences']:
        s = o['symbol']
        if o['symbol_roles'] & 1 and not s.startswith('local'):
            m = re.search(r'#`?([A-Za-z_0-9]+)`?\(\)\.$', s)   # Class#method().
            if m: meth.add(m.group(1))
res = collections.Counter(); names = collections.Counter()
for doc in idx['documents']:
    occ = {(o['range'][0], o['range'][1]): o['symbol'] for o in doc['occurrences']}
    try: toks = list(tokenize.generate_tokens(open(os.path.join(root, doc['relative_path']), encoding='utf-8').readline))
    except Exception: continue
    sig = [t for t in toks if t.type not in (tokenize.NL, tokenize.NEWLINE, tokenize.COMMENT, tokenize.INDENT, tokenize.DEDENT)]
    where = 'tests' if 'test' in doc['relative_path'].lower() else 'code'
    for i, t in enumerate(sig):
        if t.type != tokenize.NAME or keyword.iskeyword(t.string) or not i or i+1 >= len(sig): continue
        if sig[i-1].string != '.' or sig[i+1].string != '(': continue
        s = occ.get((t.start[0]-1, t.start[1]))
        if s is None:
            hit = t.string in meth and not t.string.startswith('__')
            res[(where, 'unresolved, name of a repo method' if hit else 'unresolved, no repo method of that name')] += 1
            if hit: names[t.string] += 1
        else:
            res[(where, 'resolved')] += 1
for where in ('code', 'tests'):
    n = sum(v for k, v in res.items() if k[0] == where)
    print(where, n, {k[1]: f"{v} ({v/n:.1%})" for k, v in sorted(res.items()) if k[0] == where})
print('repo method names:', len(meth), ' most common unresolved-with-repo-name:', names.most_common(15))
