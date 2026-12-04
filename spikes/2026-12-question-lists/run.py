"""The measurement of section 8 of the question-commands design, and the answer files
of its section 14. Throwaway.

    python3 spikes/2026-12-question-lists/run.py [--private]

Reads the dumps and exported trees under `target/qlists/` and the exams under
`target/demo/`; writes `target/qlists/answers/` (one JSON file per command and target,
and `index.json`) and `target/qlists/measure.json` (sizes and where the keys' items
fall). `--private` adds the sizes for the third exam, on the private project; nothing
of it is written to the answer files.
"""
import collections
import json
import os
import re
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lists import Tree  # noqa: E402

R = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
Q = os.path.join(R, "target", "qlists")
DEMO = os.path.join(R, "target", "demo")
OUT = os.path.join(Q, "answers")


def load(path):
    with open(path) as f:
        return json.load(f)


def addresses(text):
    return [t for t in re.findall(r"`([^`]+)`", text)
            if ".py" in t and not t.startswith("path") and " " not in t and "<" not in t]


def slug(target):
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", target)


def sizes(answer):
    by = collections.Counter(r["why"] for r in answer["remainder"]["items"])
    return {"answer": len(answer["answer"]) if isinstance(answer["answer"], list) else 1,
            "remainder": answer["remainder"]["count"], "elsewhere": answer["elsewhere"]["count"],
            "complete": answer["complete"], "remainder_by_why": dict(by)}


def write(index, corpus, exam, qid, command, target, full, scope=None):
    """Two files: the first fifty items of the remainder, and all of them."""
    folder = os.path.join(OUT, corpus, command)
    os.makedirs(folder, exist_ok=True)
    name = f"{exam}-{qid}-{slug(target)}"
    short = dict(full)
    short["remainder"] = dict(full["remainder"], items=full["remainder"]["items"][:50])
    for suffix, body in ((".json", short), (".all.json", full)):
        with open(os.path.join(folder, name + suffix), "w") as f:
            json.dump({k: v for k, v in body.items() if k != "measured"}, f, indent=1)
    index.append({"corpus": corpus, "exam": exam, "id": qid, "command": command, "target": target,
                  "scope": scope, "file": os.path.relpath(os.path.join(folder, name + ".json"), R),
                  "all": os.path.relpath(os.path.join(folder, name + ".all.json"), R),
                  "complete": full["complete"],
                  "answer": len(full["answer"]) if isinstance(full["answer"], list) else full["answer"]["answer"],
                  "remainder": full["remainder"]["count"], "elsewhere": full["elsewhere"]["count"]})


def where_users(tree, missed):
    """For owners a key holds and the answer lacks: the lists their places fell in."""
    out = {}
    for owner in missed:
        lists = collections.Counter(p[3] for p in tree.last_places if p[5] == owner)
        out[owner] = dict(lists) or {"no list": 1}
    return out


def where_uses(tree, missed, target):
    """For definitions a key holds and the answer lacks: what the engine made of the
    names the target writes with that definition's own name, or with the name an import
    of the target's file gives it."""
    out = {}
    path = target.split(":", 1)[0]
    for d in missed:
        own = d.split(":", 1)[1].rsplit(".", 1)[-1] if ":" in d else os.path.basename(d)[:-3]
        names = {own} | set(tree.aliases(path, own))
        kinds = collections.Counter()
        for _f, _l, text, use, _what in tree.last_places:
            if text in names:
                kinds["remainder" if use in ("unresolved", "text") else "elsewhere"] += 1
        out[d] = dict(kinds) or {"no list": 1}
    return out


def verdict(answer):
    """A reach key's yes or no, whatever shape the exam gave it."""
    if isinstance(answer, dict):
        for k in ("answer", "depends", "reaches"):
            if k in answer:
                answer = answer[k]
                break
    if isinstance(answer, bool):
        return "yes" if answer else "no"
    return str(answer).lower()[:3].strip()


