# Benchmark rows: adding a number to the comment

Owner, 2026-11-30: rows and stages live in data files that other agents
extend; the comment shows every row with both values (#1109, step 2).

The game section of the performance comment prints one table per scenario.
Its rows are the lines of [`gates/benchmark/rows.json`](../../gates/benchmark/rows.json),
in the file's order: costs first (`"kind": "cost"`, led by the instructions
Callgrind counts), then effects, then runner timings (`"kind": "timing"`: wall
time and memory, under a label that says they are not comparable). Every row is
always visible. A cell holds the `dev` value (the merge base) then this pull
request's, `dev → PR`, or one value when they are the same. A cell is **bold**
when the move is beyond the row's usual spread
([verdict](game-score.md)); a row with no measured spread is never bold.

## Add a row

1. **One counter in the game.** Add one line to `GameWorld::counters`
   (`crates/simulation/src/game_world/match_statistics/counters.rs`): a
   lowercase name and the cumulative value. The game-score windows (their
   growth, `service.counters.<name>`) and the save replay (`counters`) copy
   every entry: no harness edit. A number that is not a cumulative count (a
   peak, a percentile, a cost) still goes in `Service` in
   `crates/harness/src/game_score/windows/service.rs` or `Cost` in
   `windows/cost.rs`.
2. **One line in the file.** Add a row under `rows`:

   ```json
   {"path": "counters.groups_visited", "label": "groups the movement phase visited", "kind": "effect", "better": "neither"}
   ```

   - `path`: the field's path in a window, without `service.` (`cost.*` and
     `efficiency.*` keep their prefix); an engine counter is `counters.<name>`.
   - `kind`: `cost`, `effect` or `timing`, in that order in the file. A
     timing is wall time or memory on a shared runner.
   - `better`: use `neither` to report an observation. Judging an effect as
     `higher` or `lower` also requires a declaration name and a measured
     spread across eight seeds (`make game-score-spread`).
   - `declare`: give it when `better` is not `neither`, except for `cost.*`. It is the name a
     pull request description uses to explain a move
     (`game-score: <scenario>/<window> <name> <change> because <reason>`).
   - `headline`: optional. When `true`, the row is shown even when nothing
     is there to compare with.
   - `key`: optional. When `true`, the row is a key row (#1370 rule 6.2):
     the CI rows decide whether a change may ship, and the key rows decide
     "no worse". Each stage's verdict has one line, "no key row worse", or
     "key rows worse or moved" beyond their spread with both values. The
     stage's summary ends with the same words. Today: instructions per
     tick per unit alive; share of marches arrived; march to arrival, p95;
     resources delivered; villagers standing idle; route orders stuck;
     movers waiting for a route, peak; wait for a route, p95 at the worst
     sample; hits landed; kills. A key row added later needs a reason in
     the pull request.
   - Fights (asked 2026-12-03, for the simplified simulation of land nobody
     watches): hits and kills have no better side, so they are flagged when
     they move either way beyond their spread ("moved"). Slice 4c of #978
     cut kills from 341 to 288 while arrivals fell only 5%. "Ticks the first
     blows waited" is not a key row: it is a sum over first blows, so more
     fighting raises it; a mean is not exposed yet. The night's stage spread
     measures key rows too.

   Or, to keep a number out of the comment, add it under `hidden` with a
   `why`. `*` stands for any run of characters.

`make architecture-check` and the commit hook check literal counter inserts,
declarations and spread coverage against the files being checked. The compiled
report also covers generated counter names. Run
`make test-harness-focused HARNESS_TEST_FILTER=game_score::pr::` for both
the report and spread tests.
The check fails in these cases:

- The game exposes a number that the file neither shows nor hides.
- A row or a hidden entry names a number the game does not expose.
- A path or a declaration name is listed twice.
- The rows are not in the order costs, effects, timings.

The same tests run in the unit job of CI.

## When a pull request needs a row

A change that adds or changes game behaviour (simulation, AI, map, server or
protocol) names the row that shows it works at scale, and adds one if none does
(`AGENTS.md`). The spec reviewer of `make ship` asks the same question.

## When the job runs

The `game-score` job runs when a change touches the crates the server is built
from (simulation, AI, map, protocol, server and the crates they use), the
code that plays and compares games (`crates/harness/src/game_score`), or this
file (`gates/ci-rules.json`). Tests, benches, examples and Markdown inside
those crates do not run it.

## Browser rows

The performance comment's table also has one row per counter of the browser benchmark
(`make client-frame-bench`, #1109 step 7): the work Chromium is asked for (WebGL draw calls,
instances, uploaded bytes, terrain tiles, sprites) over a fixed camera script of 48 frames on
the map of the nightly benchmark game, so a counter under one per frame still shows. They are
counts, not times, so one run is the number. Every night the `browser` job of
`benchmark-nightly.yml` runs the same benchmark in Chromium and in Firefox
(`--browser firefox`) and writes each counter per frame on the run page (#1109 step 8). The
frame reports of the owner's own games stay on his machine: `make match-telemetry` (docs/admin.md). The
`target-performance` job measures them on every pull request it runs for (a change to the client or
rendering crates, the simulation, the server or the protocol; a change to `web/` alone does not
select it), when the Actions cache holds a map of the nightly game; the `dev` value is the newest `dev` run
measured on the same map. `gates/benchmark/browser-rows.json` names and orders them, and a test
fails when the benchmark records a counter the file has no row for. A new counter takes one line
in `crates/rendering/src/frame_cost/mod.rs` or `browser/bench/counters.mjs`, and one row there.
CI renders in software, so these rows say nothing about frame rate.

## Limits

A pull request fails on a fault only: the game crashed, or two runs of one game played
different games (#1109 step 9). A number that moved never fails it, unless its row carries a
limit:

```json
{"path": "size.units", "label": "...", "kind": "effect", "better": "neither",
 "limits": [{"scenario": "stage-early", "window": "measure", "above": 6000}]}
```

A limit is `above` or `below`, for one window of a stage scenario (`measure` when omitted);
`rows.json` refuses any other. The stage job of that scenario fails when the pull request's
number crosses it or is missing. A row may carry a limit only after 7 days of stable numbers:
the same job reads `dev`'s reference entries (kept 30 days). `dev` stores one only when its game
state changes, so the number held still when the entry in force 7 days ago and every entry since
lie within the number's tolerance (`game_score/scenarios/spread.json`, 25% for an unmeasured
number). Otherwise the job fails, and it fails too when `dev`'s entries cannot be read. No row
carries a limit yet.
