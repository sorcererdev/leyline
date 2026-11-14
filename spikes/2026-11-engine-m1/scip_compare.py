#!/usr/bin/env python3
"""Usage: scip_compare.py isolated.json installed.json   (JSON from scip2json)

In-repository reference: an occurrence that is not a definition (symbol_roles & 1 == 0),
whose symbol is not `local ...`, and whose symbol has a definition occurrence in some
document of the same index. Keyed by (relative_path, range, symbol with version stripped).
recall = |isolated & installed| / |installed|.
"""
import json, re, sys

DEF = 0x1

def strip_version(sym):
    # SCIP symbol: <scheme> ' ' <manager> ' ' <package-name> ' ' <version> ' ' <descriptors>
    # (descriptors may contain spaces escaped as double space, so split at most 4 times)
    parts = sym.split(' ', 4)
    if len(parts) < 5:
        return sym
    parts[3] = '.'
    return ' '.join(parts)

def refs(path):
    d = json.load(open(path))
    defs, occs = set(), []
    for doc in d['documents']:
        for o in doc['occurrences']:
            s = o['symbol']
            if not s or s.startswith('local'):
                continue
            if o['symbol_roles'] & DEF:
                defs.add(s)
            else:
                occs.append((doc['relative_path'], tuple(o['range']), s))
    out = {(p, r, strip_version(s)) for p, r, s in occs if s in defs}
    return out, d

iso, di = refs(sys.argv[1])
inst, dn = refs(sys.argv[2])
inter = iso & inst
print(f"scip-python tool: {di['tool']}")
print(f"isolated in-repo references: {len(iso)}")
print(f"installed in-repo references: {len(inst)}")
print(f"intersection: {len(inter)}")
print(f"recall = {len(inter)/len(inst):.4f}")
print(f"isolated-only: {len(iso - inst)}")
# stdlib version strings seen in either index
vers = {}
for d in (di, dn):
    for doc in d['documents']:
        for o in doc['occurrences']:
            p = o['symbol'].split(' ', 4)
            if len(p) >= 5 and p[2] in ('python-stdlib',):
                vers[p[3]] = vers.get(p[3], 0) + 1
print(f"python-stdlib version strings: {vers}")
missing = inst - iso
by = {}
for p, r, s in missing:
    k = s.split(' ', 4)[4].split('/')[0] if len(s.split(' ', 4)) > 4 else s
    by[k] = by.get(k, 0) + 1
print("top missing symbol prefixes:", sorted(by.items(), key=lambda x: -x[1])[:8])