def exam(tree, corpus, name, index, rows, private=False):
    questions = load(os.path.join(DEMO, name, "questions.json"))
    key = {k["id"]: k for k in load(os.path.join(DEMO, name + "-key", "key.json"))}
    for q in questions:
        kind, qid = q["kind"], q["id"]
        found = addresses(q["question"])
        if kind in ("wide-users", "users", "uses"):
            command = "uses" if kind == "uses" else "users"
            target = found[0]
            try:
                full = tree.users(target, True) if command == "users" else tree.uses_of(target, True)
            except KeyError:
                rows.append({"exam": name, "id": qid, "command": command, "error": "no such definition"})
                continue
            want, got = set(key[qid]["answer"]), set(full["answer"])
            missed, added = sorted(want - got), sorted(got - want)
            row = dict(sizes(full), exam=name, id=qid, command=command,
                       key=len(want), missed=len(missed), added=len(added))
            row["missed_fall_in"] = (where_users(tree, missed) if command == "users"
                                     else where_uses(tree, missed, target))
            if private:
                row["missed_fall_in"] = collections.Counter(
                    k for v in row["missed_fall_in"].values() for k in v)
                row["added_kinds"] = collections.Counter(
                    "__init__ or __new__" if a.endswith(("__init__", "__new__")) else
                    "module" if ":" not in a else "other" for a in added)
            else:
                row["target"] = target
                row["added_items"] = added
                write(index, corpus, name, qid, command, target, full)
            rows.append(row)
        elif kind == "reach":
            a, b = found[0], found[1]
            full = tree.reach(a, b)
            row = {"exam": name, "id": qid, "command": "reach", "answer": full["answer"]["answer"],
                   "key": verdict(key[qid]["answer"]),
                   "unresolved_on_the_way": full["remainder"].get("unresolved_names_on_the_way", 0)}
            if not private:
                row["target"] = f"{a} -> {b}"
                write(index, corpus, name, qid, "reach", f"{a} -> {b}", full)
            rows.append(row)


def scoped(tree, index, rows, places_out):
    questions = load(os.path.join(R, "spikes", "2026-12-question-lists", "questions.json"))
    cross = collections.Counter()
    for q in questions:
        key = load(os.path.join(Q, "key", q["id"] + ".json"))
        full = tree.users(q["target"], True, scope=q["scope"])
        write(index, "django", "K", q["id"], "users", q["target"], full, scope=q["scope"])
        mine = collections.defaultdict(list)
        for f, line, text, lst, detail, owner in tree.last_places:
            mine[(f, line, text)].append((lst, detail))
        theirs = collections.defaultdict(list)
        for p in key["places"]:
            theirs[(p["file"], p["line"], p["text"])].append(p)
        per = collections.Counter()
        for where, ps in theirs.items():
            lists = [m[0] for m in mine.get(where, [])]
            for p in ps:
                if not lists:
                    lst = "no list"
                elif len(set(lists)) == 1:
                    lst = lists[0]
                else:
                    lst = "line with several"
                per[(p["verdict"], lst)] += 1
                cross[(p["verdict"], lst)] += 1
                if (p["verdict"], lst) not in (("user", "answer"), ("user", "remainder"),
                                               ("not", "elsewhere"), ("not", "remainder"),
                                               ("not", "narrowed out"), ("not", "no list"),
                                               ("carried", "narrowed out"), ("carried", "no list")):
                    places_out.append({"id": q["id"], "file": p["file"], "line": p["line"], "text": p["text"],
                                       "in": p["in"], "verdict": p["verdict"], "list": lst,
                                       "engine": mine.get(where), "how": p["how"]})
        extra = sum(len(v) for w, v in mine.items() if w not in theirs and any(m[0] != "narrowed out" for m in v))
        want, got = set(key["answer"]), set(full["answer"])
        either = set(key.get("accepted_either_way", []))
        row = dict(sizes(full), exam="K", id=q["id"], command="users", target=q["target"], scope=q["scope"],
                   key=len(want), missed=len(want - got), added=len(got - want - either),
                   added_items=sorted(got - want - either),
                   missed_fall_in=where_users(tree, sorted(want - got)),
                   places={f"{v} / {l}": n for (v, l), n in sorted(per.items())},
                   places_the_key_lacks=extra)
        rows.append(row)
    return {f"{v} / {l}": n for (v, l), n in sorted(cross.items())}


