# The real game at scale: 1 human, 99 AIs

`make scale-match` is the end-to-end proof harness for the promised scale: one
human in the browser, 99 AI opponents, a France map at 1:30 (16,000 x 16,000
two-metre tiles), about 100,000 units, and the server holding 10 Hz (100 ms per
tick) for a long session. It runs the real `aoe-server` release binary, so it
re-runs as the simulation and fan-out optimisations land; the headless
component benchmark (`make perf-scale`, [measurements](measurements.md)) stays
the place to find hot spots.

## What a run does

1. Builds and starts a release `aoe-server` (loopback port 9100, a private
   admin secret, `target/scale-match/server.log`).
2. `POST /match` with 100 slots (slot 0 human, 1-99 `ai`), a France map, the
   optional start units, timing the creation.
3. With `--ai rust` (the default) the server plays the 99 AI seats itself.
   With `--ai python` it builds the release wheel (`sdk-python-steps`, under the
   same inherited long-job lock) and starts the bots in `--hosts` sibling
   `aoeworld/sdk-python` containers, each one Python process running
   `python -m aoe_ai host` (many bots on one native runtime and one thread).
   A Rust run's summary reports the seats' decisions and CPU per decision
   (`rust_ai` of `/admin/perf`, sampled every minute). It also reports the
   former tick waits, which are zero with asynchronous seats.
4. For `--minutes` of wall time, once a second reads the server's own per-tick
   records (`GET /match/stats`: whole tick, `advance`, start lateness, orders
   applied, units alive), and every 5 s the server's CPU and RSS (`/proc`) and
   the bot containers' CPU and memory (`docker stats`).
5. With `--browser`, after `--browser-delay` seconds starts Chromium 1.64
   (software WebGPU, the real art pack) in a sibling container, opens the game
   as the human (a plain `Hello` claims slot 0) and records
   `requestAnimationFrame` intervals: first around the human's village, then
   zoomed out over it, for `--browser-minutes` in total.
6. Writes `reports/scale/match/match-<label>-<revision>.json` and rewrites the
   "latest run" block below.

```sh
make scale-match                         # defaults: 100 slots, 16,000 tiles, cap 1,000, 20 min
make scale-match SCALE_MATCH_ARGS="--minutes 30 --browser --start-villagers 800 --start-militia 100"
make scale-match-smoke                   # 4 players, 1 minute, flat 500-tile map
```

Options (`aoe-harness scale-match --help`): `--players --humans --tiles
--start-villagers --start-militia --minutes --hosts --map
procedural|package|flat --map-hash --package-directory --port --seed
--asset-pack --browser --browser-minutes --browser-delay --out --summary
--no-summary --label --march-probe --march-minute --march-scatter --march-no-ai --late-game --save`. The browser step needs `make build-wasm` (the server serves `web/`) and
an original-art pack (`AOE_ASSET_PACK=local-assets/packs/<hash>`).

## March probe: group movement in the real match

