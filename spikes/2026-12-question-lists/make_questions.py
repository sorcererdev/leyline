"""Writes the twenty questions of the new key (question-commands design, section 8).

Targets with common names, on Django 5.1, each asked about one or two directories
chosen from counts of the text alone (scopes.py prints them), before anything of the
engine was looked at. The wording follows the Django exam's "who uses" questions, with
the scope and two rules added: what a manager's method counts as, and (since the
design's amendment of 4 December) that a parameter or variable holding the definition
is another name.
Usage: make_questions.py > questions.json
"""
import json, sys

Q = "django/db/models/query.py:QuerySet."
ROWS = [
    (Q + "filter", ["tests/delete/"]),
    (Q + "get", ["tests/basic/"]),
    (Q + "exclude", ["tests/gis_tests/"]),
    (Q + "count", ["tests/bulk_create/"]),
    (Q + "first", ["tests/annotations/"]),
    (Q + "create", ["tests/ordering/"]),
    (Q + "update", ["tests/update/"]),
    (Q + "delete", ["tests/file_storage/"]),
    (Q + "exists", ["tests/migrations/"]),
    (Q + "values", ["tests/nested_foreign_keys/"]),
    (Q + "all", ["tests/many_to_one/"]),
    ("django/db/models/base.py:Model.save", ["tests/force_insert_update/"]),
    ("django/db/models/base.py:Model.full_clean", ["tests/model_fields/"]),
    ("django/forms/forms.py:BaseForm.is_valid", ["tests/model_formsets_regress/"]),
    ("django/forms/forms.py:BaseForm.has_changed", ["django/forms/"]),
    ("django/forms/forms.py:BaseForm.clean", ["tests/model_forms/"]),
    ("django/http/response.py:HttpResponseBase.close", ["django/core/handlers/", "django/test/"]),
    ("django/http/response.py:HttpResponse.write", ["tests/file_uploads/"]),
    ("django/http/request.py:HttpRequest.read", ["tests/requests_tests/", "django/http/"]),
    ("django/template/base.py:Template.render", ["django/template/", "django/views/"]),
]

PREAMBLE = (
    "This is about Django in a git clone checked out at the tag 5.1 (commit 373cb303); all "
    "paths are relative to the repository root, and the tests/ directory counts as code. An "
    "address names a definition: `path/from/repo/root.py:name` for a top-level function, "
    "class or module-level constant, `path.py:Class.method` for a method (a property counts "
    "as a method; a class nested directly in a class is `path.py:Outer.Inner`), and the bare "
    "path for a module. A user of a definition is the innermost function, method, class or "
    "module-level constant whose own code writes a name that refers to it (a call, a mention, "
    "a subclass list, a decorator, an annotation, a default value); code at a module's top "
    "level outside any definition counts as the module (bare path); importing is not using; a "
    "nested function, or a class defined inside a function, counts for its enclosing function. "
    "A name 'refers to' a definition only if, after following imports, re-exports, local "
    "variables and the receiver object's class, it really denotes that definition; a mere "
    "text match with another definition of the same name does not count. A parameter or a "
    "variable that holds the definition is another name, even when it is spelled the same: "
    "when a function receives `response.close` as its parameter `close` and calls it, the "
    "reference is where `response.close` is written to be passed, and the function that only "
    "calls the parameter is not a user. A method is the one "
    "of the class that actually defines it: a call on an object whose class, or a class "
    "between it and the target's, writes its own method of that name is not a reference to "
    "the target, and a `super()` call is a reference to the method it reaches. Django's "
    "managers take their methods from QuerySet when the program starts: a call of such a "
    "method on a manager (`Model.objects.filter(...)`, a related manager, a custom manager "
    "that writes no method of that name itself) counts as a reference to the QuerySet method "
    "of that name, and so does a call on a queryset that such a call returns. A method the "
    "manager classes write themselves is not taken from QuerySet: `BaseManager` in "
    "`django/db/models/manager.py` writes its own `all`, so `.all()` called on a manager "
    "refers to that method and not to `QuerySet.all`. "
)

def scope_words(scopes):
    quoted = [f"`{s}`" for s in scopes]
    return quoted[0] if len(quoted) == 1 else " or ".join(quoted)

out = []
for i, (target, scopes) in enumerate(ROWS, 1):
    out.append({
        "id": f"K{i:02}",
        "kind": "scoped-users",
        "target": target,
        "scope": scopes,
        "question": PREAMBLE + (
            f"Question: Which definitions in files under {scope_words(scopes)} "
            f"(sub-directories included) reference `{target}` directly, i.e. what are its "
            "users there? Include the definition itself if it references itself. Answer with a "
            "JSON list of addresses, sorted in ascending string order, each listed once; "
            "answer [] if there is none."
        ),
    })
json.dump(out, sys.stdout, indent=1)
sys.stdout.write("\n")
