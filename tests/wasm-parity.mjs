// The browser build must tell exactly the same histories as the native one.
import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import { loadEngine, runWorld } from '../web/engine.js';

const engine = await loadEngine(await readFile(new URL('../dist/seedfall.wasm', import.meta.url)));
const golden = (await readFile(new URL('./golden.txt', import.meta.url), 'utf8')).trim().split(/\r?\n/);
const start = performance.now();
for (const line of golden) {
  const [link, hash] = line.split(' ');
  const world = await runWorld(engine, link);
  assert.equal(world.meta.hash, hash, link);
  assert.equal(world.hashes.at(-1).toString(16).padStart(16, '0'), hash);
}
const ms = (performance.now() - start) / golden.length;
await assert.rejects(runWorld(engine, 'v=1&s=x&r=a99'), /level from 0 to 31/);
console.log(`${golden.length} worlds match the native engine (${ms.toFixed(0)} ms each)`);
