# Lang198x PasmoNext browser analysis

`@lang198x/lsp-web` runs the shared Lang198x PasmoNext 0.1.3 analysis in a browser or worker. It can explain a build error alongside the original assembler message and provide instruction help for classified tokens.

```js
import init, { inspect_pasmonext } from '@lang198x/lsp-web';

await init();
const result = JSON.parse(inspect_pasmonext(JSON.stringify({
  revision: 1,
  files: [
    { uri: 'main.asm', revision: 1, text: ' call entry\n include "assets.inc"\n' },
    { uri: 'assets.inc', revision: 1, text: 'entry: ret\n' },
  ],
})));
```

The request takes a revision for the entire project and a snapshot of each editable file. Optionally supply `report: { revision, diagnostics }` from assembly of the same snapshot. Each diagnostic has `code`, `message` and optionally a `location` pair of source URI and one-based line. Map positions from flattened assembly back to the actual source files first. Keep the assembler’s complete original response in the host for build status, byte output and source positions it alone can provide.

The result has the project `revision`, per-file `files`, and `assembly`. Each file returns its URI and revision with `diagnostics`, `symbols` and `hovers`. Positions are half-open UTF-8 byte ranges `{ start, end }`. Hover results include `syntax`, `summary`, `appliesTo` and `reference`. The `assembly` array returns original codes, messages and locations alongside optional `bytes` ranges and an `explanation`. A current empty report returns an empty array. An absent or stale report returns `null`. Invalid requests return `undefined`.

Build from the repository root with `wasm-pack build web --target web --scope lang198x --out-dir ../target/lsp-web --release --locked`. CI exercises the built package.

For the first npm publish, publish `v0.1.0` as a GitHub prerelease. The Browser package workflow builds, tests and attaches the `lsp-web-npm-package` archive to the workflow run. The npm package owner publishes that tarball with `npm publish ./lang198x-lsp-web-0.1.0.tgz --access public` and registers `lang198x/lsp` and `browser-package.yml` as its trusted publisher. Later stable GitHub releases build and publish automatically through that trust relationship. The Git tag must match the package version in `web/Cargo.toml`.