def common(tree, count=20):
    """The names written most often after a separator for which some definition of that
    name has a resolved user; for each, the definition with the most resolved users."""
    written = {text: sum(1 for n in ns if n[6] == ".") for text, ns in tree.by_text.items()}
    best = {}
    for address, ids in tree.ids.items():
        if ":" not in address:
            continue
        own = address.split(":", 1)[1].rsplit(".", 1)[-1]
        if own.startswith("__"):
            continue
        users = set()
        for i in ids:
            users |= tree.used_by.get(i, set())
        users -= set(ids)
        if users and (own not in best or len(users) > best[own][1]):
            best[own] = (address, len(users))
    names = sorted(best, key=lambda t: -written.get(t, 0))[:count]
    rows = []
    for name in names:
        full = tree.users(best[name][0], True)
        rows.append(dict(sizes(full), name=name, target=best[name][0], written_after_a_separator=written[name]))
    return rows


def median(rows, field="remainder"):
    values = [r[field] for r in rows if field in r]
    return statistics.median(values) if values else None


def main():
    private = "--private" in sys.argv
    index, rows, odd = [], [], []
    measure = {}
    httpx = Tree(os.path.join(Q, "httpx.jsonl"), os.path.join(Q, "httpx-tree"), at="0.28.1")
    exam(httpx, "httpx", "exp4", index, rows)
    measure["common_httpx"] = common(httpx)
    del httpx
    django = Tree(os.path.join(Q, "django.jsonl"), os.path.join(Q, "django-tree"), at="5.1",
                  not_covered=[("tests/model_enums/tests.py", os.path.join(R, "target", "spike-onefile", "tree"))])
    exam(django, "django", "exp5", index, rows)
    measure["key_places_by_list"] = scoped(django, index, rows, odd)
    measure["common_django"] = common(django)
    del django
    if private:
        third = Tree(os.path.join(Q, "private.jsonl"), os.path.join(Q, "private-tree"))
        exam(third, "private", "exp3", index, rows, private=True)
        measure["common_private"] = [{k: v for k, v in r.items() if k not in ("name", "target")}
                                     for r in common(third)]
    with open(os.path.join(OUT, "index.json"), "w") as f:
        json.dump(index, f, indent=1)
    lists = [r for r in rows if r.get("command") in ("users", "uses") and "remainder" in r]
    exams = [r for r in lists if r["exam"] != "K"]
    measure["rows"] = rows
    measure["odd_places"] = odd
    measure["median_remainder"] = {
        "the exams' targets": median(exams),
        "the exams' users targets": median([r for r in exams if r["command"] == "users"]),
        "the exams' uses targets": median([r for r in exams if r["command"] == "uses"]),
        "the new key's targets, in their scopes": median([r for r in lists if r["exam"] == "K"]),
        "by exam": {e: median([r for r in exams if r["exam"] == e]) for e in sorted({r["exam"] for r in exams})},
        "common names, Django": median(measure["common_django"]),
        "common names, httpx": median(measure["common_httpx"]),
    }
    if private:
        measure["median_remainder"]["common names, private project"] = median(measure["common_private"])
    measure["complete"] = {"of": len(lists), "complete": sum(1 for r in lists if r["complete"])}
    with open(os.path.join(Q, "measure.json"), "w") as f:
        json.dump(measure, f, indent=1)
    print(json.dumps(measure["median_remainder"], indent=1))
    print(json.dumps(measure["key_places_by_list"], indent=1))
    print("complete", measure["complete"], "answer files", len(index), "odd places", len(odd))


if __name__ == "__main__":
    main()
