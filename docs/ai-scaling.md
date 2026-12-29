# Long-run AI scaling benchmark

The scaling workload runs the ordinary Python Brain through the public SDK on
an unmodified source-backed France or Mekong package. Measurement uses the
admin API for authoritative kills and the bot's own economy and buildings for
its development. Admin observations are never passed into a Brain.

Required samples are 30, 60 and 120 game minutes, including eliminated slots.
A missing checkpoint/timing record, bot error, lost connection or timeout makes the
run incomplete; a partial game is never a completed baseline. The seed, package
hash, start anchors, actual starts, configuration and source revision identify
the workload. Network delivery remains a source of variation in the lockstep
arena, so comparisons require the same inputs and should report that limit.

For every slot and checkpoint record population, completed Town Centers, age,
researched technologies, banked food/wood/gold/stone, military units and kills.
`settled_cells` is a development footprint: the number of distinct 64-by-64 tile
cells containing a completed Town Center, Castle or military production
building. It measures spatial expansion, not exclusive ownership of terrain.
Record the building positions as well so the footprint is auditable.

Hard starts use explicit local anchors in `POST /match`. These retain the
normal village kit and bounded local village search, but omit the main-continent
and distant fallback searches. The response records actual scout positions and
the coarse hydrology main-land classification. A forest start must additionally
have at least 200 natural trees within 32 tiles of its starting village; the twelve kit trees
alone do not establish a forest start. A package name alone proves neither a
forest nor an island start.

Record tick cost distributions over the full run, per-bot CPU decision cost,
order totals and maximum orders per decision. Lockstep wall speed is diagnostic;
it does not establish the live server's tick rate or qualify dedicated hardware.
A p95 tick over 50 ms is outside the 20 Hz tick budget on the measured host.

Keep full JSON measurements, map packages, geodata and recordings outside Git.
Only the reproducible workload definition and measured summary belong here.

## Reproduce

The checked-in [France workload](../qa/ai-scaling.json) fixes four starts:

| slot | case | anchor | actual scout start | natural trees within 32 tiles |
| --- | --- | --- | --- | --- |
| 0 | island (off the main land mass) | 66, 51 | 63, 48 | 241 |
| 1 | forest | 1200, 600 | 1200, 600 | 576 |
| 2 | inland forest | 1000, 1200 | 1000, 1200 | 752 |
| 3 | open land | 700, 850 | 700, 850 | 0 |

Use the ignored map packages/geodata from the owner's play13 checkout, then run:

```sh
make ai-benchmark AI_BENCHMARK_ARGS='--map-hash fdc59853e2404cb5c7fb245f21768970aeb01febe20fd4f15dc96ff522fc9a49 --starts qa/ai-scaling.json --wall-minutes 100 --out .cache/ai-scaling/baseline.json'
```

`--check-starts` validates the start cases without advancing the game. Output
paths must be fresh. The result JSON retains incomplete status until all three
checkpoints arrive. The adjacent `.ticks.jsonl` contains the full timing stream.
The server and SDK wheel use release builds; the benchmark runs one ordinary
Brain per slot, at the default two decisions per game second.

During a live run, `.cache/ai-scaling/live.json` identifies its local server.
`/pkg/ai-view.html` opens slot 1 through the ordinary browser slot token for
filming with `make showcase`. This ignored temporary bootstrap contains a local
slot credential and is removed on exit. It sends no orders and keeps fog on.
Keep the recording outside Git and attach it with `SHIP_VIDEO` when shipping.

```sh
make sdk-python-test SDK_PYTHON_TEST_ARGS=--bindings-only
make sdk-python-logic-test
make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-sdk AOE_NATIVE_TEST_FILTER='test(technology_catalog_covers) | test(management_settings_use) | test(market_quotes_include) | test(rules::) | test(orders::) | test(steward::)'
```
