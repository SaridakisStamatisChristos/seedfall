// Loads the WebAssembly engine and turns its blocks into typed arrays.
// Shared by the page's worker and by the Node parity test.

const NAMES = ['meta', 'elev', 'biome', 'river', 'down', 'yearAt', 'delta', 'townPop', 'realmPop', 'worldPop', 'hashes'];
const TYPES = [null, Int16Array, Uint8Array, Uint8Array, Uint16Array, Uint32Array, Uint16Array, Uint32Array, Uint32Array, Uint32Array, BigUint64Array];

export async function loadEngine(source) {
  const module = await WebAssembly.compile(source);
  return module;
}

/** Run a whole history. `progress(fraction)` is called along the way. */
export async function runWorld(module, link, progress = () => {}) {
  // A fresh instance per world: memory is returned to the system afterwards.
  const { exports: x } = await WebAssembly.instantiate(module, {});
  const bytes = new TextEncoder().encode(link);
  const at = x.sf_alloc(bytes.length);
  new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
  const session = x.sf_create(at, bytes.length);
  const block = (i) => x.memory.buffer.slice(x.sf_block(session, i), x.sf_block(session, i) + x.sf_len(session, i));
  const text = (i) => new TextDecoder().decode(block(i));
  if (x.sf_failed(session)) throw new Error(text(0));
  let left = 1;
  let total = 0;
  while (left > 0) {
    left = x.sf_step(session, 60);
    total ||= left + 60;
    progress(1 - left / total);
  }
  const world = {};
  NAMES.forEach((name, i) => {
    world[name] = TYPES[i] ? new TYPES[i](block(i)) : JSON.parse(text(i));
  });
  return world;
}
