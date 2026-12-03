# Spike: installing the pinned indexer from its lockfile

Behind section 2 of `docs/design/2026-12-03-setup-and-fail-loudly.md`.

`try/` holds the `package.json` and `package-lock.json` of the copy the measurements
were taken with (`spikes/2026-11-engine-m1/node`). In it:

```sh
npm ci --ignore-scripts --no-audit --no-fund
```

installs 61 packages in about a second with a warm npm cache, 69 MB on disk. No package
of the tree declares an install script. `node_modules/.bin/scip-python --version` says
`0.6.8`, and `montjoie diff 0.27.0 0.28.1` on httpx with that copy gives the same bytes
as with the measured one. `node_modules` is not committed.
