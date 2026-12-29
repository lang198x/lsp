import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import init, { inspect_pasmonext } from '../target/lsp-web/lsp_web.js';

await init({ module_or_path: await readFile(new URL('../target/lsp-web/lsp_web_bg.wasm', import.meta.url)) });
const files = [
  { uri: 'meteor-storm.asm', revision: 1, text: ' call asset\n include "assets.inc"\n' },
  { uri: 'assets.inc', revision: 1, text: '; é\nasset: call missing_label\n' },
];
const message = "Symbol 'missing_label' is undefined";
const report = { revision: 1, diagnostics: [{ code: 'AssemblyError', message, location: ['assets.inc', 2] }] };
const inspect = request => JSON.parse(inspect_pasmonext(JSON.stringify(request)));
const broken = inspect({ revision: 1, files, report });
assert.equal(broken.files[1].hovers[0].syntax, 'CALL [condition,] address');
assert.deepEqual(broken.files[1].hovers[0].bytes, { start: 12, end: 16 });
assert.equal(broken.assembly[0].message, message);
assert.deepEqual(broken.assembly[0].location, ['assets.inc', 2]);
assert.match(broken.assembly[0].explanation, /could not find a definition/);
files[1] = { ...files[1], revision: 2, text: 'asset: ret\n' };
assert.equal(inspect({ revision: 2, files, report }).assembly, null);
assert.deepEqual(inspect({ revision: 2, files, report: { revision: 2, diagnostics: [] } }).assembly, []);
assert.equal(inspect_pasmonext('null'), undefined);
