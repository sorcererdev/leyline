"""Answer files for the questions the engine already answers without the indexer:
`changed`, `origin`, `changes` and `copies`, in the shape of 6.3. Throwaway.

    python3 spikes/2026-12-question-lists/others.py

Runs the built `montjoie` (`diff --no-deps --json`, `lineage --json`,
`dupes --level identical --json`) on the two public clones, with copies of their stores
under `target/qlists/`, adds the files to `target/qlists/answers/index.json`, and
prints how each answer compares with the exam's key.
"""
import collections
import json
import os
import re
import subprocess

R = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
Q = os.path.join(R, "target", "qlists")
OUT = os.path.join(Q, "answers")
BIN = os.path.join(R, "target", "release", "montjoie")
CORPORA = {
    "httpx": {"repo": os.path.join(R, "target", "measurement", "star", "httpx-wt"),
              "store": os.path.join(Q, "httpx-hist.db"), "exam": "exp4", "at": "0.28.1"},
    "django": {"repo": os.path.join(R, "target", "corpora", "django"),
               "store": os.path.join(Q, "django-hist.db"), "exam": "exp5", "at": "5.1"},
}
# The kinds of event that change a definition's own code. `references_updated` (only
# names that the same commit renamed) is not one of them.
CODE = {"created", "body_changed", "identifiers_changed"}
CACHE = {}


def montjoie(corpus, *args):
    key = (corpus,) + args
    if key not in CACHE:
        c = CORPORA[corpus]
        out = subprocess.run([BIN, "-C", c["repo"], "--store", c["store"], *args],
                             capture_output=True, text=True)
        CACHE[key] = json.loads(out.stdout) if out.returncode == 0 else {"error": out.stderr.strip()[-400:]}
    return CACHE[key]


def git(corpus, *args):
    return subprocess.run(["git", "-C", CORPORA[corpus]["repo"], *args], capture_output=True, text=True)


def before(corpus, commit, tag):
    """Whether the commit is the tag's commit or one of its ancestors."""
    return git(corpus, "merge-base", "--is-ancestor", commit, tag).returncode == 0


def shape(question, target, at, answer, notes, complete=True, extra=None):
    out = {"question": question, "target": target, "at": at, "answer": answer, "complete": complete,
           "remainder": {"count": 0, "items": []}, "elsewhere": {"count": 0, "by": {}},
           "files_not_read": 0, "not_covered": [], "notes": notes}
    out.update(extra or {})
    return out


def addresses(text):
    return [t for t in re.findall(r"`([^`]+)`", text)
            if ".py" in t and not t.startswith("path") and " " not in t and "<" not in t]


def kinds(corpus, rev):
    """What each definition of a revision is, as `defs` says it."""
    d = montjoie(corpus, "defs", "--json", "--at", rev)
    return {x["address"]: x["kind"] for x in d.get("definitions", [])}


def changed(corpus, a, b, path):
    """One item for each definition `diff` lists, with what it is and how it changed
    (section 16 of the design)."""
    d = montjoie(corpus, "diff", "--no-deps", "--json", a, b)
    if "error" in d:
        return shape("changed", f"{path} {a}..{b}", b, [], [d["error"]], complete=False)
    under = lambda address: bool(address) and address.startswith(path)  # noqa: E731
    at_a, at_b = kinds(corpus, a), kinds(corpus, b)
    items = [{"address": x, "from": None, "kind": at_b.get(x), "change": "added", "guess": None}
             for x in d["added"]]
    items += [{"address": x, "from": None, "kind": at_a.get(x), "change": "removed", "guess": None}
              for x in d["removed"]]
    items += [{"address": x["address"], "from": x["from"], "kind": at_b.get(x["address"]),
               "change": x["kind"], "guess": x["guess"]} for x in d["changed"]]
    items += [{"address": x["address"], "from": x["from"], "kind": at_b.get(x["address"]),
               "change": "reordered", "guess": x["guess"]} for x in d["reordered"]]
    items += [{"address": x["to"], "from": x["from"], "kind": at_b.get(x["to"]),
               "change": "references_updated" if x["references_updated"] else "moved",
               "guess": x["guess"]} for x in d["moved"]]
    items += [{"address": x["address"], "from": None, "kind": at_b.get(x["address"]),
               "change": "references_updated", "guess": x["guess"]} for x in d["references_updated"]]
    answer = sorted((i for i in items if under(i["address"]) or under(i["from"])),
                    key=lambda i: i["address"])
    notes = ["added, removed, body_changed and identifiers_changed are changes to the definition's code; "
             "references_updated differs only by names renamed between the two revisions; "
             "moved changed nothing but its address; reordered has its members in another order",
             "from is the address at the first revision, when it differs",
             "a module is listed when code at its top level, outside every definition, changed",
             "a class or a module that only gained or lost members is not listed: its members are",
             "formatting, comments and docstrings alone are not changes"]
    return shape("changed", f"{path} {a}..{b}", b, answer, notes)