`--march-probe` plays slot 0 with a scripted human on the SDK client (the
browser's wire protocol and its `FormationOrder`, formation Line, no Generals):

1. Slot 0 alone gets `start_units.probe_army` (820 militia, 560 archers, 470
   knights, 40 rams, 40 mangonels, every second tile of a ring 60 to 110 tiles
   from its village), and each soldier is first sent up to `--march-scatter`
   tiles (default 40) from where it stands.
2. At `--march-minute` (wall minutes after the bots connect) it records the
   route scheduler (`GET /admin/match/routes`: waiting units, oldest wait, fair
   work, and the attribution below), draws groups from the shuffled army as it
   stands (40, 150 and 400 to 200, 500 and 1,000 straight tiles, and 40 with
   half siege to 200 and 500), and asks `POST /admin/match/route_probe` for a
   destination in up to eight directions whose route is proven to the tile
   (read-only, outside the game's budgets). A group with no proven direction is
   kept and labelled `UNPROVEN`. Orders go out 5 s apart.
3. It follows every member until the run ends: first motion (ticks and wall
   seconds), the first time it stands still or does something else short of the
   goal (`dropped`), speed against its kind's nominal, stall ticks (under 20% of
   nominal), distance over time, and arrival within the slot radius (farthest
   formation slot plus 3 tiles). Arrivals are counted at 1.3x, 2x and 3x of the
   ideal time (route length at the slowest member's nominal speed, at 20 Hz) on
   the tick clock and on the wall clock; a limit the run did not reach is `null`.

`--march-no-ai` seats the same 99 AI slots with no bot: the same map, villages
and orders without AI route demand. The report (`march`, and
`planning_per_minute`: route planning's share of the tick) stays local, e.g.
`--out .cache/probe/<label>.json`; a table is printed at the end.

The scheduler log line and `/admin/match/routes` carry the attribution
(diagnostics, never hashed): orders, fast/fair/look-ahead work, found, failed
and expired by unit category (villager, soldier, siege, ship) and straight
distance (64, 256, 1,024 tiles, beyond); failures by the call site that issued
the order, with the reasons and categories of the 1 to 4 Ki failures; and
formation orders ended by the wait bound apart from single units. Its
`group_ends` counts how formation orders end short of their destination
(`wait_expired`, `near_exhausted`, `carrier_stopped` with `carrier_failures`
by reason, `replanned`, `rejected_at_issue`, `members_left_out`); the probe
table prints it.

## Benchmark a saved game

For a save with snapshot 82, first [upgrade a copy of the save](../save-upgrade.md).

`--save <path.save>` resumes the current save format through `POST /skirmish`.
Keep the JSON card beside the postcard file. The card's `map_hash` must name
`<hash>.json` in `--package-directory`, with its terrain pages; a missing
manifest fails before the release build. Both save files are copied into that
package directory's `saves/` before the server starts. Copy external evidence
into the worktree's ignored `.cache/` first so the Docker runner can read it.
If either destination filename is occupied, preparation refuses the import
without replacing either file. To benchmark a save already in that directory,
pass its stored `.save` path directly.

```sh
SCALE_MATCH_ARGS="--save .cache/save-benchmark/input/1794176817-first.save \
  --minutes 10 --port 8160 --package-directory local-assets/map-packages \
  --label owner-save --no-summary --out .cache/save-benchmark/owner-save.json" make scale-match
```

The save determines seats, map and initial world. Creation/seeding flags,
`--hosts`, browser and march modes conflict with `--save`. The skirmish starts
its ordinary AI hosts (13 seats per process), and the harness holds a passive
human connection so the skirmish remains active; it sends no human orders.
AI decisions and simulation wall time can vary between repetitions.
`setup.save` records the input card and `setup.skirmish` records readiness.
Reports retain actual wall-minute tick windows (ticks/s, missed ticks and
units), rolling p50/p95 milliseconds for **every** phase `/admin/perf` exposes,
and each minute's route queue. Runtime sampling failures fail the saved run.
Reports and save data belong in ignored directories; never commit game data.

Local owner-save run: `.cache/save-benchmark/owner-save.json` (save
`1794176817-first`, 601.966 s, 99 AIs on eight hosts). On the shared machine,
the dirty `c21beae12c07724ba98d12200f3187f8c70c477a` build recorded 10,718 ticks
(17.805 ticks/s), 5,177 missed ticks, and 9,351 to 9,587 units. This is one
measurement, without a before/after comparison or dedicated-hardware qualification.

## Late game: the owner's 100-player load

Moved to [late-game-load.md](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/late-game-load.md): the `--late-game` seeding, its runs and profiling.

## The match rules behind it

`POST /match` accepts (see [the AI SDK](../ai-sdk.md)):

* `start_units: {"villagers": n, "militia": m}`: the scenario hook. After the
  standard start kit (Town Center, villagers, scout) every player gets `n`
  extra villagers and `m` militia placed on free ground around the village,
  without cost. They count toward population. Setup extras are bounded to 65,532 per
  seat for memory safety; ordinary training has no population ceiling.

The report states how many units come from where: `setup.seeded_units` (the
hook), `setup.units_at_first_tick` (kit plus seeding) and
`run.units_gained_by_play` (what the bots trained). Bots grow slowly (a young
economy has a few dozen units after minutes), so a run at 100,000 units needs
the hook; a run without it measures real bot play at far lower counts.

## Maps

`--map procedural` (default) sends a France-centred request (46.6 N, 2.5 E,
960 km square at 30:1 = 16,000 tiles) with no source layers: procedural
terrain, the same world as `make perf-scale`. `--map package --map-hash H`
opens a package the server holds in `--package-directory`; a source-backed
France overview package is made with the usual flow:

```sh
AOE_GEODATA_CACHE=<cache> AOE_MAP_REQUEST=local-assets/requests/france-scale-16000.json \
  AOE_MAP_PACKAGE=local-assets/map-packages make map-generate
```

(the request is `requested_side_meters: 960000`, compression 30:1,
centre 46.6 N 2.5 E). Start sites are spread over the whole map on a grid with
a search for connected land near each ideal point, and each gets the full
start kit (`initialize_village`). A village whose kit could not be placed in
full is counted: `setup.partial_starting_kits` in the report (and its summary
row) must be 0; the match response carries the same counter.

## Reading the numbers

* **tick total** is the whole server tick: applying orders, `advance`, and
  building every session's view (fan-out). `advance` is the simulation alone;
  `orders, views and fan-out` is the difference. A **missed tick** started more
  than one tick period late or took longer than one (100 ms at the default
  10 Hz). The server skips missed intervals rather than catching up, so a slow
  server runs the game slower than real time: `game speed` is ticks per second
  divided by the tick rate (1.0 holds real time). Runs before 11-26 below were
  at 20 Hz (50 ms).
* Server CPU is the process; the bots' CPU and memory are the containers'.
  Everything shares the development machine (12 cores) with whatever else is
  running; the report records the machine's core count only, so note the load
  when comparing runs.
* Browser frames are software WebGPU in a container (SwiftShader), not a GPU:
  they bound what the client does on CPU, not what a player's graphics card
  does. They are `requestAnimationFrame` intervals of the real game page.
* A synthetic workload at this scale does not demonstrate finished RTS
  performance or dedicated hardware qualification.

## World capacity run

`world-capacity` (2026-10-22, branch `fix/world-capacity`: commit d8dddfd0's code, built from the
working tree before that commit, on `play/integration` 70c5da80). The owner's setup: the
source-backed France package (`cf552006...`, 16,000 tiles), 100 slots (slot 0 human and empty,
99 `aoe_ai` bots on 8 hosts), population cap 200, standard starts, no seeding, 25 minutes of wall
time; machine load 10 to 13 from other agents.

Historical invocation; the removed `--population-cap` option is no longer accepted:

```sh
SCALE_MATCH_ARGS="--players 100 --humans 1 --population-cap 200 --minutes 25 --hosts 8 \
  --map package --map-hash cf55200686bf3117e7ac33d48c3b8ae0354c8709cb33d54ba070def4fed12910 \
  --package-directory local-assets/map-packages --label world-capacity --no-summary" make scale-match
```

| Ticks | Game time | Tick p50 / p95 / p99 (ms) | `advance` p50 / p95 | Missed | Units at end | Bot buildings | Feudal |
|---|---|---|---|---|---|---|---|
| 29,393 (19.6 a second) | 24.5 min (0.98x) | 25.4 / 51.3 / 87.4 | 20.9 / 38.3 | 1,823 (6.2%) | 4,249 | 1,591 | 77 of 99 |

The bots sent 1,692 build orders and completed 1,473 buildings; 77 of them reached Feudal Age
and kept building. Build refusals: 155 `REJECTED_INVALID_PLACEMENT`, 36 `REJECTED_UNREACHABLE`; no
`REJECTED_QUEUE_FULL` and no `REJECTED_WORLD_LIMIT` on any order. By a lower bound (99 Town
Centers of 16 tiles, at most 594 farms, at least 898 other buildings of 4 tiles or more) the
buildings cover over 5,190 collision tiles, past the old overlay's 4,096 that stopped the
owner's game. 0 bot sessions dropped, 0 errors. Server 0.75 cores mean, 921 MiB RSS. The bots
reached about 43 population each, far below the cap: the 100-village Feudal world of 13,600
buildings is covered by the simulation test in [capacities](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/capacity.md), not by this run.
50,250 of the 54,921 refusals are the bots' own `move` orders to invalid destinations.

## From the browser: France and 99 AIs through the menu

Measured 2026-10-22 at revision b882caa0 (`make dev` on port 8097, the source-backed France
package `cf552006...` reused through `AOE_PRESET_MAPS`, Chromium 1.64 with software WebGPU
driving the real menu; 1-minute load 13 to 18 from other agents). Start Game to playable took
**357 s**: the map job 4 s (reused), village placement **321 s** (100 seats, no seeding), the 99
AIs seated in **29 s** after their 8 host processes started, terrain and minimap 5 s. The
placement time sits in a few villages: the first village of several grid rows (an ideal point at
sea off the west coast) took 15 to 57 s each, the others well under a second; the server now logs
each placement over 2 s. Over 3 minutes of play with 99 bots and no human orders: tick p50 6.6 ms,
p95 24.2 ms, p99 46.7 ms (max 160), `advance` 3.6 / 16.0 ms, 43 of 3,593 ticks missed, game speed
0.996, units 674 growing to 995. Human orders (slot 0, a Python client on the human budget):
move orders were accepted within 0.1 s but the villager first moved after 43 to 220 s, and one
not within 300 s; gather orders moved within 0.9 s. That move latency is the bug being fixed on
`fix/order-latency`.

<!-- scale-match:latest -->

## Latest run: rust-99

Revision `85b614561c1c51c8b7df73d25826685d126da4fb` (dirty tree), 100 players (1 human), 16000 x 16000 tiles (procedural), 10.0 min of play, the server's Rust AI seats.

| | |
|---|---|
| tick total p50 / p95 / p99 / max (ms) | 4.1 / 37.0 / 246.3 / 2462.9 |
| `advance` (simulation) p50 / p95 (ms) | 2.2 / 12.7 |
| orders, views and fan-out p50 / p95 (ms) | 1.4 / 23.7 |
| missed ticks (late start or over one tick period) | 363 of 5523 (6.6%) |
| game speed (1.0 = real time) | 0.919 |
| units at start / end / max | 400 / 761 / 761 |
| of which seeded by `start_units` | 0 |
| villages with a partial starting kit | 100 |
| orders applied per second (mean) | 49.027 |
| server CPU mean / max (cores), RSS max (MiB) | 0.151 / 1.187, 2018 |
| bots CPU mean / max (cores), memory max (MiB) | -0.0 / 0.0, 0.0 |
| match creation / bots connected (s) | 15.363 / 0.0 |

Rust AI seats at the end: 109395 decisions, 0.25 ms CPU per decision; tick thread 193.0 µs CPU per tick, waits per tick (µs): feed 249.5, chunks 333.1, join 399.7, settle 0.5.

Per minute (tick p50 / p95 ms, missed, units at end):

| min | p50 | p95 | missed | units |
|---|---|---|---|---|
| 1 | 3.7 | 262.0 | 58 | 499 |
| 2 | 3.7 | 195.0 | 62 | 561 |
| 3 | 5.4 | 83.3 | 31 | 616 |
| 4 | 9.1 | 50.8 | 5 | 646 |
| 5 | 4.1 | 18.7 | 1 | 663 |
| 6 | 3.0 | 8.5 | 74 | 683 |
| 7 | 4.0 | 10.1 | 114 | 705 |
| 8 | 2.9 | 8.9 | 18 | 728 |
| 9 | 5.4 | 25.1 | 0 | 746 |
| 10 | 2.9 | 12.4 | 0 | 761 |
