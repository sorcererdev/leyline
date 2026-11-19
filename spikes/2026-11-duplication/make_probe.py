"""Writes the probe tree of planted copies and decoys (design section 8, plan Task 1).

Run once: `python3 -I make_probe.py`. The tree it wrote is committed beside it as
`probe/`; the tree, not this script, is what the tests read. Nothing in the tree is
meant to run.

Long functions are built from statements drawn from one pool. Statement `n` of the pool
is always the same text, and two statements of the pool differ in structure, not only
in names, so that "a different statement" is different once names and values are
blanked.
"""

import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "probe")

NAMES = ["rows", "factor", "limit", "state", "cache", "index", "width", "batch",
         "queue", "total", "label", "offset", "cursor", "window", "source", "target"]
ATTRS = ["size", "items", "head", "rate", "kind", "depth", "span", "owner"]
FUNCS = ["scale", "merge", "clamp", "probe", "fold", "pick", "weigh", "trim"]
BIN = ["+", "-", "*", "/", "//", "%", "**", "&", "|", "^", "<<", ">>"]
CMP = ["<", ">", "<=", ">=", "==", "!=", "in", "not in", "is", "is not"]


def expr(r, depth):
    """A random expression. Values stay rarer than names."""
    kinds = ["name", "name", "attr", "sub", "num", "str"]
    if depth > 0:
        kinds += ["bin", "bin", "call", "call", "cmp", "list", "cond", "neg", "tuple", "kw"]
    k = r.choice(kinds)
    if k == "name":
        return r.choice(NAMES)
    if k == "attr":
        return f"{r.choice(NAMES)}.{r.choice(ATTRS)}"
    if k == "sub":
        return f"{r.choice(NAMES)}[{expr(r, 0)}]"
    if k == "num":
        return str(r.randrange(2, 99))
    if k == "str":
        return '"' + r.choice(["north", "south", "east", "west", "open", "held"]) + '"'
    if k == "bin":
        return f"({expr(r, depth - 1)} {r.choice(BIN)} {expr(r, depth - 1)})"
    if k == "cmp":
        return f"({expr(r, depth - 1)} {r.choice(CMP)} {expr(r, depth - 1)})"
    if k == "call":
        args = ", ".join(expr(r, depth - 1) for _ in range(r.randrange(1, 4)))
        return f"{r.choice(FUNCS)}({args})"
    if k == "kw":
        return f"{r.choice(FUNCS)}({expr(r, depth - 1)}, {r.choice(ATTRS)}={expr(r, depth - 1)})"
    if k == "list":
        return "[" + ", ".join(expr(r, depth - 1) for _ in range(r.randrange(2, 4))) + "]"
    if k == "tuple":
        return "(" + ", ".join(expr(r, depth - 1) for _ in range(2)) + ")"
    if k == "neg":
        return f"(not {expr(r, depth - 1)})"
    return f"({expr(r, depth - 1)} if {expr(r, depth - 1)} else {expr(r, depth - 1)})"


def statement(n):
    """Statement `n` of the pool: one top-level statement, at four spaces."""
    r = random.Random(7919 * n + 13)
    shape = n % 8
    v, w = r.choice(NAMES), r.choice(NAMES)
    e1, e2, e3 = expr(r, 2), expr(r, 2), expr(r, 1)
    if shape == 0:
        return f"    {v} = {e1}"
    if shape == 1:
        return f"    {v} {r.choice(BIN)}= {e1}"
    if shape == 2:
        return f"    if {e1}:\n        {v} = {e2}"
    if shape == 3:
        return f"    {v}, {w} = {e1}, {e2}"
    if shape == 4:
        return f"    for {w} in {e1}:\n        {v}.{r.choice(ATTRS)} = {e2}"
    if shape == 5:
        return f"    {r.choice(NAMES)}.{r.choice(ATTRS)}({e1}, {e3})"
    if shape == 6:
        return f"    assert {e1}, {e3}"
    return f"    while {e3}:\n        {v} = {e1}\n        break"


