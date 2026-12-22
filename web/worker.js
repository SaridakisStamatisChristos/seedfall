// One worker computes one history at a time, off the page's thread.
import { loadEngine, runWorld } from './engine.js';

const engine = fetch(new URL('./seedfall.wasm', import.meta.url))
  .then((r) => {
    if (!r.ok) throw new Error('The simulation could not be downloaded. Check your connection and reload.');
    return r.arrayBuffer();
  })
  .then(loadEngine);

self.onmessage = async ({ data: { id, link } }) => {
  try {
    const world = await runWorld(await engine, link, (done) => self.postMessage({ id, done }));
    const blocks = Object.values(world).filter((v) => v.buffer).map((v) => v.buffer);
    self.postMessage({ id, world }, blocks);
  } catch (e) {
    self.postMessage({ id, error: e.message || String(e) });
  }
};
