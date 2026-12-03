# Benchmark locations: the pool of real places

Owner, 2026-11-30: real maps instead of synthetic maps, and nightly long games
on real places that change every day (#1109, step 4).

[`gates/benchmark/locations.json`](../../gates/benchmark/locations.json) lists
about 14 places in Europe and the Middle East. They share one recipe, the
request of today's Anatolia map (`qa/anatolia-map.json`): 960 km a side at
240:1 (2,000 tiles), the year 600, seed 1. Only the centre changes.
[`gates/benchmark/pool.json`](../../gates/benchmark/pool.json) records, for
each place:

- the package hash of its map;
- whether it gives a good start, and why not;
- the map generator that made it: the map schema and the generation recipe.

## A good start

`make benchmark-pool` checks the following for each map
(`crates/harness/src/game_score/pool/make.rs`):

- **Every village fits.** A match of 100 seats starts: each seat gets a
  village on the main land, exactly as `POST /match` places them. A coast or a
  mountain range that leaves no room fails here.
- **There is somewhere to queue.** The choke survey finds at least two necks
  that an army must file through: a ford, a pass or a bridge. Closing one makes
  the way between its sides much longer or shuts it
  ([chokes](game-score-chokes.md)). Step 6 of #1109 measures traffic there.

A place that fails stays in the pool with `good: false` and the reason. The
nightly game (step 5) picks only good places.

## Make the pool

This needs a machine that can fetch the map sources, which CI cannot do
([workflow](../geodata/workflow.md)). On the owner's Mac, through the memory
broker:

```sh
devstack run --mem 7000 -- make benchmark-pool
devstack run --mem 7000 -- make benchmark-pool BENCHMARK_POOL_ARGS='--place levant'
```

Each place takes the steps of `make game-map`: reuse a package already made,
or fetch the sources and generate it. Then the start check runs. The pool
file is written after every place, so a run that stops keeps what it made.
Commit `gates/benchmark/pool.json`.

The maps carry a CC BY-SA 4.0 layer, so they are never published
([licences](../geodata/licences.md)). Their only copy outside the Mac is the
private **draft** release `benchmark-pool`: one archive per good place,
`<id>-<first 16 digits of the hash>.tar.gz`, holding the manifest and
`pages/<hash>/`. Upload them with `gh release upload benchmark-pool <files> --clobber`
after `gh release view benchmark-pool --json isDraft` says `true`. Never
publish it.

## When the generator changes

`make benchmark-pool-check` runs in the `game-score` job of CI. It compares the
pool with this code's `MAP_SCHEMA_VERSION` and `GENERATION_RECIPE_VERSION`
(`crates/map/src/lib.rs`), and checks that every listed place has a map.

- **The pool matches:** it says how many places give a good start.
- **It does not:** it prints a warning that says plainly that the pool no
  longer matches the map generator, and how to make it again. The check
  fails nothing, because only a machine that can fetch the sources can make
  the maps again.

A change that moves `MAP_SCHEMA_VERSION` or `GENERATION_RECIPE_VERSION` makes
the pool again in the same pull request: `make benchmark-pool` on the owner's
Mac writes the new hashes and versions together, then the new archives go to
the draft release. Never edit the versions in `pool.json` by hand: the pool
then claims maps it does not have (#1304). The nightly game checks the map it
fetches and stops at once, naming the schemas, when the pool is stale; pull
requests skip their stages as "map unavailable" until the pool is made again.
