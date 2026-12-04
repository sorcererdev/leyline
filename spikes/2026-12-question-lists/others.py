"""Answer files for the questions the engine already answers without the indexer:
`changed`, `origin`, `changes` and `copies`, in the shape of 6.3. Throwaway.

    python3 spikes/2026-12-question-lists/others.py

Runs the built `montjoie` (`diff --no-deps --json`, `lineage --json`,
`dupes --level identical --json`) on the two public clones, with copies of their stores
under `target/qlists/`, adds the files to `target/qlists/answers/index.json`, and
prints how each answer compares with the exam's key.
"""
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
# names that the same commit renamed) is counted apart.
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


def changed(corpus, a, b, path):
    d = montjoie(corpus, "diff", "--no-deps", "--json", a, b)
    if "error" in d:
        return shape("changed", f"{path} {a}..{b}", b, [], [d["error"]], complete=False)
    under = lambda address: address.startswith(path)  # noqa: E731
    detail = {
        "added": sorted(x for x in d["added"] if under(x)),
        "removed": sorted(x for x in d["removed"] if under(x)),
        "changed": sorted(x["address"] for x in d["changed"] if under(x["address"])),
        "moved": [x for x in d["moved"] if under(x["from"]) or under(x["to"])],
        "references_updated_only": sorted(x["address"] for x in d["references_updated"] if under(x["address"])),
    }
    answer = set(detail["added"]) | set(detail["removed"]) | set(detail["changed"])
    for m in detail["moved"]:
        answer |= {x for x in (m["from"], m["to"]) if under(x)}
    answer |= {x["from"] for x in d["changed"] if x.get("from") and under(x["from"])}
    notes = ["a moved or renamed definition is listed under both addresses",
             "formatting, comments and docstrings alone are not changes",
             "a module is listed when its own top-level code changed"]
    return shape("changed", f"{path} {a}..{b}", b, sorted(answer), notes, extra={"detail": detail})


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
    d = lineage(corpus, address)
    target = address + (f" since {since}" if since else "") + (f" at {at_tag}" if at_tag else "")
    if "error" in d:
        return shape("changes", target, CORPORA[corpus]["at"], None, [d["error"]], complete=False)
    events = [{k: e[k] for k in ("commit", "time", "kind", "address", "from", "guess")} for e in d["events"]]
    answer = {"events": events}
    notes = ["events are oldest first; a commit that only formats, comments or documents makes no event"]
    if since:
        later = [e for e in events if not before(corpus, e["commit"], since)]
        code = [e for e in later if e["kind"] in CODE]
        answer["since"] = {"tag": since, "events": len(later),
                           "commits_changing_code": sorted({e["commit"] for e in code}),
                           "count": len({e["commit"] for e in code}),
                           "commits_updating_renamed_names_only": sorted(
                               {e["commit"] for e in later if e["kind"] == "references_updated"}
                               - {e["commit"] for e in code})}
    if at_tag:
        earlier = [e for e in events if before(corpus, e["commit"], at_tag)]
        answer["at"] = {"tag": at_tag, "address": earlier[-1]["address"] if earlier else None}
    answer["kinds"] = sorted({e["kind"] for e in events})
    return shape("changes", target, CORPORA[corpus]["at"], answer, notes)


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
                want, got = set(key[qid]), set(full["answer"])
                verdict = {"key": len(want), "answer": len(got), "missed": sorted(want - got), "added": sorted(got - want)}
            elif kind in ("deep-history", "history") and "first created" in text:
                full = origin(corpus, found[0])
                got = full["answer"] or {}
                verdict = {"same": got.get("address") == key[qid]["address"]
                           and got.get("commit", "").startswith(key[qid]["commit"]), "key": key[qid],
                           "answer": {"address": got.get("address"), "commit": got.get("commit", "")[:8]}}
            elif kind in ("deep-history", "history") and "in how many commits" in text:
                since = re.search(r"Since the tag `?([\w.]+)`?", text).group(1)
                full = changes(corpus, found[0], since=since)
                got = (full["answer"] or {}).get("since", {}).get("count")
                verdict = {"same": got == key[qid], "key": key[qid], "answer": got,
                           "kinds": (full["answer"] or {}).get("kinds")}
            elif kind == "deep-history" and "What was the address, at the tag" in text:
                tag = re.search(r"at the tag `?([\w.]+)`?", text[text.find("What was the address"):]).group(1)
                full = changes(corpus, found[0], at_tag=tag)
                got = (full["answer"] or {}).get("at", {}).get("address")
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