def lineage(corpus, address):
    return montjoie(corpus, "lineage", "--json", "--at", CORPORA[corpus]["at"], address)


def origin(corpus, address):
    d = lineage(corpus, address)
    if "error" in d:
        return shape("origin", address, CORPORA[corpus]["at"], None, [d["error"]], complete=False)
    first = d["events"][0]
    shallow = git(corpus, "rev-parse", "--is-shallow-repository").stdout.strip() == "true"
    notes = ["the history is shallow: the definition may be older than its first event"] if shallow else []
    return shape("origin", address, CORPORA[corpus]["at"],
                 {"address": first["address"], "commit": first["commit"], "kind": first["kind"]}, notes,
                 complete=not shallow)


def changes(corpus, address, since=None, at_tag=None):
    """One item for each commit that recorded an event for the definition, with the
    kinds of its events (section 16 of the design)."""
    d = lineage(corpus, address)
    target = address + (f" since {since}" if since else "") + (f" at {at_tag}" if at_tag else "")
    if "error" in d:
        return shape("changes", target, CORPORA[corpus]["at"], None, [d["error"]], complete=False)
    events = d["events"]
    if since:
        events = [e for e in events if not before(corpus, e["commit"], since)]
    answer = []
    for e in events:
        if not answer or answer[-1]["commit"] != e["commit"]:
            answer.append({"commit": e["commit"], "time": e["time"], "kinds": [], "address": e["address"],
                           "from": None, "guess": None})
        item = answer[-1]
        item["kinds"].append(e["kind"])
        item["address"] = e["address"]
        item["from"] = item["from"] or e["from"]
        if e["guess"] is not None:
            item["guess"] = e["guess"] if item["guess"] is None else min(item["guess"], e["guess"])
    notes = ["commits are oldest first; a commit that only formats, comments or documents is not listed",
             "created, body_changed and identifiers_changed are changes to the definition's code; "
             "references_updated differs only by names renamed in that commit; "
             "the other kinds change its address, its members or their order"]
    extra = {}
    if at_tag:
        earlier = [e for e in d["events"] if before(corpus, e["commit"], at_tag)]
        extra["at"] = {"tag": at_tag, "address": earlier[-1]["address"] if earlier else None}
    return shape("changes", target, CORPORA[corpus]["at"], answer, notes, extra=extra)


def copies(corpus, address):
    d = montjoie(corpus, "dupes", "--level", "identical", "--json", "--at", CORPORA[corpus]["at"])
    if "error" in d:
        return shape("copies", address, CORPORA[corpus]["at"], [], [d["error"]], complete=False)
    found = []
    for part in ("code", "tests"):
        for family in d[part]["families"]:
            members = [m["address"] for m in family["definitions"]]
            if address in members and family["level"] == "identical":
                found = sorted(m for m in members if m != address)
    return shape("copies", address, CORPORA[corpus]["at"], found,
                 ["identical apart from formatting, comments and the definition's own name"])


