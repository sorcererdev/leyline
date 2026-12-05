"""The measurement of section 8 of the question-commands design, after the build: the
real commands, asked every question of the four keys. Throwaway.

    python3 spikes/2026-12-question-lists/real.py warm [corpus ...]   # fresh stores, timed
    python3 spikes/2026-12-question-lists/real.py measure   # the answers and the bars

`warm` deletes and makes again the stores under `target/qcmd/` (it runs the indexer:
`MONTJOIE_HOME` must hold the copy `montjoie setup` installed) and writes
`target/qcmd/timings.json`. `measure` runs no indexer; it writes each answer under
`target/qcmd/answers/` and the comparison with the keys to `target/qcmd/measure.json`.

Environment: `MONTJOIE_ROOT` (the checkout whose `target/` holds the corpora, the exams
and the keys; default: this checkout), `MONTJOIE_BIN` (default: its
`target/release/montjoie`), `MONTJOIE_PLACES` (the built `places` spike beside this
file), `MONTJOIE_PRIVATE_REPO` (the third exam's project; without it that exam is left
out). Of the third exam only counts are written to `measure.json`.
"""
import collections
import json
import os
import re
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
R = os.environ.get("MONTJOIE_ROOT") or os.path.abspath(os.path.join(HERE, "..", ".."))
BIN = os.environ.get("MONTJOIE_BIN") or os.path.join(R, "target", "release", "montjoie")
PLACES = os.environ.get("MONTJOIE_PLACES") or os.path.join(R, "target", "spike-qplaces", "release", "places")
PRIVATE = os.environ.get("MONTJOIE_PRIVATE_REPO")
Q = os.path.join(R, "target", "qcmd")
OLD = os.path.join(R, "target", "qlists")
DEMO = os.path.join(R, "target", "demo")
CODE = {"created", "body_changed", "identifiers_changed"}


def load(path):
    with open(path) as f:
        return json.load(f)


