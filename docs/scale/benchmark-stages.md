# Benchmark stages: the nightly game and its stage lists

The nightly game supplies fresh benchmark stages (#1109, step 5).

The nightly game seats 99 [tournament AIs](../ai-league.md#the-nightly-game) and the scripted person
([game score](game-score.md#the-scripted-person)) on the place of the day.
That place comes from the good places of the pool
([locations](benchmark-locations.md)), one a day in the order of the
locations file. The game is kept at the ticks named in
[`gates/benchmark/stages.json`](../../gates/benchmark/stages.json):

| Stage | Tick |
|---|---|
| early | 18,000 |
| middle | 72,000 |
| late | 216,000 |

## Playing from a stage

`make game-score` plays a stage by name: `--scenario stage-early`, `stage-middle` or `stage-late`,
on the map the list was played on (`--map-hash`), with the lists in `--stage-directory` (default
`.cache/benchmark/stages`, where `make benchmark-stages` writes them). The list is laid on the bare
map, every seat's AI starts again from what it owns, the match settles for `settle` ticks, and the
window `measure` is the `measure` ticks after it. A list played on another map is refused. The
stages are not in the default set of `make game-score`: they need the nightly game's lists.

A stage game also watches every neck of its map: the survey that counts the necks of a place for
the pool (`choke::neck_lines`) gives the cross-section of each, and a line across it is watched as
the choke of `march` is (`choke::traffic`, each unit shown only to the necks near it). The rows
`necks.*` say how many necks were watched, how many times a unit crossed one, the most crossings in
a game minute, and the longest a unit stood still inside a neck: where armies queue at a river.

## A real game as a stage

A save of one of the owner's games is played the same way, on any later code, once it is written
as a stage list. Its map package can be any, inside the pool or not.

```sh
make benchmark-stage-from-save BENCHMARK_STAGE_FROM_SAVE_ARGS="--save <saves>/<id>.save \
  --package-directory <packages> --stage late --place eurasia-11-30"
make game-score GAME_SCORE_ARGS="--scenario stage-late --map-hash <hash> \
  --package-directory <packages> --stage-directory .cache/benchmark/saved-stages/eurasia-11-30"
```

The first command restores the save with the ordinary loader (so it reads only saves of the
current format), writes the list to a directory of its own per game, and prints the second
command in full. The list keeps players,
finished buildings, units and what was taken from trees, bushes and mines, not the AIs' thinking, so the AIs start again from what they own,
as in every stage game. Lists stay outside Git: they lie on a map that is never public.

## Short comparison of tick workers

For a local comparison (#2437, #2842), use one frozen list and the matching
map package for both builds. A scripted person takes the first seat. The
other seats use stepped Rust decisions. This exercises the simulation, view
construction and the in-memory delivery queue. Live decision timers, sockets,
encoding time and browser rendering are outside the timed interval.

Keep the inputs and both binaries out of Git. In the checkout that will run
the comparison, put the package directory at `.cache/thread-stage/map`
and a full stage document at `.cache/thread-stage/late.json`. Both revisions
need the same example and Make targets. Build in advance on each revision
with `make thread-stage-build`. Copy the earlier
`target/release/examples/thread_stage` to `.cache/thread-stage/before` in
the later checkout. Run this once in the later checkout on an idle machine.

```sh
make thread-stage THREAD_STAGE_TICKS=160
```

## Pull requests

Use the [game score instructions](game-score.md) to reproduce a result.
Record the map, stage list and worker count alongside each comparison.

## The cost against recent pull requests

Compare instructions per tick only between runs of the same stage and a
similar number of living units. A new nightly draw changes the workload.

## The frozen late games

For a fixed comparison, look up the map hash, revision and unit count in
`gates/benchmark/reference.json`. The stage lists and maps live in the
private draft release `benchmark-pool`. Keep them outside Git.
