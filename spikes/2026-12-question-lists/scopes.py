"""Chooses, for each target of the new key, the directory its question is asked about.

By the text alone (Python's own parser, no engine): for each target name, the places
where the name is written after a dot, outside import statements, counted by directory
two levels deep (django/contrib/admin, tests/queries). The scope is the directory whose
count is closest to 35 among those with 20 to 60 places; ties go to the first by name.
A name with no such directory takes the directory closest to 35 among all. A directory
is not used for two targets. Usage: scopes.py TREE
"""
import ast, collections, json, os, sys

TARGETS = [
    "django/db/models/query.py:QuerySet.filter",
    "django/db/models/query.py:QuerySet.get",
    "django/db/models/query.py:QuerySet.exclude",
    "django/db/models/query.py:QuerySet.count",
    "django/db/models/query.py:QuerySet.first",
    "django/db/models/query.py:QuerySet.create",
    "django/db/models/query.py:QuerySet.update",
    "django/db/models/query.py:QuerySet.delete",
    "django/db/models/query.py:QuerySet.exists",
    "django/db/models/query.py:QuerySet.values",
    "django/db/models/query.py:QuerySet.all",
    "django/db/models/base.py:Model.save",
    "django/db/models/base.py:Model.full_clean",
    "django/forms/forms.py:BaseForm.is_valid",
    "django/forms/forms.py:BaseForm.add_error",
    "django/forms/forms.py:BaseForm.clean",
    "django/http/response.py:HttpResponseBase.close",
    "django/http/response.py:HttpResponse.write",
    "django/http/request.py:HttpRequest.read",
    "django/template/base.py:Template.render",
]

def main(root):
    counts = collections.defaultdict(collections.Counter)
    names = {t.rsplit(".", 1)[1] for t in TARGETS}
    defined = set()
    for dp, dn, fn in os.walk(root):
        dn[:] = sorted(d for d in dn if not d.startswith("."))
        for f in sorted(fn):
            if not f.endswith(".py"):
                continue
            path = os.path.join(dp, f)
            rel = os.path.relpath(path, root)
            try:
                tree = ast.parse(open(path, encoding="utf-8", errors="replace").read())
            except SyntaxError:
                continue
            parts = rel.split("/")
            scope = "/".join(parts[:3]) if parts[0] == "django" and len(parts) > 3 else "/".join(parts[:2])
            if not os.path.isdir(os.path.join(root, scope)):
                scope = os.path.dirname(rel)
            for node in ast.walk(tree):
                if isinstance(node, ast.Attribute) and node.attr in names:
                    counts[node.attr][scope] += 1
                if isinstance(node, ast.ClassDef):
                    for m in node.body:
                        if isinstance(m, (ast.FunctionDef, ast.AsyncFunctionDef)):
                            defined.add(f"{rel}:{node.name}.{m.name}")
    used, out = set(), []
    for t in TARGETS:
        assert t in defined, t
        name = t.rsplit(".", 1)[1]
        cands = [(abs(n - 35), s, n) for s, n in counts[name].items() if 20 <= n <= 60 and s not in used]
        if not cands:
            cands = [(abs(n - 35), s, n) for s, n in counts[name].items() if s not in used]
        cands.sort()
        _, scope, n = cands[0]
        used.add(scope)
        out.append({"target": t, "scope": scope + "/", "places": n, "places_in_tree": sum(counts[name].values())})
    json.dump(out, sys.stdout, indent=1)

main(sys.argv[1])