def slug(target):
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", target)


def main():
    index_path = os.path.join(OUT, "index.json")
    with open(index_path) as f:
        index = [e for e in json.load(f) if e["command"] in ("users", "uses", "reach")]
    report = []
    for corpus, c in CORPORA.items():
        name = c["exam"]
        with open(os.path.join(R, "target", "demo", name, "questions.json")) as f:
            questions = json.load(f)
        with open(os.path.join(R, "target", "demo", name + "-key", "key.json")) as f:
            key = {k["id"]: k["answer"] for k in json.load(f)}
        for q in questions:
            text, qid, kind = q["question"], q["id"], q["kind"]
            found = addresses(text)
            if kind == "changed":
                a, b = re.search(r"Between the tags `?([\w.]+)`? and `?([\w.]+)`?", text).groups()
                path = re.search(r"definitions (?:in|under the directory) `([^`]+)`", text).group(1)
                full = changed(corpus, a, b, path)
                want = set(key[qid])
                listed = lambda items: ({i["address"] for i in items}  # noqa: E731
                                        | {i["from"] for i in items if i["from"] and i["from"].startswith(path)})
                got = listed(full["answer"])
                less = listed([i for i in full["answer"] if i["kind"] != "module"])
                verdict = {"key": len(want), "answer": len(full["answer"]),
                           "by_change": dict(collections.Counter(i["change"] for i in full["answer"])),
                           "by_kind": dict(collections.Counter(str(i["kind"]) for i in full["answer"])),
                           "missed": sorted(want - got), "added": sorted(got - want),
                           "added_less_modules": sorted(less - want), "missed_less_modules": sorted(want - less)}
            elif kind in ("deep-history", "history") and "first created" in text:
                full = origin(corpus, found[0])
                got = full["answer"] or {}
                verdict = {"same": got.get("address") == key[qid]["address"]
                           and got.get("commit", "").startswith(key[qid]["commit"]), "key": key[qid],
                           "answer": {"address": got.get("address"), "commit": got.get("commit", "")[:8]}}
            elif kind in ("deep-history", "history") and "in how many commits" in text:
                since = re.search(r"Since the tag `?([\w.]+)`?", text).group(1)
                full = changes(corpus, found[0], since=since)
                items = full["answer"] or []
                got = sum(1 for i in items if CODE & set(i["kinds"]))
                verdict = {"same": got == key[qid], "key": key[qid], "answer": got, "commits_listed": len(items),
                           "kinds": sorted({k for i in items for k in i["kinds"]})}
            elif kind == "deep-history" and "What was the address, at the tag" in text:
                tag = re.search(r"at the tag `?([\w.]+)`?", text[text.find("What was the address"):]).group(1)
                full = changes(corpus, found[0], at_tag=tag)
                got = full.get("at", {}).get("address")
                verdict = {"same": got == key[qid], "key": key[qid], "answer": got}
            elif kind == "copies":
                full = copies(corpus, found[0])
                verdict = {"same": set(full["answer"]) == set(key[qid]), "key": key[qid], "answer": full["answer"]}
            else:
                continue
            folder = os.path.join(OUT, corpus, full["question"])
            os.makedirs(folder, exist_ok=True)
            path = os.path.join(folder, f"{name}-{qid}-{slug(full['target'])}.json")
            with open(path, "w") as f:
                json.dump(full, f, indent=1)
            index.append({"corpus": corpus, "exam": name, "id": qid, "command": full["question"],
                          "target": full["target"], "scope": None, "file": os.path.relpath(path, R),
                          "all": os.path.relpath(path, R), "complete": full["complete"]})
            report.append({"exam": name, "id": qid, "command": full["question"], **verdict})
    with open(index_path, "w") as f:
        json.dump(index, f, indent=1)
    with open(os.path.join(Q, "others.json"), "w") as f:
        json.dump(report, f, indent=1)
    for r in report:
        print(json.dumps(r)[:420])


if __name__ == "__main__":
    main()
