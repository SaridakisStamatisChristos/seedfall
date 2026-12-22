# Seedfall

**Type a word. Watch the 1,200 years of history it holds. Then change one thing.**

[**Open Seedfall**](https://saridakisstamatischristos.github.io/seedfall/) · [the world of “stamatis”](https://saridakisstamatischristos.github.io/seedfall/#v=1&s=stamatis) · [the same world, with one more child](https://saridakisstamatischristos.github.io/seedfall/#v=1&s=stamatis&f=300b)

![The world of “stamatis” in year 820: a chart of continents shared between two dozen realms, a written chronicle beside it, and a timeline where every realm is a coloured stream](docs/map-day.webp)

Every word is a world. It has its own continents, rivers and weather, and peoples with their own languages. They farm, trade, sail, invent, catch plagues, go to war and fall apart. None of it is scripted, and all of it fits in a link:

```
#v=1&s=stamatis&r=a24r9&e=400r3
```

There is no server and no saved data. The link holds the seed word, the rules you changed and the years you meddled in. Whoever opens it gets the same history, down to the last birth.

## One more child

Stop in any year and press **Change history here**. You can fail the rains, end all trade, or do the smallest thing possible: let one child be born who otherwise would not have been.

![The two histories side by side in year 900, with the timeline of each and the gap between them widening from year 300](docs/fork-night.webp)

Everything before that year stays identical. After it, the two histories drift apart, and you can drag the divide between them. This is how much of the world’s held land differs after one extra birth in year 300, over 40 seeds:

| Year | Least | Median | Most |
|---:|---:|---:|---:|
| 310 | 0% | 0% | 14% |
| 400 | 0% | 35% | 47% |
| 600 | 39% | 60% | 77% |
| 900 | 66% | 78% | 97% |
| 1200 | 72% | 85% | 100% |

Reproduce it with `cargo run --release -- survey 40`.

**Is that a real butterfly effect?** It is chaotic by design, but it isn’t a reshuffled random stream. The engine has no random-number state at all. Every draw is a pure function of the seed, the year, the question being asked and the exact head count of the place it concerns. A town with one more person gets different luck, while a town it has never touched gets exactly the luck it had before. So the change has to travel, by trade, plague, migration and war. A test checks that three years later nothing has changed far from the birth.

## How it stays the same everywhere

- **Integers only.** There is no floating point in the engine, and a lint forbids it. Overflow traps in every build instead of wrapping silently.
- **No hidden inputs.** No clock, no threads, no hash-map ordering, no dependencies.
- **100 golden histories.** Each year is hashed into the next, and CI compares the final hashes on Linux, Windows and macOS, then again for the WebAssembly build.
- **Versioned links.** `v=1` names the rules of history. If they ever change, an old link says so instead of quietly showing you a different world.

## What happens in a year

1. **Weather.** Bad years, bad generations and bad centuries, worse on dry land.
2. **Harvest.** Soil, skill and sky set how many can eat. Overworked soil wears out, and granaries run dry.
3. **Trade and ideas.** Sixteen inventions build on each other and travel along roads and sea routes.
4. **Plague.** It starts in crowded towns and follows the trade.
5. **Settling.** Full towns send families to the best free land they can reach. Some stop answering home.
6. **War.** Rulers weigh strength, grudges and temperament. Armies fade with distance.
7. **Unrest.** Distance, size, hunger, war and foreign rule wear a realm down until part of it leaves.
8. **Succession.** Rulers die, and sometimes nobody agrees on who is next.

Twelve rules bend all this, from *Rain* to *Ambition*. The levels run from 0 to 31, and 16 is an ordinary world.

It is a toy, not a model of real history. The numbers were tuned to make good stories and have not been fitted to any data.

## Run it yourself

You need [Rust](https://rustup.rs) and Node 22.

```sh
rustup target add wasm32-unknown-unknown
npm ci
npm run build     # engine to WebAssembly, site to dist/
npm start         # http://localhost:8000
```

Or stay in the terminal:

```sh
cargo run --release -- tell stamatis                  # read the chronicle
cargo run --release -- fork 'v=1&s=stamatis&f=300b'   # measure a fork
```

## Tests

```sh
cargo test --release   # units, 100 golden histories, 60 worlds with extreme rules
npm run parity         # WebAssembly tells the same 100 histories
npm run e2e            # the page itself, in Chrome
```

## Where things are

| Path | What it is |
|---|---|
| `engine/src/sim.rs` | The simulation, one year at a time |
| `engine/src/terrain.rs` | Continents, erosion, rivers, rain and soil |
| `engine/src/paths.rs` | Routes over land and sea |
| `engine/src/names.rs` | Invented languages and their daughter tongues |
| `engine/src/link.rs` | The link format |
| `engine/src/abi.rs` | The few functions the page calls |
| `web/map.js` | The WebGL chart |
| `web/timeline.js` | The timeline of streams |
| `cli/` | The `seedfall` command |

If you change the engine in a way that alters any history, raise `VERSION` in `engine/src/link.rs` and `web/app.js`, then regenerate the reference file: `cargo run --release -- golden 100 > tests/golden.txt`.

## Credits

The timeline owes its idea to John B. Sparks’s *Histomap* of 1931, and the colours to nautical charts. Seedfall follows a long line of history generators, *Dwarf Fortress* above all. The typefaces are Archivo and Source Serif 4, under the [Open Font License](web/fonts/OFL.txt).

Code is under the [MIT licence](LICENSE).