def dump(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump(value, f, indent=1)


def corpora():
    out = {
        "httpx": {"repo": os.path.join(R, "target", "corpora", "httpx"), "at": "0.28.1", "exam": "exp4"},
        "django": {"repo": os.path.join(R, "target", "corpora", "django"), "at": "5.1", "exam": "exp5"},
    }
    if PRIVATE:
        with open(os.path.join(OLD, "private.jsonl")) as f:
            commit = json.loads(f.readline())["commit"]
        out["private"] = {"repo": PRIVATE, "at": commit, "exam": "exp3"}
    for name, c in out.items():
        c["store"] = os.path.join(Q, name + ".db")
    return out


def run(c, *args):
    """The command's exit code, standard output, standard error and seconds."""
    start = time.time()
    out = subprocess.run([BIN, "-C", c["repo"], "--store", c["store"], *args], capture_output=True, text=True)
    return out.returncode, out.stdout, out.stderr, round(time.time() - start, 1)


def ask(c, *args):
    code, out, err, _ = run(c, *args, "--json")
    if code != 0:
        return {"error": err.strip()[-400:], "code": code}
    return json.loads(out)


def addresses(text):
    return [t for t in re.findall(r"`([^`]+)`", text)
            if ".py" in t and not t.startswith("path") and " " not in t and "<" not in t]


def questions(name):
    qs = load(os.path.join(DEMO, name, "questions.json"))
    key = {k["id"]: k["answer"] for k in load(os.path.join(DEMO, name + "-key", "key.json"))}
    return qs, key


# ---------------------------------------------------------------------------- warm


def warm():
    os.makedirs(Q, exist_ok=True)
    path = os.path.join(Q, "timings.json")
    timings = load(path) if os.path.exists(path) else {}
    for name, c in corpora().items():
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        for f in os.listdir(Q):
            if f.startswith(name + ".") and ".db" in f:
                os.remove(os.path.join(Q, f))
        qs, _ = questions(c["exam"])
        users = [addresses(q["question"])[0] for q in qs if q["kind"] in ("users", "wide-users")]
        rows = []
        for label, args in (("first users", ("users", users[0])), ("second users", ("users", users[1])),
                            ("the first again", ("users", users[0])), ("uses", ("uses", users[2])),
                            ("reach", ("reach", users[2], users[3]))):
            code, _, err, seconds = run(c, *args, "--at", c["at"], "--json")
            rows.append({"question": label, "seconds": seconds, "exit": code,
                         "stderr_lines": len(err.strip().splitlines())})
            print(name, label, seconds, "s, exit", code, flush=True)
            if code != 0 and name != "private":
                print(err[-600:], flush=True)
        for label in ("first origin", "second origin"):
            code, _, err, seconds = run(c, "origin", users[0 if label.startswith("first") else 1], "--at", c["at"], "--json")
            rows.append({"question": label, "seconds": seconds, "exit": code})
            print(name, label, seconds, "s, exit", code, flush=True)
        timings[name] = rows
        dump(path, timings)


# ------------------------------------------------------------------------- measure


def sizes(a):
    by = collections.Counter(r["why"] for r in a["remainder"]["items"])
    return {"answer": len(a["answer"]) if isinstance(a["answer"], list) else 1, "implied": len(a.get("implied") or []),
            "remainder": a["remainder"]["count"], "elsewhere": a["elsewhere"]["count"],
            "complete": a["complete"], "remainder_by_why": dict(by), "files_not_read": a["files_not_read"],
            "files_not_covered": len(a.get("files_not_covered") or [])}


def per_place(c, name, rows):
    """The `places` spike's lists for `users` questions: id -> its candidate places."""
    asked = os.path.join(Q, name + "-places-in.json")
    out = os.path.join(Q, name + "-places.json")
    dump(asked, rows)
    done = subprocess.run([PLACES, "-C", c["repo"], "--store", c["store"], "--at", c["at"],
                           "--questions", asked, "--out", out], capture_output=True, text=True)
    if done.returncode != 0:
        raise SystemExit("places: " + done.stderr)
    return {r["id"]: r.get("places", []) for r in load(out)}


def users_answer(c, target, scope):
    """`users` of the target, in each path of the scope: the answers joined."""
    parts = [ask(c, "users", target, *([p.rstrip("/")] if p else []), "--at", c["at"], "--all")
             for p in (scope or [None])]
    if any("error" in p for p in parts):
        return next(p for p in parts if "error" in p), parts
    full = dict(parts[0])
    if len(parts) > 1:
        full["answer"] = sorted({a for p in parts for a in p["answer"]})
        full["implied"] = sorted({a for p in parts for a in p["implied"]} - set(full["answer"]))
        full["complete"] = all(p["complete"] for p in parts)
        full["files_not_read"] = sum(p["files_not_read"] for p in parts)
        full["remainder"] = {"count": sum(p["remainder"]["count"] for p in parts),
                             "items": [i for p in parts for i in p["remainder"]["items"]]}
        by = collections.Counter()
        for p in parts:
            by.update(p["elsewhere"]["by"])
        full["elsewhere"] = {"count": sum(p["elsewhere"]["count"] for p in parts), "by": dict(by)}
    return full, parts


def check_places(full, places):
    """The spike's lists against the command's own counts: what differs, if anything."""
    lists = collections.Counter(p["list"] for p in places)
    odd = {}
    if lists["remainder"] != full["remainder"]["count"]:
        odd["remainder"] = [lists["remainder"], full["remainder"]["count"]]
    if lists["elsewhere"] != full["elsewhere"]["count"]:
        odd["elsewhere"] = [lists["elsewhere"], full["elsewhere"]["count"]]
    # A target in two parts names itself to declare its second part: no user.
    owners = {p["in"] for p in places if p["list"] == "answer" and re.sub(r"#\d+", "", p["in"]) != full["target"]}
    if not owners <= set(full["answer"]) | set(full.get("implied") or []):
        odd["owners"] = sorted(owners - set(full["answer"]) - set(full.get("implied") or []))
    return odd


def where_users(places, missed):
    out = {}
    for owner in missed:
        lists = collections.Counter(p["list"] for p in places if p["in"] == owner)
        out[owner] = dict(lists) or {"no list": 1}
    return out


def where_uses(c, full, missed):
    """For definitions a key holds and the answer lacks: whether the target writes a name
    spelled like the definition's own, or like a name its file imports it under, that is
    in the remainder."""
    source = git(c, "show", f"{c['at']}:{full['target'].split(':', 1)[0]}").stdout
    out = {}
    for d in missed:
        own = d.split(":", 1)[1].rsplit(".", 1)[-1] if ":" in d else os.path.basename(d)[:-3]
        names = {own} | set(re.findall(r"\b%s as (\w+)" % re.escape(own), source))
        n = sum(1 for i in full["remainder"]["items"] if i["text"] in names)
        out[d] = {"remainder": n} if n else {"not in the remainder by a name of its own": 1}
    return out


def verdict(answer):
    if isinstance(answer, dict):
        for k in ("answer", "depends", "reaches"):
            if k in answer:
                answer = answer[k]
                break
    if isinstance(answer, bool):
        return "yes" if answer else "no"
    return str(answer).lower()[:3].strip()


def git(c, *args):
    return subprocess.run(["git", "-C", c["repo"], *args], capture_output=True, text=True)


def before(c, commit, tag):
    return git(c, "merge-base", "--is-ancestor", commit, tag).returncode == 0


def exam(name, c, rows, private=False):
    qs, key = questions(c["exam"])
    out = os.path.join(Q, "answers", name)
    asked = [{"id": q["id"], "target": addresses(q["question"])[0], "scope": []}
             for q in qs if q["kind"] in ("users", "wide-users")]
    places = per_place(c, name, asked)
    for q in qs:
        kind, qid, text = q["kind"], q["id"], q["question"]
        found = addresses(text)
        row = {"exam": c["exam"], "id": qid}
        if private and kind not in ("users", "wide-users", "uses"):
            # The third exam's other questions are in another form; the bars are on
            # `users` and `uses`.
            row.update(command=kind, skipped=True)
            rows.append(row)
            continue
        if kind in ("wide-users", "users", "uses"):
            command = "uses" if kind == "uses" else "users"
            if command == "users":
                full, _ = users_answer(c, found[0], None)
            else:
                full = ask(c, "uses", found[0], "--at", c["at"], "--all")
            row["command"] = command
            if "error" in full:
                row["error"] = full["error"] if not private else "an error"
                rows.append(row)
                continue
            want, got = set(key[qid]), set(full["answer"])
            implied = set(full.get("implied") or [])
            missed, added = sorted(want - got), sorted(got - want)
            row.update(sizes(full), key=len(want), missed=len(missed), added=len(added),
                       missed_less_implied=len(want - got - implied), notes=len(full["notes"]))
            fall = where_users(places[qid], missed) if command == "users" else where_uses(c, full, missed)
            if command == "users":
                odd = check_places(full, places[qid])
                if odd:
                    row["spike_differs"] = odd if not private else True
            if private:
                row["missed_fall_in"] = dict(collections.Counter(k for v in fall.values() for k in v))
                row["added_kinds"] = dict(collections.Counter(
                    "__init__ or __new__" if a.endswith(("__init__", "__new__")) else
                    "module" if ":" not in a else "other" for a in added))
            else:
                row.update(target=found[0], missed_fall_in=fall, added_items=added, text_notes=full["notes"])
                dump(os.path.join(out, command, qid + ".json"), full)
        elif kind == "reach":
            full = ask(c, "reach", found[0], found[1], "--at", c["at"], "--all")
            row["command"] = "reach"
            if "error" in full:
                row["error"] = full["error"] if not private else "an error"
                rows.append(row)
                continue
            said = full["answer"]
            said = said if isinstance(said, str) else ("yes" if said else "no") if isinstance(said, bool) else \
                str(said.get("answer"))
            row.update(answer=said, key=verdict(key[qid]), complete=full["complete"],
                       remainder=full["remainder"]["count"], named=len(full["remainder"]["items"]))
            if not private:
                row["target"] = f"{found[0]} -> {found[1]}"
                dump(os.path.join(out, "reach", qid + ".json"), full)
        elif kind == "changed":
            a, b = re.search(r"Between the tags `?([\w.]+)`? and `?([\w.]+)`?", text).groups()
            path = re.search(r"definitions (?:in|under the directory) `([^`]+)`", text).group(1)
            full = ask(c, "changed", a, b, path.rstrip("/"))
            row["command"] = "changed"
            if "error" in full:
                row["error"] = full["error"]
                rows.append(row)
                continue
            want = set(key[qid])
            listed = lambda items: ({i["address"] for i in items}  # noqa: E731
                                    | {i["from"] for i in items if i.get("from") and i["from"].startswith(path)})
            got = listed(full["answer"])
            less = listed([i for i in full["answer"] if i.get("kind") != "module"])
            row.update(key=len(want), answer=len(full["answer"]), complete=full["complete"],
                       by_change=dict(collections.Counter(i["change"] for i in full["answer"])),
                       missed=sorted(want - got), added=sorted(got - want),
                       added_less_modules=sorted(less - want), missed_less_modules=sorted(want - less))
            dump(os.path.join(out, "changed", qid + ".json"), full)
        elif kind in ("deep-history", "history") and "first created" in text:
            full = ask(c, "origin", found[0], "--at", c["at"])
            row["command"] = "origin"
            if "error" in full:
                row["error"] = full["error"] if not private else "an error"
                rows.append(row)
                continue
            got = full["answer"] or {}
            same = got.get("address") == key[qid]["address"] and str(got.get("commit", "")).startswith(key[qid]["commit"])
            row.update(same=same, complete=full["complete"])
            if not private:
                row.update(key=key[qid], answer={"address": got.get("address"), "commit": str(got.get("commit", ""))[:8]})
                dump(os.path.join(out, "origin", qid + ".json"), full)
        elif kind in ("deep-history", "history") and "in how many commits" in text:
            since = re.search(r"Since the tag `?([\w.]+)`?", text).group(1)
            full = ask(c, "changes", found[0], "--since", since, "--at", c["at"])
            row["command"] = "changes"
            if "error" in full:
                row["error"] = full["error"] if not private else "an error"
                rows.append(row)
                continue
            items = full["answer"] or []
            got = sum(1 for i in items if CODE & set(i["kinds"]))
            row.update(same=got == key[qid], key=key[qid], answer=got, commits_listed=len(items),
                       complete=full["complete"])
            if not private:
                dump(os.path.join(out, "changes", qid + ".json"), full)
        elif kind == "deep-history" and "What was the address, at the tag" in text:
            tag = re.search(r"at the tag `?([\w.]+)`?", text[text.find("What was the address"):]).group(1)
            full = ask(c, "changes", found[0], "--at", c["at"])
            row["command"] = "changes (the address at a tag)"
            if "error" in full:
                row["error"] = full["error"]
                rows.append(row)
                continue
            earlier = [i for i in full["answer"] if before(c, i["commit"], tag)]
            got = earlier[-1]["address"] if earlier else None
            row.update(same=got == key[qid], key=key[qid], answer=got, complete=full["complete"])
            dump(os.path.join(out, "changes", qid + ".json"), full)
        elif kind == "copies":
            full = ask(c, "copies", found[0], "--at", c["at"])
            row["command"] = "copies"
            if "error" in full:
                row["error"] = full["error"] if not private else "an error"
                rows.append(row)
                continue
            same = set(full["answer"]) == set(key[qid])
            row.update(same=same, complete=full["complete"], key=len(key[qid]), answer=len(full["answer"]))
            if not private:
                row.update(key=key[qid], answer=full["answer"])
                dump(os.path.join(out, "copies", qid + ".json"), full)
        else:
            row.update(command=kind, skipped=True)
        rows.append(row)


def scoped(c, rows, odd_out):
    """The new key: each of its places against the list the place fell in."""
    qs = load(os.path.join(HERE, "questions.json"))
    places = per_place(c, "django-K", [{"id": q["id"], "target": q["target"], "scope": q["scope"]} for q in qs])
    cross = collections.Counter()
    for q in qs:
        key = load(os.path.join(OLD, "key", q["id"] + ".json"))
        full, parts = users_answer(c, q["target"], q["scope"])
        row = {"exam": "K", "id": q["id"], "command": "users", "target": q["target"], "scope": q["scope"]}
        if "error" in full:
            row["error"] = full["error"]
            rows.append(row)
            continue
        dump(os.path.join(Q, "answers", "django", "users", q["id"] + ".json"), full)
        mine = collections.defaultdict(list)
        for p in places[q["id"]]:
            mine[(p["file"], p["line"], p["text"])].append((p["list"], p["detail"]))
        theirs = collections.defaultdict(list)
        for p in key["places"]:
            theirs[(p["file"], p["line"], p["text"])].append(p)
        per = collections.Counter()
        for where, ps in theirs.items():
            lists = [m[0] for m in mine.get(where, [])]
            for p in ps:
                lst = "no list" if not lists else lists[0] if len(set(lists)) == 1 else "line with several"
                per[(p["verdict"], lst)] += 1
                cross[(p["verdict"], lst)] += 1
                if (p["verdict"], lst) not in (("user", "answer"), ("user", "remainder"), ("not", "elsewhere"),
                                               ("not", "remainder"), ("not", "no list"), ("carried", "no list")):
                    odd_out.append({"id": q["id"], "file": p["file"], "line": p["line"], "text": p["text"],
                                    "in": p["in"], "verdict": p["verdict"], "list": lst,
                                    "engine": mine.get(where), "how": p["how"]})
        extra = [w for w in mine if w not in theirs]
        want, got = set(key["answer"]), set(full["answer"])
        either = set(key.get("accepted_either_way", []))
        row.update(sizes(full), key=len(want), missed=len(want - got), added=len(got - want - either),
                   added_items=sorted(got - want - either), missed_items=sorted(want - got),
                   missed_fall_in=where_users(places[q["id"]], sorted(want - got)),
                   places={f"{v} / {l}": n for (v, l), n in sorted(per.items())},
                   places_the_key_lacks=len(extra),
                   places_the_key_lacks_by_list=dict(collections.Counter(mine[w][0][0] for w in extra)),
                   commands=len(parts), text_notes=full["notes"])
        check = check_places(full, places[q["id"]])
        if check:
            row["spike_differs"] = check
        rows.append(row)
    return {f"{v} / {l}": n for (v, l), n in sorted(cross.items())}


def median(rows, field="remainder"):
    values = [r[field] for r in rows if field in r]
    return statistics.median(values) if values else None


def measure():
    cs = corpora()
    rows, odd, measured = [], [], {}
    exam("httpx", cs["httpx"], rows)
    exam("django", cs["django"], rows)
    measured["key_places_by_list"] = scoped(cs["django"], rows, odd)
    if "private" in cs:
        exam("private", cs["private"], rows, private=True)
    lists = [r for r in rows if r.get("command") in ("users", "uses") and "remainder" in r]
    exams = [r for r in lists if r["exam"] != "K"]
    measured["rows"] = rows
    measured["odd_places"] = odd
    measured["median_remainder"] = {
        "the exams' targets": median(exams),
        "the exams' users targets": median([r for r in exams if r["command"] == "users"]),
        "the exams' uses targets": median([r for r in exams if r["command"] == "uses"]),
        "the new key's targets, in their scopes": median([r for r in lists if r["exam"] == "K"]),
        "by exam": {e: median([r for r in exams if r["exam"] == e]) for e in sorted({r["exam"] for r in exams})},
    }
    measured["complete"] = {
        e: {"of": len([r for r in lists if r["exam"] == e]),
            "complete": sum(1 for r in lists if r["exam"] == e and r["complete"]),
            "complete_and_lacking_a_true_item": sum(1 for r in lists if r["exam"] == e and r["complete"] and r["missed"])}
        for e in sorted({r["exam"] for r in lists})}
    measured["errors"] = [r for r in rows if "error" in r]
    true = {k: v for k, v in measured["key_places_by_list"].items() if k.startswith("user /")}
    measured["new_key_true_places"] = true
    measured["missed_by_exam"] = {
        e: {"key_items": sum(r["key"] for r in lists if r["exam"] == e),
            "in_the_answer": sum(r["key"] - r["missed"] for r in lists if r["exam"] == e),
            "missed": sum(r["missed"] for r in lists if r["exam"] == e),
            "missed_fall_in": dict(sum((collections.Counter(k for v in r["missed_fall_in"].values() for k in v)
                                        if r["exam"] != "exp3" else collections.Counter(r["missed_fall_in"])
                                        for r in lists if r["exam"] == e), collections.Counter())),
            "added": sum(r["added"] for r in lists if r["exam"] == e)}
        for e in sorted({r["exam"] for r in lists})}
    dump(os.path.join(Q, "measure.json"), measured)
    print(json.dumps(measured["median_remainder"], indent=1))
    print(json.dumps(measured["key_places_by_list"], indent=1))
    print(json.dumps(measured["complete"], indent=1))
    print(json.dumps(measured["missed_by_exam"], indent=1))
    print("rows", len(rows), "odd places", len(odd), "errors", len(measured["errors"]))


if __name__ == "__main__":
    {"warm": warm, "measure": measure}[sys.argv[1]]()
