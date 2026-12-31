# The layers of a project

Status: approved by the owner, 31 December 2026. Nothing is built and there is no
plan yet. It records what the owner decided in conversation on 31 December 2026 and
the calls made around those decisions, which the owner confirmed the same day.

This note is about the layers of a project Leyline reads, as a map would draw them. It
is not about the layers of Leyline's own crates, which
`2026-12-25-monorepo-rules-part3-layers.md` covers.

## Why

A design for the map draws a project as horizontal bands, one per layer: what the
outside touches at the top, what is stored or shared at the bottom. The promise of the
picture is direction: a request runs down the map, and the effect of a change climbs
up it. In the mock-up each file's layer was assigned by hand, and each project had its
own names: "front door, client, messages, transports, shared" for a library; "screens,
components, client state, API, services, data" for a shop.

Leyline has no such fact. This note says what a layer is, where it comes from, and
what Leyline says when it does not know.

## What was measured

On httpx 0.28.1 (the corpus clone, read only), 31 December 2026, with the program
built from `7855a5a`: what each of its 1,310 Python definitions uses, folded to its 23
source files and the tests. Each file was given a depth from the uses, cycles folded
into one group, and the result was compared with the mock-up's six code bands over the
227 pairs of files the mock-up puts in different bands.

| order computed from | same way | opposite | tied |
|---|---|---|---|
| uses | 141 | 63 | 23 |
| uses and file imports | 131 | 45 | 51 |
| uses, imports, and "used by 40% of files is shared" | 139 | 37 | 51 |

- The ends agree: tests, then the entry points, then the client at the top; shared
  types at the bottom.
- Eight files that use each other fold into one group; six of them are exactly the
  mock-up's "messages".
- The middle does not agree. The mock-up puts transports below messages, following the
  path of a request; by uses they are above, since a transport builds and reads
  messages. In the mock-up's own order, of 4,158 links between files in different or
  the same band, 3,782 point down, 184 stay in a band and 192 point up; 158 of those
  go from transports up to messages.
- The two added rules did not help. Imports place the files that only re-export, but
  join the entry points and the client into one cycle of six files. The "shared" rule
  picks the two files everything uses, which the mock-up calls messages.

The imports were read with Python's own parser, since Leyline does not record an
import line as a use.

So the order can be computed roughly, and the bands cannot. "Messages" and "shared"
are roles, and the uses do not tell them apart.

## What a layer is

A layer is what the people of a project intend a file to be for, and where they intend
it to sit in the order of who uses whom. It is intent, so it is known only when it is
written. A layer that is not written is not known, and Leyline says so and does not
guess.

## Goals

- A project states its layers in one short file, committed with the code.
- Every reader of the fact (a map, the command line, an agent) gets the same answer
  from the engine.
- A project that has stated nothing still gets an order, marked as computed.
- The stated order is checked against the uses, and what runs against it is shown.

## Not in this note

- How the map looks. The look of the city is the owner's and is not designed here.
- Flows (named paths through the code), which the mock-up also draws.
- Links across languages, such as a browser call to a server route.
- A layer for one definition apart from its file.
- Any command that calls a model.

## What would make this a failure

- A band with a role name that nobody wrote.
- A map that changes between two runs on the same commit.
- A file silently put in a layer by a rule the project did not state.
- A project that must write the file before the map shows anything.

## Approaches

1. **Compute the layers.** No setup, and the same for every project. The measurement
   above shows the limit: the order is rough and the roles are not there. Rejected as
   the source of named bands; kept as what is shown when nothing is stated.
2. **Guess from conventions** (a folder called `models`, a file called `routes`). Works
   for the frameworks it knows and is wrong without notice elsewhere. It also needs
   knowledge of each language in the engine. Rejected.
3. **A model assigns layers when the map is drawn.** Gives names at once, but the
   answer is not intent, is not reviewed, and can differ from run to run. Rejected.
4. **The project declares its layers in a file; computed depth is the fallback.**
   Chosen by the owner on 31 December 2026. A model may draft the file; only the
   committed file counts.

## The design

### The file

