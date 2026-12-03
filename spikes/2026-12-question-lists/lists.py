"""The three lists of the question-commands design (6.2), from a dump of a tree's names.

Throwaway. Reads what `dump/` wrote (every name of every definition with what the
engine says it is) and the tree's source files, and computes, for a target `T`:

- `users T`: the answer (definitions with a name the engine resolved to `T`), and over
  the places that write `T`'s name, narrowed as 6.2 says: elsewhere (resolved to
  something else) and the remainder (not settled);
- `uses T`: the same over the names `T` itself writes;
- `reach A B`: a shortest chain through the engine's edges, or the unresolved names on
  the way.

Each answer has the shape of 6.3.
"""
import ast
import bisect
import collections
import json
import os
import re

ORDINAL = re.compile(r"#\d+")
ITEMS = 50


def canon(address):
    """An address without the ordinal of a second part (a property's setter)."""
    return ORDINAL.sub("", address)


class Tree:
    def __init__(self, dump_path, src_root, at=None, not_covered=()):
        self.src_root = src_root
        self.not_covered = list(not_covered)  # (path, source root) of files the index lacks
        self.defs = []
        self.ids = collections.defaultdict(list)  # canonical address -> ids
        self.by_text = collections.defaultdict(list)
        self.by_file = collections.defaultdict(list)
        self.of_def = collections.defaultdict(list)
        self.used_by = collections.defaultdict(set)
        self.uses = collections.defaultdict(set)
        self.binds_text = collections.defaultdict(set)  # text -> files with a binding name
        self.binds_at = collections.defaultdict(set)  # file -> starts of binding names
        with open(dump_path) as f:
            for line in f:
                r = json.loads(line)
                kind = r["kind"]
                if kind == "meta":
                    self.meta = r
                elif kind == "def":
                    self.defs.append(r)
                    self.ids[canon(r["address"])].append(r["id"])
                else:
                    n = (
                        r["def"], r["file"], r["start"], r["end"], r["line"], r["text"],
                        r["before"], r["use"],
                        tuple(r.get("defs", ())) if r["use"] == "defs" else r.get("outside"),
                    )
                    if r["use"] == "binds":
                        self.binds_text[r["text"]].add(r["file"])
                        self.binds_at[r["file"]].add(r["start"])
                        self.by_file[r["file"]].append(n)
                        continue
                    self.by_text[r["text"]].append(n)
                    self.by_file[r["file"]].append(n)
                    self.of_def[r["def"]].append(n)
                    if r["use"] == "defs":
                        for d in n[8]:
                            self.used_by[d].add(r["def"])
                            self.uses[r["def"]].add(d)
        self.at = at or self.meta["commit"]
        self.starts = {}
        for path, names in self.by_file.items():
            names.sort(key=lambda n: n[2])
            self.starts[path] = [n[2] for n in names]
        self.files = sorted({d["file"] for d in self.defs})
        self._src = {}
        self._index = {}

    # -- sources ---------------------------------------------------------------------

    def source(self, path, root=None):
        key = (root or self.src_root, path)
        if key not in self._src:
            with open(os.path.join(key[0], path), "rb") as f:
                self._src[key] = f.read()
        return self._src[key]

    def index_of(self, path, root=None):
        """One pass over a file: the places of every name written as a bare name or
        after a dot, by text, as (start byte, line, after a dot); and what its imports
        rename (`from m import own as x`), by the name imported."""
        key = (root or self.src_root, path)
        if key not in self._index:
            src = self.source(path, root)
            try:
                tree = ast.parse(src)
            except (SyntaxError, ValueError):
                tree = None
            places, renamed = collections.defaultdict(set), collections.defaultdict(set)
            if tree is not None:
                line_starts = [0]
                for i, byte in enumerate(src):
                    if byte == 10:
                        line_starts.append(i + 1)
                for node in ast.walk(tree):
                    if isinstance(node, ast.Name):
                        places[node.id].add((line_starts[node.lineno - 1] + node.col_offset, node.lineno, False))
                    elif isinstance(node, ast.Attribute):
                        start = line_starts[node.end_lineno - 1] + node.end_col_offset - len(node.attr.encode())
                        places[node.attr].add((start, node.end_lineno, True))
                    elif isinstance(node, ast.ImportFrom):
                        for alias in node.names:
                            if alias.asname and alias.asname != alias.name:
                                renamed[alias.name].add(alias.asname)
            self._index[key] = ({k: sorted(v) for k, v in places.items()}, dict(renamed))
            self._src.pop(key, None)
        return self._index[key]

    def written(self, path, wanted, root=None):
        """Every place of the file where a name of `wanted` is written, outside import
        statements: (start byte, line, text, after a dot)."""
        places = self.index_of(path, root)[0]
        return sorted((start, line, text, dot) for text in wanted for start, line, dot in places.get(text, ()))

    def aliases(self, path, own):
        """The names an import of the file gives a name `own`."""
        return self.index_of(path)[1].get(own, set())

    # -- helpers ---------------------------------------------------------------------

    def address(self, def_id):
        return canon(self.defs[def_id]["address"])

    def owner_at(self, path, start):
        """The innermost definition of the file that holds the byte, by address."""
        best = None
        for d in self.defs_of_file(path):
            if d["start"] <= start < d["end"] and (best is None or d["end"] - d["start"] <= best["end"] - best["start"]):
                best = d
        return canon(best["address"]) if best else path

    def defs_of_file(self, path):
        if not hasattr(self, "_file_defs"):
            self._file_defs = collections.defaultdict(list)
            for d in self.defs:
                self._file_defs[d["file"]].append(d)
        return self._file_defs[path]

    def is_module(self, def_id):
        return ":" not in self.defs[def_id]["address"]

    def front(self, n):
        """The name that ends just before the separator in front of `n`, if any."""
        names, starts = self.by_file[n[1]], self.starts[n[1]]
        i = bisect.bisect_left(starts, n[2]) - 1
        if i >= 0 and names[i][3] == n[2] - 1:
            return names[i]
        return None

    # -- users -----------------------------------------------------------------------

    def target(self, address):
        ids = self.ids.get(address)
        if not ids:
            raise KeyError(address)
        return ids

    def kept(self, address, t_ids, n):
        """Whether the narrowing of 6.2 keeps this place for the target."""
        member = "." in address.split(":", 1)[1]
        after_dot = n[6] == "."
        if member:
            if after_dot:
                return True
            cls = self.defs[self.ids[address.rsplit(".", 1)[0]][0]]
            return n[1] == cls["file"] and cls["start"] <= n[2] < cls["end"]
        if not after_dot:
            return True
        front = self.front(n)
        if front is None:
            return True  # the index says nothing of what is in front
        use, what = front[7], front[8]
        if use in ("unresolved", "text", "binds"):
            return True
        if use == "defs":
            return any(self.is_module(d) for d in what)
        if use == "outside":
            return what.endswith("/__init__:") or what.endswith(":")
        return False  # a local

    def users(self, address, all_items=False, scope=None):
        """`scope`: directory prefixes; only places and users in files under them."""
        t_ids = set(self.target(address))
        spec = address.split(":", 1)[1]
        own = spec.rsplit(".", 1)[-1]
        member = "." in spec
        cls = self.defs[self.ids[address.rsplit(".", 1)[0]][0]] if member else None
        inside = (lambda path: any(path.startswith(p) for p in scope)) if scope else (lambda path: True)
        wanted = {own}
        if own in ("__init__", "__new__") and member:
            wanted.add(spec.rsplit(".", 2)[-2])
        # Names an import gives the target, file by file.
        alias_files = {}
        if not member:
            for path in self.binds_text.get(own, ()):
                extra = self.aliases(path, own) if inside(path) else None
                if extra:
                    alias_files[path] = extra
        candidates = []
        for text in wanted:
            candidates.extend(n for n in self.by_text.get(text, ()) if inside(n[1]))
        for path, extra in alias_files.items():
            for n in self.by_file[path]:
                if n[7] != "binds" and n[5] in extra:
                    candidates.append(n)
        elsewhere, remainder = collections.Counter(), []
        places = []  # where every written place went: (file, line, text, list, detail)
        seen = set()
        for n in candidates:
            seen.add((n[1], n[2]))
            if not self.kept(address, t_ids, n):
                places.append((n[1], n[4], n[5], "narrowed out", "", self.address(n[0])))
                continue
            use, what = n[7], n[8]
            if use == "defs" and t_ids & set(what):
                places.append((n[1], n[4], n[5], "answer", self.address(n[0]), self.address(n[0])))
            elif use == "defs":
                elsewhere[self.address(what[0])] += 1
                places.append((n[1], n[4], n[5], "elsewhere", self.address(what[0]), self.address(n[0])))
            elif use == "local":
                elsewhere["local"] += 1
                places.append((n[1], n[4], n[5], "elsewhere", "local", self.address(n[0])))
            elif use == "outside":
                elsewhere["outside"] += 1
                places.append((n[1], n[4], n[5], "elsewhere", "outside: " + what, self.address(n[0])))
            else:
                why = "unresolved" if use == "unresolved" else "in the repository, but no definition read"
                remainder.append({"in": self.address(n[0]), "file": n[1], "line": n[4], "text": n[5], "why": why})
                places.append((n[1], n[4], n[5], "remainder", why, self.address(n[0])))
        # Places the source writes and the engine has as no name of a definition.
        not_names = 0
        for path in self.files:
            if not inside(path):
                continue
            for start, line, text, after_dot in self.written(path, wanted | alias_files.get(path, set())):
                if (path, start) in seen or start in self.binds_at[path]:
                    continue
                if member and not after_dot and not (path == cls["file"] and cls["start"] <= start < cls["end"]):
                    continue
                not_names += 1
                remainder.append({"in": self.owner_at(path, start), "file": path, "line": line, "text": text,
                                  "why": "not a name the engine read"})
                places.append((path, line, text, "remainder", "not a name the engine read", self.owner_at(path, start)))
        # Files the index does not cover: every place there is not settled.
        for path, root in self.not_covered:
            if not inside(path):
                continue
            for start, line, text, after_dot in self.written(path, wanted, root):
                if member and not after_dot:
                    continue
                remainder.append({"in": path, "file": path, "line": line, "text": text, "why": "file not covered"})
                places.append((path, line, text, "remainder", "file not covered", path))
        # The answer is the engine's: every definition with a name resolved to the target,
        # under whatever text.
        users = set()
        for t in t_ids:
            users |= {d for d in self.used_by.get(t, set()) if inside(self.defs[d]["file"])}
        # A definition in one part that names itself is its own user; one in two parts
        # (a property and its setter) names itself only to declare the second.
        itself = len(t_ids) == 1 and bool(users & t_ids)
        answer = sorted({self.address(d) for d in users if d not in t_ids} | ({address} if itself else set()))
        remainder.sort(key=lambda r: (r["file"], r["line"], r["text"]))
        notes = []
        if own in ("__init__", "__new__") and member:
            notes.append("a class's __init__ is listed for a mention of the class")
        if scope:
            notes.append("only files under " + ", ".join(scope))
        self.last_places = places
        return self.shape("users", address, answer, remainder, elsewhere, notes, all_items,
                          extra={"answer_places": sum(1 for p in places if p[3] == "answer"), "not_names": not_names})

    # -- uses ------------------------------------------------------------------------

    def uses_of(self, address, all_items=False):
        t_ids = set(self.target(address))
        answer, outside = set(), set()
        elsewhere, remainder = collections.Counter(), []
        places = []
        for t in sorted(t_ids):
            for n in self.of_def[t]:
                use, what = n[7], n[8]
                places.append((n[1], n[4], n[5], use, [self.address(d) for d in what] if use == "defs" else what))
                if use == "defs":
                    for d in what:
                        if d not in t_ids:
                            answer.add(self.address(d))
                elif use == "local":
                    elsewhere["local"] += 1
                elif use == "outside":
                    elsewhere["outside"] += 1
                    outside.add(what)
                else:
                    why = "unresolved" if use == "unresolved" else "in the repository, but no definition read"
                    remainder.append({"in": address, "file": n[1], "line": n[4], "text": n[5], "why": why})
        self.last_places = places
        return self.shape("uses", address, sorted(answer), remainder, elsewhere, [], all_items,
                          extra={"outside": sorted(outside)})

    # -- reach -----------------------------------------------------------------------

    def reach(self, a, b):
        a_ids, b_ids = self.target(a), set(self.target(b))
        prev = {d: None for d in a_ids}
        queue = collections.deque(a_ids)
        found = None
        while queue:
            d = queue.popleft()
            if d in b_ids and prev[d] is not None:
                found = d
                break
            for u in sorted(self.uses.get(d, ())):
                if u not in prev:
                    prev[u] = d
                    queue.append(u)
        if found is None and b_ids & set(a_ids) and any(b_ids & self.uses.get(d, set()) for d in a_ids):
            found = next(iter(b_ids))
        own = b.split(":", 1)[1].rsplit(".", 1)[-1]
        if found is not None:
            chain, d = [], found
            while d is not None:
                chain.append(self.address(d))
                d = prev[d]
            chain.reverse()
            dedup = [chain[0]] + [c for i, c in enumerate(chain[1:]) if c != chain[i]]
            return self.shape("reach", f"{a} -> {b}", {"answer": "yes", "chain": dedup}, [], {}, [], True)
        unresolved, named = 0, []
        for d in prev:
            for n in self.of_def[d]:
                if n[7] in ("unresolved", "text"):
                    unresolved += 1
                    if n[5] == own:
                        named.append({"in": self.address(d), "file": n[1], "line": n[4], "text": n[5], "why": "unresolved"})
        out = self.shape("reach", f"{a} -> {b}", {"answer": "no", "chain": []}, named, {}, [], True)
        out["remainder"]["unresolved_names_on_the_way"] = unresolved
        out["remainder"]["definitions_reached"] = len(prev)
        return out

    # -- the shape of 6.3 ------------------------------------------------------------

    def shape(self, question, target, answer, remainder, elsewhere, notes, all_items, extra=None):
        out = {
            "question": question,
            "target": target,
            "at": self.at,
            "answer": answer,
            "complete": not remainder and not self.not_covered,
            "remainder": {"count": len(remainder), "items": remainder if all_items else remainder[:ITEMS]},
            "elsewhere": {"count": sum(elsewhere.values()),
                          "by": dict(sorted(elsewhere.items(), key=lambda kv: (-kv[1], kv[0])))},
            "files_not_read": len(self.not_covered),
            "not_covered": [
                "names not written (getattr, a value bound to another name by assignment)",
                "calls that reach an override at run time",
            ],
            "notes": notes,
        }
        if extra:
            out["measured"] = extra
        return out
