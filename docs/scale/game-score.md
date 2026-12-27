# Game score

The game score is a small set of deterministic games, played on a real map that
is really in the game by the Rust AI that runs inside the server, and measured
for what the game did and for what it cost. It replaces the synthetic
instruction kernels as the thing that says whether a change is good for the
game. The owner asked for it on 2026-11-26: the performance comment should
measure "arrival, movement work, planning, fights, death numbers, ability to
cross chokes, resource gathered over time, management unit works, amount of
work at different scale scenarios (early game, middle game, late game ...) all
of it on real maps that are really in the game". The name is "game score";
"scoreboard" is the owner-save replay of [scoreboard](scoreboard.md).

Four scenarios exist. `natural` and `late` are played by the Rust AI, except seat 0: a
scripted person who watches like a browser and gives a few orders ([below](#the-scripted-person));
the headless driver schedules the AI clients in game time before calling the
tick. Live matches run the same brains asynchronously and can apply orders on
different ticks across runs. Replays use the applied order stream.
`march` and `battle` are staged at a real choke of the map, with no AI seat
([the choke scenarios](game-score-chokes.md)). A fifth, `scouts`, is played by hand only.
Instructions are counted by Callgrind in a short slice of every window
([below](#counted-instructions)). The `game-score` job of CI
writes the game score into the pull request's performance comment ([below](#in-ci)).

## Run it

```sh
make game-score                                 # the four scenarios, 1 worker and this machine's cores
make game-score GAME_SCORE_ARGS='--scenario late --workers 1,4'
make game-score GAME_SCORE_ARGS='--scenario natural --ticks 3000'
make game-score GAME_SCORE_ARGS='--package-directory <dir> --map-hash <64 hex digits>'
make game-score-pr                              # this branch against its merge base, by hand: the table of the CI comment
```

The package is the owner's Anatolia map: centre 39N 34E, 960 km a side,
compression 240:1, 2,000 tiles, year 600, seed 1, profile `circa600_v1`. It is
generated from the cached geodata sources (`make game-map`, see
[the geodata workflow](../geodata/workflow.md#the-owners-pinned-map-make-game-map))
and never published: one source layer is CC BY-SA 4.0. CI gets it from the Actions cache, seeded
from a private draft release ([in CI](#in-ci)). The default directory is
`packages` in the [shared home](#the-shared-home), which every worktree and every
container sees. Any other package works too, down to a synthetic one.

| flag | meaning | default |
| --- | --- | --- |
| `--scenario` | `natural`, `late`, `march`, `battle` or `scouts`; one flag, one scenario | every scenario of the map but `scouts` |
| `--package-directory` | where `<hash>.json` and its pages are | `packages` of the shared home |
| `--map-hash` | the package to play on | the only package of the directory |
| `--seats` | seats, all played by the Rust AI (a staged scenario has the seats of its armies) | 100 |
| `--ticks` | ticks played (ten ticks are one game second); a window that does not fit is left out | the scenario's own |
| `--seed` | seeds the village layout | 1 |
| `--late-percent` | scale of the late-game recipe in percent | the scenario's (100) |
| `--workers` | worker counts, 0 for this machine's cores; one process each | `1,0` |
| `--hash-every` | hash the world every this many ticks | the scenario's (10) |
| `--sample-every` | take the census every this many ticks | the scenario's (50) |
| `--no-orders` | keep no order log: time the run as a live server runs | off |
| `--parallel` | play every run at once, one process each (all scenarios at all worker counts): by hand only: a pull request plays them in turn, as the late stage's games do not fit 4 GiB together (#1408) | off |
| `--out` | the JSON report | `.cache/game-score/game-score.json` |
| `--survey-chokes`, `--survey-at x,y` | survey the map for chokes instead of playing it (written to `chokes.txt` beside `--out`), and measure the neck at a tile in full | off |

## Scenarios

A scenario is data (`game_score/scenarios/`): how the match starts, how many
ticks are played, which windows of them are reported. The runner plays every
scenario the same way, so a new one is one more constant, plus a `Start` when it
needs another beginning.
The whole run is always reported too, as the window `whole`.

| scenario | start | ticks | windows (ticks) | why these |
| --- | --- | --- | --- | --- |
| `natural` | one village per seat, as `POST /match` places them; 100 seats, seed 1 | 10,000 (16 min 40 s) | `early` 1,000 to 3,000, `middle` 8,000 to 10,000 | 200 ticks show nothing: 400 units, no delivery, no fight. From tick 1,000 on, deliveries and orders fill the early window; the first real fights are in the middle one |
| `late` | the owner's late game on every village (`late_game.rs`) at 100 percent: about 9,600 units; 100 seats | 1,200 (2 minutes) | `late` 600 to 1,200 | the first minute is the warm-up: 3,800 villagers walk to work at once and the AI brains take their first decisions. The Steward and the General start working and the armies meet in the second minute |
| `march` | 800 Militia on one bank of a real choke (a river ford), one formation move to the other | 2,400 (4 minutes) | `crossing` | the ability to cross a choke, with nothing else going on ([chokes](game-score-chokes.md)) |
| `battle` | two armies of 400 (melee and ranged) sent across the same choke from opposite banks, attack-moving | 4,500 (7.5 minutes) | `fight` | a fight that always happens, in the narrows |
| `scouts` | `late` with 400 scouts more, four a seat, that explore on their own; played only when named, by hand | 1,200 (2 minutes) | `start` 0 to 600, `riding` 600 to 1,200 | a change of how scouts choose where to ride: the rows `scout_regions`, `scout_rides`, `scout_failures` and `scout_escapes` show next to nothing in the other scenarios |

`late` runs at the full recipe: it starts in 7 s, so the scenario takes under a
minute at one worker (see the measured times below). Nothing is scaled and no
nightly copy is needed.

The Steward, the General and the Vassal do no work in `natural`: in 16 game
minutes no seat gets one (each costs a castle and 1,000 food and 1,000 gold, see
`crates/ai/src/play/management.rs`). `late` shows the Steward and the General.
The Vassal does nothing in either: the AI sends one only where a castle is
threatened.

## The numbers

Each is a whole number per window (`service`), the same at any worker count.

| number | how it is measured |
| --- | --- |
| units alive, buildings standing, villagers, villagers standing idle | the census at the end of the window; idle is a mean of the samples inside |
| units produced, buildings begun | ids that showed for the first time (ids only grow, so no count of deaths is needed); a building counts as soon as its foundation stands, and by kind in `counters.buildings_begun_<kind>` |
| arrival: marches given and how they ended, share arrived, march to arrival (p50, p95 in ticks); short orders and chases apart | [marches, short orders and chases](game-score-orders.md) |
| order to first step (p50, p95 in ticks) | ticks from an order showing to the unit's position changing. An order the engine answers when given steps in the same tick: 0 |
| movement and planning work | route orders, searches started, answers when given, cache hits, orders stuck, expired and approached (differences of `RouteMetrics`); movers waiting for a route, their wait p95 and the longest wait, at the end and the worst at a sample |
| management units | the Steward's and the General's `StewardWork` and `GeneralWork`, summed over the ticks; orders by issuer (`OrderDemand`) for the Vassal, the Rust AI, the automations and the others. The Vassal keeps no per-tick work counter: its orders are its work. The Rust AI's applied commands by kind (`ai_commands`) come from the order log, so they are empty with `--no-orders` |
| fights | hits, attacker-ticks, attack searches, first blows after contact and the ticks they waited (all summed over the ticks), kills and losses of every seat (a loss may be a building) |
| economy | food, wood, gold and stone delivered, every tick, from `recent_deliveries` (below) |
| viewer | in `natural` and `late`: the messages and encoded bytes the scripted person received, and the bytes per tick; beside them, in the costs, the server's fan-out phases (`fanout_wait`, `viewers`, `frame`, `session_views`, `delivery`) in milliseconds |
| choke, battle | in `march` and `battle` only: units across the line of the choke, the neck's throughput, standing still in the neck, arrival at the goal; the first blow, who fought and who only queued, who survived ([chokes](game-score-chokes.md#the-numbers)) |

The cost of a window (`cost`) is twofold:

- **The instructions counted**, `cost.counted`, when the run counts. They are
  the cost rows that compare between runs (below).
- **Wall time and memory.** These are noisy and never compared between runs:
  seconds inside the ticks, tick milliseconds (mean, p50, p95, p99, max), and
  peak resident memory at a census sample. The pull-request comment shows them
  last, under a label that says they are runner timings and are not comparable.

### Counted instructions

Owner, 2026-11-30: "I don't see instruction counts, just tick speed, which is
known to be unreliable on shared runners" (#1109, step 4b). With
`--count-slice <ticks>`, every scenario is played once more per window at one
worker, under `valgrind --tool=callgrind` with instrumentation off
(`game_score/counted.rs`). Each play counts `<ticks>` ticks of its window, 11
apart (side by side until 2026-12-26: those counts do not compare):
instrumentation, which every thread shares, is on during those and off between
them. At the end Callgrind writes one file per thread, added up.

**Every thread since 2026-12-03 (#1109 step 10).** The tick works on the
runtime's blocking threads and the rayon pool, not on the thread that runs the
loop. Callgrind's collect switch and its zero and dump requests act on the
calling thread alone, so until then the row counted the loop's glue: on the
early stage of england, 5.2M instructions a tick, against 105M a tick for every
thread (2,096,739,609 over ticks 1,201 to 1,220, the same as Valgrind's own
total). Two counts of that window differed by 0.07%: thread scheduling under
Valgrind is not exactly repeatable. The `whole` window is not counted: its first
ticks are, in a game laid from a list, the start-up of the restored game (4.0G
instructions a tick on that early stage), not a tick of the game.

The window then holds:

- `cost.counted.per_tick`, every thread;
- `cost.counted.per_tick_main`, the loop's thread only (Callgrind's thread 1);
- `cost.counted.phases.*`, by phase of the tick, in a build with line tables
  ([phases](phases.md));
- `cost.counted.per_tick_per_unit`, per unit alive at the window's end, so
  that a game that does more is not read as a regression;
- the total, the ticks counted and the ticks they span, hidden.

`--count-twice` counts every slice in a second, separate play (`again`), and
the comment says how many windows gave the same count. The CI job counts 20
ticks wherever Valgrind is installed (its image has it), and twice on a push
to `dev`, so every pull request's merge-base column carries the proof. By hand,
`make game-score-counted` plays `GAME_SCORE_ARGS` in an image that has Valgrind.

Measured on the owner's Mac (arm64, OrbStack) on the `late` game of about 9,600
units: 200 ticks took 17 s natively and 117 s under Valgrind with counting off.
Setup takes about 86 s of that. A counted tick takes about fifty times its
native time.

The efficiency rows (`efficiency`) are the cost for each unit of service: per
arrival, per 1,000 resources delivered, per hit, per unit produced. They are
computed from the instructions when the window has them and from the tick
milliseconds otherwise, and `basis` says which. Wall time on a shared machine
moves by tens of percent, so read them as a ratio between two runs of one
machine.

### Why deliveries are read every tick

`recent_deliveries` is a window of twelve buckets of five game seconds: the
bucket of the current tick and the eleven before it. It is not a clean minute.
Read at tick 600 it holds ticks 50 to 600, so reading it every 600 ticks leaves
five seconds out of each minute; read at tick 599 it holds one whole minute, but
only at that tick. The observer reads it after every tick instead. The change
of the window is the tick's own credits minus the bucket that left it when a
bucket ended, and that bucket is a sum of ticks already known, so each tick's
credits come back exactly, with no engine change. A tick where that bookkeeping
contradicts itself is counted in `income_faults`, which stays 0.


### The scripted person

Owner, 2026-11-30: one simulated human player (#1109, step 3). In a match, seat 0 is a
person, not an AI (`crates/server/src/gameplay_match/headless/human.rs`). It joins as a
browser's `Hello` does, through an in-memory channel in place of the socket. It subscribes
a 64 by 36 tile view: on its home, then each of the eight directions 40 tiles around it, one
every 30 ticks. Every 300 ticks it moves its four lowest-id units to where it looks. All of it
follows the tick number and its order budget counts game ticks, so two runs stay one game.
The messages are encoded after the timed tick, since a socket encodes on its own task.
The other 99 seats are the Rust AI.
`--unwatched still` (row 3 of #1370) keeps every unit outside that view in place;
`--unwatched no-economy` (row 4) also stops the economy of land outside it: no Steward visit,
no villager job, no villager route. Probes only, never a real game. The rows `size.units_in_detail` and `size.units_as_groups` count units inside and outside the watched set of #1370 B1 (`watched_provinces`: the provinces of the view's chunks and the ring around them, and of every fight of the person's units): what office mode would group.

## Reading the files

`.cache/game-score/game-score.json` is the report, `"schema": 1`:

```text
schema, name, table                    the table is what the terminal shows
header                                 revision, command, map_hash, cores, load, orders_recorded
scenarios[]
  id, what, note, seats, seed, ticks, hash_every, sample_every
  start                                {kind: "fresh"} or {kind: "late_game", percent}
  measured_at_workers                  the numbers below come from the first run
  windows[]
    id, from_tick, to_tick             ticks from_tick + 1 through to_tick
    service                            whole numbers, the same at any worker count
      size, arrival, planning, management, fights, economy
      choke, battle                    only in a staged scenario (march, battle)
    cost                               wall time and memory: instructions, tick_seconds, tick_ms, peak_memory_mib
    efficiency                         basis, unit, per_arrival, per_thousand_resources_delivered, per_hit, per_unit_produced
  series[]                             one entry per game minute (600 ticks; the last may be shorter)
    minute, from_tick, to_tick, service, cost
  determinism
    holds, fixed_workers
    runs[]                             workers, native_seconds, setup_seconds, tick_seconds, ticks_per_second,
                                       slowest_tick, peak_memory_mib, orders, final_hash
    against[]                          each run against the first: same_hashes, same_orders, same_numbers, first difference
    diagnosis                          the replay with a hash at every tick, when runs differ
```

A reader compares two reports by `service` exactly and by `cost` and
`efficiency` as ratios. Percentiles are nearest-rank over whole ticks. The
children's own files, with the order log of each run, are in
`.cache/game-score/children/`.

## The table

The terminal table is the one the pull-request comment shows: a block per
scenario, one line per number, one column per window, in plain words, about
thirty lines a scenario. The per-minute line under it shows resources
delivered over the game.

## Determinism

The same match at 1 worker and at N workers must give the same hash at every
hashed tick, the same orders in the same order and the same numbers: that is
the rule of [the working agreement](../../AGENTS.md), and it is the first thing
the game score proves, for every scenario. `make game-score` fails when two
runs differ. It then replays both with a hash at every tick, up to the first
tick that differed, and says in the report which tick that is, whether the unit
and building counts differ there or only the world state, and the first order
that differs. Numbers that differ while the hashes agree are reported and do
not fail the run.

A scenario that is not the same game at every worker count carries
`fixed_workers`: it is played twice at that count and the report says so in its
`note`. All four scenarios are the same game at 1 and 4 workers today.

The engine fixes its thread pool once per process, so each worker count plays
in a child process of its own.

## The shared home

One folder serves every worktree of a checkout and every container: `aoe-game-score`
in the common Git directory, beside `aoe-cargo`. The Makefile already mounts that
directory in every container (it is where `aoe-cargo` lives), and Git never tracks it.
Under `make` this is the only home: the containers mount the checkout and the common Git
directory and nothing else, and the goals do not pass `AOE_GAME_SCORE_HOME` to them. That
variable names another home only for the harness binary run directly (the tests, a machine
whose common directory is on a slow disk).

```text
aoe-game-score/
  packages/            the map package: `make game-map` writes it, `make game-score` reads it
  results/<key>.json   the results cache, one entry per game state (see below)
  base/                the scratch worktree the merge base is built and played in
  base.lock/           present while a run uses base/: one merge base at a time
```

`make game-map` and `make game-score` use `packages` by default; `--package-directory`
and `AOE_MAP_PACKAGE` still name another place. CI names its own: the map of the stage
lists, `.cache/benchmark/map`. The geodata sources (7 GB) stay in `.cache/geodata` of the checkout.

## In CI

The owner, 2026-11-27: "The performance comment should measure things like arrival,
movement work, planning, fights, death numbers, ability to cross chokes, resource
gathered over time, management unit works, amount of work at different scale scenarios
[...] I want my coding agents to stop fighting the CI and, instead have it work on their
side and really show if work is going in the right direction." And on 2026-11-30, when
none of the thirty latest pull requests carried a game score: "I am limited by ram and cpu
on the machine where my agents run. I want you to limit what agents run locally and run
more on the CI." So the game score runs in GitHub's CI, as the `game-score` job of
[`ci.yml`](../../.github/workflows/ci.yml), and its result is the first section of the
performance comment that CI already writes on every pull request. `make ship` does not run it.
The job checks for [unexplained key regressions](#explaining-a-move-that-was-intended). The game is deterministic,
so the `service` numbers do not depend on the machine.

```sh
make ci-explain             # says "game-score: runs because ..." or "skipped because ..." for this branch
make game-score-pr          # by hand: the same table, played on this machine (no comment, no job)
```

1. **When it runs.** The job is selected like the others, by the `game-score` rule of
   [`gates/ci-rules.json`](../../gates/ci-rules.json) ([CI selection](../ci-selection.md)): a changed
   path in the build closure of `aoe-server` (simulation, Rust AI, map, protocol, SDK, core, scenario),
   or one of the rule's inputs, or the harness's `game_score` and `perf_comment` modules. A push to
   `dev` always runs it, and leaves its numbers as the reference for pull requests (below).
2. **The stages and their map.** The stages of the nightly benchmark game play one after the other in one
   `game-stage` job on an ordinary pull request (60, 90 and 180 minutes at most). A push and a run by hand play them in
   two: early then middle (150) and late (180), 240 and 300 when counted by phase (every stage counts instructions). Then `game-score` joins their sections into the comment (`make game-score-join`, [stages](benchmark-stages.md#pull-requests)).
   A stage job restores the newest `benchmark-stages-…` entry of the Actions cache: the stage lists
   and the map of their place, stored by `benchmark-nightly.yml`; nothing derived from the geodata
   is published. Without a list its part says "not played" and the job passes. The owner's
   Anatolia map and its four scenes (`natural`, `late`, `march`, `battle`) are no longer in CI:
   `make game-map` and `make game-score` play them by hand.
3. **The branch.** Its stage's scenario (by hand: every scenario of the set) at 1 and 4 workers (the determinism check: two different
   counts; `Real::CI` in `crates/harness/src/game_score/pr/real.rs`), every run in a process of its own
   one after the other (not `--parallel`: the late stage's children peak at about 1.8 GiB each, #1408), by the release binary the job built (`make game-score-ci`). The
   commit is the one the runner checks out: for a pull request, GitHub's merge of the branch into
   its base.
4. **The merge base, without paying for it every time.** The `service` numbers are a function of the
   game's code, the map and the scenarios, so a result is stored under a hash of exactly those, not
   under a commit: every file (path and Git object id) of every crate in the build closure of the
   server and of `crates/harness/src/game_score` (scenarios, counters, report schema), `Cargo.toml`,
   `Cargo.lock`, `rust-toolchain.toml` and `crates/harness/Cargo.toml`, the map hash and the report
   schema, less the files the rule's `ignore` globs name (tests, benches, examples and `.md` files
   of a crate): a change to those does not run the job, so it cannot change the key either. Two
   commits with the same game code share one entry. A push to `dev` plays its game state unless an
   entry for the key exists, and uploads it as the artifact `game-score-<16 digits of the key>`
   (30 days). A pull request looks for the artifact of its merge base's key, made by a run of
   `dev` and not expired, and uses it. It looks again just before it would build the merge base, as `dev` may have
   finished meanwhile; that look takes only what that very commit made. Without one, the job builds the merge base in a scratch worktree, into
   its own `target/` with copies of the outside libraries, and plays it at one worker, then compares.
5. **The comparison.** A table per scenario, always visible: one line per row of
   `gates/benchmark/rows.json` (costs first), one column per window, each cell the merge
   base's value then this branch's ([benchmark rows](benchmark-rows.md)). `service` numbers
   are compared exactly. Wall time and memory are the cost rows, never judged: a reference made
   on another runner has other wall times. The terminal lists every number that changed. A cost per unit of
   service (`efficiency`) is judged only when both sides counted instructions
   (`cost.instructions`), which no run does yet. A scenario whose definition differs between the
   two sides (ticks, seats, seed, windows) is not compared, and says why.
6. **The verdict.** The section's first lines say which case it is.
   - **Same game**: every `service` number is the merge base's. Nothing is judged (a cost per
     unit of service on instruction counts will be, exactly, once a run has them).
   - **Different game: N numbers moved, M beyond their usual spread.** A deterministic game is still
     chaotic: any change of behaviour perturbs every number a little, and one seed is one sample. That
     holds for the instruction total too, and the table says so under it: #2834 moved the late total by
     +6.7 percent, and by -8.6 percent one base later (#2911). So a judged number (share of marches
     arrived, march to arrival and order to first step p95, movers waiting, wait for a route, route orders
     stuck or expired, idle villagers, resources delivered; in the staged scenarios units across the line,
     the crossing rate, standing still in the neck, units waiting, first blow, units that only queued)
     gets a row of the second table only when it moved beyond what it does across seeds on the same code
     ([the usual spread](#the-usual-spread)): by more than twice its measured spread, never under 5
     percent, and by more than a minimum absolute move (the range it showed across the seeds, and for a
     small count 10, for a delay 3 ticks). Better moves are held to the same tolerance.
   - **A red stage is played again**: when a key effect of a nightly stage is worse beyond its spread,
     both sides play seeds 2 to 5 too and the middle values are compared, at the same tolerance (`ci/seeds.rs`). Only the two rows that one unit decides (`ONE_UNIT` in `pr/spread.rs`: the longest wait for a route, the longest stand still in a neck) take the wider of two ranges as their least move: the measured one, or that of the merge base's own five games. Such a wait is 7 ticks in one game and 1,239 in the next. Sums, shares and counts keep the measured range.
   - Determinism (the same at 1 and 4 workers) and crash lines follow either way.
7. **What fails the job.** A crash, worker disagreement, a breached limit, a missing stage outcome
   or a worse key row beyond its tolerance without a PR explanation. A failed PR read blocks a flagged run.
   Reference and comment errors are logged. When the map is the package of `dev`'s
   generator and the branch changes map generation, a crash may be that old package: the section
   says so and the job passes.
8. **Where it shows.** The performance comment of the pull request
   (`<!-- aoe-perf-comment -->`, one per pull request, edited in place) starts with the game
   section: the [cost against recent pull requests](benchmark-stages.md#the-cost-against-recent-pull-requests), the verdict, the numbers beyond their usual spread, the full table folded, and what the
   run cost. The `target-performance` job writes the rest of the comment. Each of the two jobs
   writes its own part when it ends and keeps the other's part as it finds it, when that part
   is of the same run (`crates/harness/src/perf_comment/blocks.rs`): a part the other job has not
   written yet is a sentence that says whether the job is running, did not run for this change,
   or ended badly, so a pull request that selects only one of the two jobs still gets its
   comment. Two writes within a second of each other can land one over the other: five seconds
   after its write a job reads the comment again and, when its own part is gone, writes once
   more from what it now reads (`settle.rs`, `AOE_COMMENT_SETTLE_MS`). The job summary of a run shows the section and the terminal table too.

The job's token reaches the orchestrating process (the reference, the comment) and not the build or
the games of the code under test: the build runs in a container that has no token, and the orchestrator takes
the token out of the environment of every child it starts. Only a run of the repository's own `dev` makes a
reference.

### What it costs

Measured on a runner of GitHub Actions (`ubuntu-24.04`, four cores) through the job's own runs on 2026-11-30
(the games play eight at a time, `1,4` workers, in a container capped at 4 GiB; the memory of the eight is about
1.7 GiB). The first run of this change had a cold Rust cache, which is the worst case; with a warm cache the
release build loses the compile of the dependencies (about the 1 min 10 s that the merge base's build, which
finds them, is shorter than the first build).

| case | job | its parts |
| --- | --- | --- |
| real map, no reference of `dev` for the merge base (run 46339598304) | 12 min 35 s | release build 3 min 59 s; the branch's eight runs 3 min 7 s (`natural` at one worker 187 s, 34 s of them its start; `late` 165 s; `march` 9 s; `battle` 28 s); the merge base's build 2 min 48 s and its two runs 1 min 49 s |
| a reference exists for the merge base | about 7 min cold, 6 min warm (the parts above less the merge base's build and runs, 4 min 37 s) | release build, the branch's eight runs |
| no map in the cache (run 46338450755) | 6 min 8 s | the release build, then "map unavailable" |

`natural` keeps its 10,000 ticks: the miss path fits the budget of 12 minutes with a warm cache, and 1 against 4
workers is not too slow on four cores, so neither the scenario nor the pair of worker counts was cut.

### Explaining a move that was intended

For each worse key row beyond its usual spread, fix the regression or explain it in the PR
description and rerun the failed job. The join checks the live description against the stage
artifacts. Changes in hits and kills have no better side and need no explanation.

```text
game-score: stage-late/measure arrived -12% because the AI now waits for its escort before it marches
game-score: natural/early first-step-p95 +20% because orders go through the new planner queue
```

`<scenario>` or `<scenario>/<window>`, the number's name, the change in percent against the
merge base, `because`, a reason. Without a window the line covers every named window of the
scenario (`whole` is shown but not judged). The names: `arrived`, `arrival-p95`,
`first-step-p95`, `waiting`, `wait-p95`, `stuck`, `expired`, `idle`, `delivered`,
`crossed`, `crossing-rate`, `first-crossing`, `last-crossing`, `waiting-near-side`,
`still-inside`, `at-goal`, `first-blow`, `queued`,
`cost.counted.per_tick_per_unit`, `cost-per-arrival`, `cost-per-resources`, `cost-per-hit`, `cost-per-unit`. A move with such a
line is shown as explained, with the reason; one without says "moved beyond its usual spread
(one seed)", or "(the middle of five seeds)" after a replay, and the line it would take. A line that understates the move says so, one that
matches no move beyond its spread is listed, and so is one whose name is unknown. The job reads
the description of the pull request from GitHub when it runs, so a line added later counts at
the next run.

### The usual spread

How much a judged number moves when the game has not changed: the same code played at seeds 1
to 8 (one worker, every scenario of the set), `dev` at the commit named in
[`scenarios/spread.json`](../../crates/harness/src/game_score/scenarios/spread.json), which the
verdict reads. It sits beside the scenarios because it is a property of them: a test fails
when a scenario, a window or a judged number has no entry, so changing a scenario means
measuring again, and the file is part of the results cache key. The measure is robust, the
median absolute deviation over the median (MAD / median, percent), with the range across the
seeds beside it; the tolerance column is what the verdict applies. A number nobody measured is
judged at 25 percent.

```sh
for n in 1 2 3 4 5 6 7 8; do
  make game-score GAME_SCORE_ARGS="--seed $n --workers 1 --parallel --out <directory>/seed-$n.json"
done
make game-score-spread GAME_SCORE_SPREAD_ARGS="--reports <directory> --commit <sha> --date <YYYY-MM-DD>"
```

Measured on 2026-12-25 at `0990d2573` (the branch of #2706 on `dev` `b60ff58e9`, which changes how
the score counts and nothing a game does), on the Anatolia map, seeds 1 to 8, one worker. The 100-seat scenarios of this page
are below; `march` and `battle` are in [the choke scenarios](game-score-chokes.md#the-usual-spread):

| scenario | window | number | median | spread (MAD / median) | range | tolerance |
|---|---|---|---|---|---|---|
| late | late | share of marches arrived | 84.5% | 1.4% | 82.8% to 89.6% | 5% and 6.8% |
| late | late | march to arrival, p95 (ticks) | 768 | 8.5% | 679 to 871 | 17% and 192 |
| late | late | order to first step, p95 (ticks) | 9 | 0.0% | 8 to 9 | 5% and 3 |
| late | late | resources delivered | 12,405 | 1.8% | 12,042 to 13,138 | 5% and 1,096 |
| late | late | route orders expired | 0 | 0.0% | 0 to 0 | 5% and 10 |
| late | late | route orders stuck | 26.5 | 28.3% | 18 to 170 | 57% and 152 |
| late | late | wait for a route, p95 at the worst sample (ticks) | 7 | 7.1% | 6 to 636 | 14% and 630 |
| late | late | movers waiting for a route, peak | 4.5 | 11.1% | 4 to 6 | 22% and 10 |
| late | late | villagers standing idle | 3.0% | 27.9% | 2.1% to 6.0% | 56% and 3.9% |
| natural | early | share of marches arrived | 88.8% | 1.7% | 86.5% to 94.6% | 5% and 8.1% |
| natural | early | march to arrival, p95 (ticks) | 1,224 | 11.0% | 850 to 1,526 | 22% and 676 |
| natural | early | order to first step, p95 (ticks) | 8.5 | 5.9% | 8 to 9 | 12% and 3 |
| natural | early | resources delivered | 32,447 | 0.3% | 31,863 to 32,813 | 5% and 950 |
| natural | early | route orders expired | 0 | 0.0% | 0 to 0 | 5% and 10 |
| natural | early | route orders stuck | 36 | 27.8% | 12 to 63 | 56% and 51 |
| natural | early | wait for a route, p95 at the worst sample (ticks) | 1 | 100.0% | 0 to 64 | 200% and 64 |
| natural | early | movers waiting for a route, peak | 1 | 0.0% | 0 to 1 | 5% and 10 |
| natural | early | villagers standing idle | 0.1% | 100.0% | 0.0% to 0.4% | 200% and 1.0% |
| natural | middle | share of marches arrived | 89.8% | 1.4% | 86.0% to 91.5% | 5% and 5.5% |
| natural | middle | march to arrival, p95 (ticks) | 411.5 | 1.7% | 358 to 440 | 5% and 82 |
| natural | middle | order to first step, p95 (ticks) | 9 | 0.0% | 9 to 9 | 5% and 3 |
| natural | middle | resources delivered | 101,485 | 2.4% | 96,130 to 105,734 | 5% and 9,604 |
| natural | middle | route orders expired | 0 | 0.0% | 0 to 0 | 5% and 10 |
| natural | middle | route orders stuck | 430.5 | 34.3% | 279 to 1,026 | 69% and 747 |
| natural | middle | wait for a route, p95 at the worst sample (ticks) | 5.5 | 45.5% | 3 to 729 | 91% and 726 |
| natural | middle | movers waiting for a route, peak | 1 | 0.0% | 1 to 3 | 5% and 10 |
| natural | middle | villagers standing idle | 0.5% | 11.1% | 0.4% to 0.7% | 22% and 1.0% |

What it says. Stable across seeds, so a move of them is worth a line: the share of marches
that arrived (spread 1.4 to 1.7 percent, though one seed of `early` is 6 points over the median)
and the resources delivered (0.3 to 2.4 percent). The march to arrival p95 is as stable in the
`middle` of `natural` (2 percent) and less so in `late` (8 percent) and `early` (11). The share of
idle villagers is small: a move under a percentage point is nothing. Not stable at all, so a move of
them says little on one seed: the route orders stuck (28 to 34 percent), the p95 of the wait
for a route at the worst sample (7 to 100 percent, and up to 729 ticks on one seed), the hits
landed (11 to 30 percent) and the kills (22 to 40 percent). Their tolerance is wide on purpose:
the verdict looks at them only for a move no seed showed.


## What it measured on the owner's map

Seed 1, 100 seats, 2026-11-27, the OrbStack machine of the owner's Mac (14
cores), through `make game-score`. The numbers per window are in the pull
request that added the scenarios.

| scenario | 1 worker | 4 workers | of which start |
| --- | --- | --- | --- |
| `natural`, 10,000 ticks | 54 s | 46 s | 5 to 6 s |
| `late`, 1,200 ticks | 55 s | 44 s | 7 s |
| `march`, 2,400 ticks | 1.3 s | 1.4 s | 0.5 s |
| `battle`, 4,500 ticks | 5.6 s | 5.7 s | 0.8 s and 0.4 s |

These are runs on a quiet machine (load average 2.6 to 4.4). The same scenarios
took 86 s and 107 s (`natural`) and 91 s and 77 s (`late`) on a machine shared
with other builds, so wall time moves by half and more, and at 4 workers a busy
machine can be slower than at 1. The game numbers are the same on a busy and a
quiet machine; they change when the game changes (the route planning of #1122
moved them a little). Every scenario is inside the two-minute budget of a
pull-request scenario at one worker count; the two staged ones need no world of 100 villages
and cost seconds ([the choke scenarios](game-score-chokes.md)).

## What is not here yet

Memory per unit; a measured spread for the counted rows, so that one can be
bold; benchmark states taken from nightly long games (#1109, steps 5 and 6),
which count the same way; the gate.