def function(name, numbers, extra=(), prefix="def", after=()):
    """`name` with the pool's statements `numbers`. `extra` maps a position to a line
    put before the statement there; `after` are lines put last, before the return."""
    lines = [f"{prefix} {name}(rows, factor, limit, state, cache):"]
    for at, n in enumerate(numbers):
        for line in dict(extra).get(at, ()):
            lines.append("    " + line)
        lines.append(statement(n))
    for line in after:
        lines.append("    " + line)
    lines.append("    return state")
    return "\n".join(lines) + "\n"


def write(path, text):
    full = os.path.join(ROOT, path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    with open(full, "w", encoding="utf-8") as f:
        f.write(text)


def span(a, b):
    return list(range(a, b))


FILES = {}

# -- identical: a verbatim copy
MERGE = '''def merge_rows(left, right, key):
    merged = {}
    for row in left:
        merged[row[key]] = dict(row)
    for row in right:
        found = merged.get(row[key])
        if found is None:
            merged[row[key]] = dict(row)
        else:
            found.update(row)
    return [merged[k] for k in sorted(merged)]
'''
FILES["src/verbatim_a.py"] = MERGE
FILES["src/verbatim_b.py"] = MERGE

# -- names: every name changed
FILES["src/renamed_a.py"] = '''def total_price(orders, tax):
    amount = 0
    for order in orders:
        if order.cancelled:
            continue
        amount += order.price * order.count
    return amount + amount * tax
'''
FILES["src/renamed_b.py"] = '''def sum_weight(parcels, margin):
    grams = 0
    for parcel in parcels:
        if parcel.returned:
            continue
        grams += parcel.mass * parcel.pieces
    return grams + grams * margin
'''

# -- values: a string and a number changed, nothing else
FILES["src/valued_a.py"] = '''def greet(user, visits):
    if visits > 3:
        return "Welcome back, " + user.name
    if user.name is None:
        return "Hello, stranger"
    return "Hello, " + user.name
'''
FILES["src/valued_b.py"] = '''def greet(user, visits):
    if visits > 10:
        return "Good to see you again, " + user.name
    if user.name is None:
        return "Hi there"
    return "Hi, " + user.name
'''

# -- a class copied with its methods renamed: one family of the classes
FILES["src/klass_a.py"] = '''class Ledger:
    def __init__(self, owner):
        self.owner = owner
        self.entries = []
        self.closed = False

    def post(self, amount, memo):
        if self.closed:
            raise ValueError(memo)
        self.entries.append((amount, memo))
        return len(self.entries)

    def balance(self):
        total = 0
        for amount, memo in self.entries:
            total += amount
        return total
'''
FILES["src/klass_b.py"] = '''class Journal:
    def __init__(self, author):
        self.author = author
        self.notes = []
        self.sealed = False

    def record(self, weight, title):
        if self.sealed:
            raise ValueError(title)
        self.notes.append((weight, title))
        return len(self.notes)

    def weight(self):
        heavy = 0
        for weight, title in self.notes:
            heavy += weight
        return heavy
'''

# -- the same class with its methods in another order: alike, not exact
QUEUE_PUSH = '''    def push(self, item, urgent):
        if urgent:
            self.items.insert(0, item)
        else:
            self.items.append(item)
        self.pushed += 1
        return len(self.items)
'''
QUEUE_POP = '''    def pop(self, default):
        if not self.items:
            return default
        self.popped += 1
        head = self.items[0]
        del self.items[0]
        return head
'''
QUEUE_DRAIN = '''    def drain(self, limit):
        taken = []
        while self.items and len(taken) < limit:
            taken.append(self.pop(None))
        return taken
'''
QUEUE_HEAD = '''class Queue:
    def __init__(self, name):
        self.name = name
        self.items = []
        self.pushed = 0
        self.popped = 0

'''
FILES["src/order_a.py"] = QUEUE_HEAD + QUEUE_PUSH + "\n" + QUEUE_POP + "\n" + QUEUE_DRAIN
FILES["src/order_b.py"] = QUEUE_HEAD + QUEUE_DRAIN + "\n" + QUEUE_PUSH + "\n" + QUEUE_POP

# -- alike: three short statements added to thirty
FILES["src/added_a.py"] = function("load_east", span(0, 30))
FILES["src/added_b.py"] = function(
    "load_west", span(0, 30),
    extra={5: ["cursor += 1"], 15: ["window = None"], 25: ["queue.clear()"]})

# -- alike: one statement removed and one changed
FILES["src/changed_a.py"] = function("sync_north", span(30, 60))
SHORTEST = sorted(span(30, 60), key=lambda n: (len(statement(n)), n))[:2]
FILES["src/changed_b.py"] = function(
    "sync_south",
    [290 if n == SHORTEST[1] else n for n in span(30, 60) if n != SHORTEST[0]])

# -- alike: the async form of a function
TWIN = span(60, 90)
FILES["src/twin_sync.py"] = function(
    "fetch_all", TWIN,
    extra={0: ["found = source.read(limit)"], 6: ["target.write(found)"],
           12: ["state = source.poll(cursor)"], 18: ["cache = target.flush()"],
           24: ["source.close()"]})
FILES["src/twin_async.py"] = function(
    "fetch_all", TWIN, prefix="async def",
    extra={0: ["found = await source.read(limit)"], 6: ["await target.write(found)"],
           12: ["state = await source.poll(cursor)"], 18: ["cache = await target.flush()"],
           24: ["await source.close()"]})

# -- not together: half the statements different
FILES["src/half_a.py"] = function("report_sales", span(100, 130))
FILES["src/half_b.py"] = function("report_stock", span(100, 115) + span(130, 145))

# -- a chain: the first and the last share a third
FILES["src/chain_a.py"] = function("step_one", span(150, 180))
FILES["src/chain_b.py"] = function("step_two", span(150, 170) + span(180, 190))
FILES["src/chain_c.py"] = function("step_three", span(150, 160) + span(180, 200))

# -- not the values level: a flag, a bytes literal, an interpolated expression
FILES["src/flag_a.py"] = function("run_job", span(200, 230), after=["state.ready = True"])
FILES["src/flag_b.py"] = function("run_job", span(200, 230), after=["state.ready = False"])
FILES["src/bytes_a.py"] = function("encode_frame", span(230, 260), after=['state.marker = b"frame"'])
FILES["src/bytes_b.py"] = function("encode_frame", span(230, 260), after=['state.marker = "frame"'])
FILES["src/interp_a.py"] = function(
    "describe", span(260, 290), after=['state.note = f"user {state.name}"'])
FILES["src/interp_b.py"] = function(
    "describe", span(260, 290), after=['state.note = f"user {state.email.lower()}"'])

# -- an exact set inside an alike family: two that differ in a value, a third with lines added
FILES["src/inside_a.py"] = function("export_rows", span(300, 330), after=['state.format = "csv"'])
FILES["src/inside_b.py"] = function("export_rows", span(300, 330), after=['state.format = "tsv"'])
FILES["src/inside_c.py"] = function(
    "export_table", span(300, 330), after=['state.format = "csv"'],
    extra={4: ["cursor += 1"], 14: ["window = None"], 24: ["queue.clear()"]})

# -- the values level: an empty string against a full one
FILES["src/empty_a.py"] = '''def join_parts(parts, strict):
    separator = ""
    kept = [part for part in parts if part or strict]
    if not kept:
        return None
    return separator.join(str(part) for part in kept)
'''
FILES["src/empty_b.py"] = FILES["src/empty_a.py"].replace('separator = ""', 'separator = ", "')

# -- names: a function that calls itself, copied under another name
FILES["src/recur_a.py"] = '''def walk_tree(node, depth, seen):
    if node is None or node in seen:
        return depth
    seen.add(node)
    deepest = depth
    for child in node.children:
        deepest = max(deepest, walk_tree(child, depth + 1, seen))
    return deepest
'''
FILES["src/recur_b.py"] = '''def visit_node(item, level, done):
    if item is None or item in done:
        return level
    done.add(item)
    lowest = level
    for part in item.parts:
        lowest = max(lowest, visit_node(part, level + 1, done))
    return lowest
'''

# -- not together: set-up that two tools share only because the library asks for it
FILES["src/cli_a.py"] = '''def add_arguments(parser):
    parser.add_argument("--dry-run", action="store_true", help="change nothing")
    parser.add_argument("--verbose", action="store_true", help="say more")
    parser.add_argument("--force", action="store_true", help="skip the check")
    parser.add_argument("--quiet", action="store_true", help="say nothing")
    return parser
'''
FILES["src/cli_b.py"] = '''def add_arguments(parser):
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("path", nargs="?", type=str)
    group.add_argument("--from-file", dest="listing", metavar="FILE")
    parser.add_argument("--since", type=parse_date, default=None)
    parser.add_argument("--limit", type=int, default=100, choices=range(1, 1000))
    parser.set_defaults(handler=run_import, retries=3)
    return group
'''

# -- data: tables of one shape with other values are not copies; equal ones are
FILES["src/table_a.py"] = '''RATES = {
    "north": 12, "south": 15, "east": 9, "west": 21,
    "centre": 30, "coast": 18, "hills": 7, "plain": 11,
}
'''
FILES["src/table_b.py"] = '''LIMITS = {
    "small": 100, "medium": 250, "large": 900, "huge": 5000,
    "tiny": 10, "wide": 640, "tall": 480, "deep": 64,
}
'''
FILES["src/table_c.py"] = FILES["src/table_a.py"]
FILES["src/words_a.py"] = '''COLOURS = [
    "red", "green", "blue", "black", "white", "grey", "brown", "pink",
    "orange", "purple", "yellow", "cyan",
]
'''
FILES["src/words_b.py"] = '''FRUITS = [
    "apple", "pear", "plum", "cherry", "peach", "fig", "grape", "lime",
    "lemon", "melon", "mango", "quince",
]
'''
FILES["src/nums_a.py"] = '''PRIMES = [
    2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53,
]
'''
FILES["src/nums_b.py"] = '''SQUARES = [
    1, 4, 9, 16, 25, 36, 49, 64, 81, 100, 121, 144, 169, 196, 225, 256,
]
'''

# -- under the floor: equal and not listed
FILES["src/tiny_a.py"] = "def ident(x):\n    return x\n"
FILES["src/tiny_b.py"] = "def ident(x):\n    return x\n"

# -- where a family is reported
NORMALISE = '''def normalise(text, width):
    words = text.split()
    lines = []
    line = ""
    for word in words:
        if len(line) + len(word) + 1 > width:
            lines.append(line)
            line = word
        else:
            line = (line + " " + word).strip()
    lines.append(line)
    return lines
'''
FILES["src/helper.py"] = NORMALISE
FILES["tests/test_helper.py"] = NORMALISE
ROUNDTRIP = '''def test_roundtrip():
    original = {"name": "probe", "size": 3, "tags": ["a", "b"]}
    packed = pack(original)
    assert isinstance(packed, bytes)
    restored = unpack(packed)
    assert restored == original
    assert restored is not original
'''
FILES["tests/test_one.py"] = ROUNDTRIP
FILES["tests/test_two.py"] = ROUNDTRIP

# -- the second language: the names level and the values level
FILES["hs/NamesA.hs"] = '''module NamesA where

total :: [Int] -> Int -> Int
total prices tax =
  let base = foldr (+) 0 prices
      extra = base * tax `div` 100
   in if base > 1000 then base + extra else base
'''
FILES["hs/NamesB.hs"] = '''module NamesB where

summed :: [Int] -> Int -> Int
summed weights margin =
  let whole = foldr (+) 0 weights
      spare = whole * margin `div` 100
   in if whole > 1000 then whole + spare else whole
'''
FILES["hs/ValuesA.hs"] = '''module ValuesA where

greeting :: String -> Int -> String
greeting name visits =
  if visits > 3
    then "Welcome back, " ++ name ++ "!"
    else "Hello, " ++ name ++ "."
'''
FILES["hs/ValuesB.hs"] = '''module ValuesB where

greeting :: String -> Int -> String
greeting name visits =
  if visits > 10
    then "Good to see you, " ++ name ++ "?"
    else "Hi, " ++ name ++ ";"
'''

if __name__ == "__main__":
    for path, text in sorted(FILES.items()):
        write(path, text)
    print(f"wrote {len(FILES)} files under {ROOT}")
