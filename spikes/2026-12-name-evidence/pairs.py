"""Throwaway. Lists every pair that rules 1 to 5 of section 9.1 of
docs/design/2026-12-08-two-engine-limits.md give over one indexed history.

usage: pairs.py STORE REPO SCORER WORKDIR OUT.json

STORE is a lineage store built by the engine with part 1 alone. A commit's `created` and
`deleted` events are exactly the definitions no pass linked (rule 1). REPO is read with
`git show` only. SCORER is the binary of scorer/. Nothing is written outside WORKDIR and
OUT.json.
"""
import hashlib, json, os, re, sqlite3, subprocess, sys
from collections import defaultdict

store, repo, scorer, work, out = sys.argv[1:6]
os.makedirs(work, exist_ok=True)
con = sqlite3.connect(f"file:{os.path.abspath(store)}?immutable=1", uri=True)

def bare(name):
    """Rule 3: the last segment, without ordinal and without leading underscores."""
    own = re.sub(r"#\d+$", "", name.rsplit(".", 1)[-1])
    return own.lstrip("_") or own

parents = defaultdict(list)
for c, i, p in con.execute("select hex(commit_id), idx, hex(parent) from commit_parents order by commit_id, idx"):
    parents[c].append(p)
by_commit = defaultdict(lambda: {"created": [], "deleted": []})
for c, kind, path, name in con.execute(
    "select hex(commit_id), kind, path, name from events where kind in ('created','deleted') and name != ''"
):
    by_commit[c][kind].append((path, name))

def blob(commit, path):
    key = hashlib.sha1(f"{commit}:{path}".encode()).hexdigest()
    f = os.path.join(work, key)
    if not os.path.exists(f):
        r = subprocess.run(["git", "-C", repo, "show", f"{commit}:{path}"], capture_output=True)
        if r.returncode != 0:
            return None
        open(f, "wb").write(r.stdout)
    return f

cands, crowded = [], 0
for c, ev in by_commit.items():
    if not parents[c] or not ev["deleted"]:
        continue
    old, new = defaultdict(list), defaultdict(list)
    for a in ev["deleted"]: old[bare(a[1])].append(a)
    for a in ev["created"]: new[bare(a[1])].append(a)
    for b in old:
        if b not in new:
            continue
        if len(old[b]) != 1 or len(new[b]) != 1:      # rule 4
            crowded += 1
            continue
        cands.append((c.lower(), parents[c][0].lower(), old[b][0], new[b][0]))

lines, kept = [], []
for i, (c, p, o, n) in enumerate(cands):
    of, nf = blob(p, o[0]), blob(c, n[0])
    if of is None or nf is None:
        print("no blob:", c[:10], o, n, file=sys.stderr)
        continue
    lines.append("\t".join([str(i), of, o[0], o[1], nf, n[0], n[1]]))
    kept.append(i)
res = subprocess.run([scorer], input="\n".join(lines) + "\n", capture_output=True, text=True, check=True)

def text(f, a, b):
    src = open(f, "rb").read().decode("utf-8", "replace").split("\n")
    return "\n".join(src[a - 1 : b])

pairs, classes, other_kind, unfound = [], [], 0, 0
for row in res.stdout.splitlines():
    f = row.split("\t")
    i = int(f[0]); c, p, o, n = cands[i]
    if f[1] == "?":
        unfound += 1
        print("not found:", c[:10], o, n, file=sys.stderr)
        continue
    ok, osz, om, ol0, ol1, nk, nsz, nm, nl0, nl1, score = f[1:]
    if ok != nk:                                        # rule 5
        other_kind += 1
        continue
    msg = subprocess.run(["git", "-C", repo, "log", "-1", "--format=%B", c], capture_output=True, text=True).stdout.strip()
    item = {
        "commit": c[:12], "message": msg, "kind": ok,
        "old": f"{o[0]}:{o[1]}", "new": f"{n[0]}:{n[1]}",
        "score": None if score == "-" else float(score),
        "old_size": int(osz), "new_size": int(nsz),
        "old_text": text(blob(p, o[0]), int(ol0), int(ol1)),
        "new_text": text(blob(c, n[0]), int(nl0), int(nl1)),
    }
    (classes if ok == "class" else pairs).append(item)   # rule 2

key = lambda x: (-(x["score"] if x["score"] is not None else -1), x["commit"], x["old"])
pairs.sort(key=key); classes.sort(key=key)
for k, x in enumerate(pairs): x["id"] = k + 1
json.dump({"pairs": pairs, "classes": classes}, open(out, "w"), indent=1)
scored = [x for x in pairs if x["score"] is not None]
print(f"commits with a deleted definition: {sum(1 for e in by_commit.values() if e['deleted'])}")
print(f"names with more than one definition on a side (rule 4): {crowded}")
print(f"candidates: {len(cands)}; an end not found {unfound}; kinds differ (rule 5) {other_kind}; classes (rule 2) {len(classes)}")
print(f"pairs: {len(pairs)}; with no score {len(pairs) - len(scored)}")
for lo, hi in [(0.55, 9), (0.25, 0.55), (0.15, 0.25), (0.05, 0.15), (0, 0.05)]:
    print(f"  score in [{lo}, {hi if hi < 9 else 1}{')' if hi < 9 else ']'}: {sum(1 for x in scored if lo <= x['score'] < hi)}")
