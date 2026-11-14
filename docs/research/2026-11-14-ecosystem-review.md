# Ecosystem review, 14 November 2026

What changed in Olifant, Durandal and Alder since the plan was written on 8 October, and
what that means for `docs/PLAN.md`. Read from fresh clones: olifant at `ea15e11`
(2026-11-13), durandal.nvim and durandal-vscode at their 2026-11-13/14 heads, and the four
Alder repos at their 2026-11-14 heads.

## Olifant

- **Size and direction.** About 36k library lines, up from 15k. Most new work moved deeper
  into the editor:
  - a TDD loop (test, stub, mutate, survivors), from 12 to 18 October;
  - conjure, steered drafting of a unit's body, from 22 to 24 October;
  - plans, from 25 October to 13 November (the largest theme).
- **Plans overlap Montjoie.** Plans are Markdown files under `plans/`. They hold claims,
  questions and steps, with `@path:Unit` anchors, content fingerprints, ghost blocks,
  branch-scoped sections, and AI errands that run `claude -p`. This is the same ground as
  Montjoie's plan mode and branch plans.
- **Languages are data, and tree-sitter is in process.** Languages are defined as data in
  `library/languages/` (elm, haskell, python, rust), with toolchain presets. The
  tree-sitter runtime is linked through `cbits/`, grammars are loaded with `dlopen`, and
  `library/queries/<lang>/{tags,textobjects,imports}.scm` ships for each language. ast-grep
  is still used for rules.
- **Unchanged:**
  - The project model has had no commits to `src/Olifant/ProjectModel.hs` since 8 October.
    Elements carry `{id, kind, name, path, line}` and are mostly one per file. The book
    still says "Nothing draws the model yet."
  - There is no symbol table, no references, and no call graph; `callersOf` is still a
    text search.
  - `olifant lsp` runs over stdio only, with one client.
- **None of the section 32.6 hooks exist.** There is no `olifant model --json`, no element
  ranges, no `modelChanged` or `planPreview` notifications, no `[view]` table, no doctor
  check for a view server, and no `GraphQuery`. Montjoie is not mentioned anywhere.
  `olifant check --json` does exist and gives findings with ranges, without an editor.
- **Packs:** elm, olifant-dev, python-htmx, python-strangler, rails, redwood, rust-htmx.
  Only four have a `model.toml`. Redwood has one generator, no language adapter and no
  model, so "TypeScript through Redwood" is weak. olifant-dev's model has only `covers`
  relations.

## Durandal

- **durandal.nvim** is about 7.7k lines of Lua, still private, and a thin client of
  `olifant lsp` with 28 custom methods. Its bulk is now the TDD commands, the pause window
  (`pause.lua`, 1.6k lines) and plans (`plans.lua`, 1.2k lines). Neither the Neovim nor
  the VS Code client has a bridge, a fly-to or jump API, an `on_lines` forward, or "show on
  map". Both read `olifant/model` only for its `migration` field.
- **durandal-vscode** is about 11.5k lines of TypeScript, built 6 to 14 November, with
  feature parity with nvim. v0.1.0 is being prepared, and it will be public.
  - It has one webview, the pause/review panel. The extension holds the model and the page
    renders a typed `View`, using typed messages, a strict CSP and an esbuild bundle. That
    is the same split as plan section 19.
  - Its spec limits webviews to surfaces with "live multi-part state and its own key
    handling". A city qualifies, but would need a spec amendment or a separate extension.
  - `activate()` returns an `Api` with a generic `server.request`. It exists for tests and
    is not documented as public.
- **The two clients share no code.** The shared layer is the `olifant lsp` protocol, and
  client code is ported or copied, not packaged. The VS Code spec notes that its author
  works in Neovim and won't use VS Code daily.

## Alder

- **What it is.** A separate project: a strict, Elm-inspired functional language for
  server-rendered web apps. The compiler is written in Go and builds single binaries with
  SQLite inside. Versions: v0.1.0 on 17 October and v0.2.0 on 11 November. It shares no
  code with Olifant or Durandal, and Olifant has no Alder pack yet.
- **Same architecture as Durandal.** `alder lsp` does the work, and alder.nvim and
  alder-vscode are thin clients. alder.nvim copied its UI from durandal.nvim, and
  durandal-vscode copied its tooling from alder-vscode.
- **Reusable for Montjoie:**
  - `alder-ui`: framework-free, light-DOM web components with shadcn-style tokens. It
    fits Montjoie's panels and chrome, but not the canvas.
  - `GET /_dev/map.json` and `alder routes --json`: a framework model in the same shape as
    `olifant/model`.
  - Conventions: the "footer shows the real command" TUI pattern, `--json` on everything,
    health commands, and a spec-then-plan doc for every milestone.

## Where the plan is now out of date

| Plan says | Now |
|---|---|
| §2 "Not a VS Code extension" | The family now ships VS Code clients for everything. A webview panel can host the city |
| §32.1–32.2 "Durandal is Neovim" | Neovim and VS Code have parity. The bridge would be needed twice |
| §32.1 Olifant parses through the ast-grep CLI | tree-sitter is linked in process; grammars and `tags.scm` could be shared |
| §16.4, §32.4 `.montjoie/` plans and branch plans | Olifant's `plans/*.md` covers this. Montjoie should draw Olifant plans, not define its own format |
| §32.4 TypeScript third, through Redwood | There is no TypeScript language or model in Olifant |
| §33 Olifant's tallest buildings, file counts, model relations | `Lsp.hs` 2.5k, `Cli.hs` 1.6k, `Server/Conjure.hs` 1.6k; 218 `.hs` files; olifant-dev declares only `covers` |
| §32.6 hooks | None started |

Still true: the conventions mapping (rules, `[check]`, recognition), generator plans as
the first ghosts (`olifant/plan`, `olifant/preview`), the model vocabulary and ids, and
the stdio single-client constraint.
