import sys
def varint(b, i):
    r = 0; s = 0
    while True:
        c = b[i]; i += 1; r |= (c & 0x7f) << s; s += 7
        if c < 0x80: return r, i
def fields(b):
    i = 0; out = []
    while i < len(b):
        k, i = varint(b, i); f, w = k >> 3, k & 7
        if w == 0: v, i = varint(b, i)
        elif w == 2:
            n, i = varint(b, i); v = b[i:i+n]; i += n
        elif w == 1: v = b[i:i+8]; i += 8
        elif w == 5: v = b[i:i+4]; i += 4
        else: raise SystemExit("wire %d" % w)
        out.append((f, w, v))
    return out
def packed(b):
    i = 0; r = []
    while i < len(b):
        v, i = varint(b, i); r.append(v)
    return r
idx = fields(open(sys.argv[1], 'rb').read())
for f, w, v in idx:
    if f != 2: continue
    doc = fields(v); path = [x for g, _, x in doc if g == 1][0].decode()
    src = open(sys.argv[2] + '/' + path).read().split('\n')
    print('==', path)
    for g, _, x in doc:
        if g == 2:
            o = fields(x); rng = packed([y for h, _, y in o if h == 1][0])
            sym = b''.join(y for h, _, y in o if h == 2).decode(); roles = sum(y for h, ww, y in o if h == 3 and ww == 0)
            if len(rng) == 3: l, a, z = rng; text = src[l][a:z]
            else: l, a, _, z = rng; text = '<multi>'
            print('  occ %d:%d-%d %-22r roles=%d %s' % (l+1, a, z, text, roles, sym[-60:]))
        if g == 3:
            s = fields(x); sym = b''.join(y for h, _, y in s if h == 1).decode()
            rels = [fields(y) for h, ww, y in s if h == 4]
            for r in rels:
                print('  REL %s -> %s flags=%s' % (sym[-45:], b''.join(y for h, _, y in r if h == 1).decode()[-55:], {h: y for h, ww, y in r if ww == 0}))
for f, w, v in idx:
    if f == 3:
        s = fields(v); print('external', b''.join(y for h, _, y in s if h == 1).decode()[-70:], 'rels', sum(1 for h, _, _ in s if h == 4))