`.leyline/layers` at the root of the working tree, beside `.leyline/ignore`. It lists
the layers from top to bottom. Each layer has a name and the paths that belong to it,
as patterns in the syntax `.leyline/ignore` already uses. A sketch, for httpx; the
exact syntax is left open below.

```
tests         tests/
front door    httpx/__init__.py  httpx/__version__.py  httpx/_api.py  httpx/_main.py
client        httpx/_client.py  httpx/_auth.py
messages      httpx/_models.py  httpx/_urls.py  httpx/_urlparse.py  httpx/_content.py
              httpx/_decoders.py  httpx/_multipart.py
transports    httpx/_transports/  httpx/_config.py
shared *      httpx/_types.py  httpx/_utils.py  httpx/_exceptions.py  httpx/_status_codes.py
docs          docs/  *.md  pyproject.toml
```

- A layer is given to a file. Every definition in the file has the file's layer.
- When a file matches patterns of two layers, the first layer in the file wins, so a
  line for one file can stand above a line for its folder.
- One or more layers may be marked as shared: usable from any layer. A use of a shared
  layer never counts as running against the order.
- A layer may carry a one-line note saying what it is for, which a map can show.
- The file is read at the revision asked about, like the code, so the layers of an old
  commit are the ones that commit stated.

### The three states of a file

| state | when | what is said |
|---|---|---|
| declared | the file matches a layer | the layer's name and its place in the order |
| not placed | `.leyline/layers` exists and no pattern matches | "not placed", in a band of its own |
| not declared | there is no `.leyline/layers` | a computed depth, marked as computed, with no name |

Files Leyline does not follow keep that state as today; a declaration may still place
them, as the `docs` line above does.

### The computed order

When nothing is declared: fold the files that use each other into one group, then give
each group its distance from the top, the top being what nothing else uses. The bands
are cut where the depth changes. They carry no role names; a client may label a band
by the folder or files that fill it. The answer says it is computed, and says how many
names were not settled, as `uses` does today.

Imports are not added and no "shared" rule is applied; the measurement gives no reason
to.

### Checking the declaration

With a declaration, each settled use between two files is one of: down (to a lower
layer), within a layer, to a shared layer, or up. Uses that point up are reported, with
the place each is written. They are findings and nothing fails: either the code runs
against the intent, or the declaration is wrong.

### Who owns the fact

The engine. The layer of a file, the order of the layers, the state of each file and
the uses that point up are answers the engine gives, as text and as JSON. A map reads
them and decides nothing itself.

### A model's part

A model may draft `.leyline/layers` for a person to correct, working from what the
engine already answers: the computed order, the groups of files that use each other,
the folders, and the files most used. The draft is a suggestion. It becomes the
project's layers when a person commits it. The engine never calls a model, and no
answer depends on one.

## How it is proven

- With the sketch above as httpx's file, every file of httpx is declared or "not
  placed", and the uses that point up are listed with their places.
- With no file, two runs on the same commit give the same computed order.
- A file matching two layers gets the first.
- Removing one line from the file moves its files to "not placed" and changes nothing
  else.

## Left to the builder

- The exact syntax of `.leyline/layers`, within what is fixed above.
- The names of the commands or options that give these answers.
- How a group of files that use each other is shown in the computed order.

## Calls made in this design

The owner decided: layers are declared intent and unwritten means unknown; computed
depth is the fallback; the file places files by path pattern; a model may help write
it. The rest were calls made here; the owner confirmed all eight on 31 December 2026.

1. The file is `.leyline/layers`.
2. A layer can be marked shared, and uses of it never count as upward.
3. The first matching layer wins.
4. Uses that point up are reported and nothing fails.
5. The engine owns the fact; a map only reads it.
6. With a file present, an unmatched file is "not placed" and is not given a computed
   depth.
7. The layers file is read at the revision asked about.
8. The computed order uses settled uses only: no imports, no "shared" rule.

## Known after this

- A declaration for a project in two languages (a browser client and a server) orders
  layers that the uses do not connect; the check has nothing to say across that gap
  until Leyline links languages.
- Whether the map's order should follow uses or the path of a request is the
  project's to state. The check measures uses only, so a project that orders by
  request path, as the mock-up did for transports, will see those uses reported as
  upward unless it reorders or marks a layer shared.
