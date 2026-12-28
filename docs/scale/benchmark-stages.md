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

A pull request plays from a stage (step 6): 1,200 ticks to settle, then 600
measured.

## A stage is a list, not a save

A stage is a list of what is on the map: each player's age and stockpile, each
finished building, each unit, and what was taken from each tree, bush and mine (`StageList`,
`crates/simulation/src/game_world/snapshot/stage.rs`). A save holds the
engine's whole state in a format whose version changes with the code. A list
can be laid on the map again by later code: `GameWorld::apply_stage_list` on
the bare map, then `HeadlessMatch::from_stage`. That gives one seat to each
player that still has a unit, and the first seat to the person. The AIs start
again from what they own; their thinking is not stored. A unit or building
that finds no room is counted as skipped.

## The chain of jobs

A GitHub job lasts six hours at most. `make benchmark-tournament` plays until the
last stage, or until its budget runs out (`job_minutes`, 320: the build, the map and the caches take the rest of six hours). In that case it
writes `checkpoint.json`, the drawn field, scores so far and a save of this
job's game in the private chain cache. The next leg restores the full save,
keeping the original seat numbers and defeated players. Programs start again
with no private memory. A forfeit stays out. There are four jobs at most.
The lists go to `.cache/benchmark/stages`.
Each one records the place, the map's hash, the commit and the game's tick.
They lie on a map that carries a CC BY-SA 4.0 layer, so they stay as private
as the maps ([licences](../geodata/licences.md)).

Measured on the owner's Mac (OrbStack, release build) on Anatolia:

- **From the start:** 15 minutes reached tick 42,446. It took the early stage
  at tick 18,000 (5,073 units, a 589 KB list) and a checkpoint at 42,446
  (9,284 units, 1.3 MB).
- **Resumed from that checkpoint:** 3 more minutes reached tick 49,280 (9,119
  units).

That is about 40 ticks a second at this size, so the 216,000 ticks need hours,
not days.

A standalone `make benchmark-stages` exercise with `--from <checkpoint.json>`
says how many buildings and units of the checkpoint found no
room. A unit sheltered in a building is one of them. A checkpoint of another
list version, or one played on another map than the pool's, is refused: the
game is played again from the start.

## Every night

[`benchmark-nightly.yml`](../../.github/workflows/benchmark-nightly.yml) runs
as planned for 15:47 UTC (GitHub starts it hours later), and by hand.

- **The plan job** (`make benchmark-nightly-plan`) names the place of the day,
  its map and the exact commits of `dev` and the public AI repository.
  The game runs every night. The key of each completed game includes the
  run and attempt, even if the place, game code and stages are unchanged.
  Pull requests restore the newest completed `benchmark-stages-` entry.
- **Up to four legs**
  ([`benchmark-leg.yml`](../../.github/workflows/benchmark-leg.yml), six hours
  each) chain the game. Each leg does the following:
  - fetches the map from the private draft release `benchmark-pool`
    (`make benchmark-nightly-fetch`), and refuses it if the release is not a
    draft;
  - checks out public AI sources without retaining credentials, restores
    the preceding leg by its exact key and plays with `--resume` in a
    networkless container. The fetch token belongs to the map step alone.
  - leaves its lists in the cache. Only the completed league score sheet
    leaves the job as the `nightly-league` artifact.
- **The summary job** writes the morning summary to the run's page: the place,
  the map, the commit, and each stage's tick, players, buildings and units
  (`make benchmark-nightly-summary`). When the game reached its last stage, it
  stores the lists under the key, where pull requests find them (step 6).

- **The film job** draws the [film of the night](nightly-film.md) from the notes the legs left.

The lists stay in the Actions cache, never in an artifact. For a branch check,
dispatch with `league_trial=true`. The legs hand off at tick 900 and end at
1,800. The trial film and scores have separate names and publish no PR lists.

Start with 100 on the rotating map. The summary gives peak container memory
across legs (including AI builds) and wall minutes of play per game hour.
On the four-core, 16 GB runner the ordinary container cap is 4 GiB without
swap. Four legs allow 320 minutes of play each for six game hours. A short trial cannot establish
the late peak. Moving to 200 requires a whole-world package in the pool and
evidence that the larger field fits both limits.

A leg's log gives the wall time of each phase over the last `measure` ticks before a stage, and
how many units overlap there, standing and marching. A list keeps no orders, so all of them stand
once it is laid: set these lines beside those of `make game-score` on the same list to tell what a
phase costs in the game that never stopped. A leg that restarted too recently to settle and measure
prints `not measured: restarted N ticks before` instead of the times.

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

## Pull requests

On a pull request without phase profiling the `game-score` rule runs early, middle and
late on one runner, with 60, 90 and 180 minutes respectively. They share the release
build of the branch and, on a reference miss, of its merge base. The runner restores
the same lists for all three and still attempts later stages if a stage fails.
This saves one setup and up to two release builds at the cost of serial play.
The join still requires all three outcomes.

Push and dispatch runs keep two jobs (150 minutes for early and middle together,
180 for late). A request for phase profiles or the daily run keeps two jobs with
240 and 300 minutes because it also needs builds with line tables.
Every stage counts instructions with Callgrind: Valgrind replays a stage at about 3.7 times its native pace, which cost 35 minutes a side on the late stage (137k units, 12-08), twice on a push to `dev`. A description line `game-score-count:` or the daily run adds the phases and the functions (a build with line tables, [phases](phases.md)). Each restores the newest `benchmark-stages-…` entry of the Actions cache (the
lists and their place's map: a job that runs pull request code gets no token that lists the draft
release), and runs `make game-score-ci GAME_SCORE_CI_ARGS="--stage <id> …"`: its stage against
the merge base, keyed by the game code, the map, the scenario and the list's hash, so another
night's list is another game state and a push to `dev` leaves the reference of each. The
`game-score` job then joins the three sections into the performance comment
(`make game-score-join`) and fails when a stage crashed, played two different games at two worker
counts, breached a limit, left no outcome or has an [unexplained key regression](game-score.md#explaining-a-move-that-was-intended). A stage's seed is the order its units are
laid in (#1109 step 11): until 2026-12-03 a stage game used no randomness and every seed played
the same game. Five seeds of england's early list (laid locally, 4,282 units) now spread: share
of orders arrived 83.4% to 85.5%, resources delivered 44,314 to 45,591, route orders stuck 5,450
to 6,129, wait for a route at the worst sample 572 to 593 ticks. A stage is judged with the spread
of its very list when the night measured one (#1109 step 11b): after the summary and the browser
jobs, the `spread` job of `benchmark-nightly.yml` plays every stage at six seeds on the night's
commit (`make benchmark-spread`, one worker each). The first seed of each stage runs alone. The
largest peak observed so far sizes the remaining batches against the container's memory cap and
available cores. The job writes `spread.json` beside the lists with the hash of each list and saves a newer
`benchmark-stages-…-spread` entry, which the stage jobs restore. A stage job uses it only for the
list it was measured on, and its comment says which spread it used; otherwise a number is judged at
the unmeasured 25%.

## The frozen late games

The nightly game changes its field and place every day and starts from what the code of
that day made of it, so its cost says little from one night to the next: on
26 December 2026 the owner's game of 300,000 units cost four times what it did
four days before, and the counts of the pull requests between them had shown
8 % at most. So late games are also kept as they stood and replayed every night. Only the code changes.

| Place | Units | Played on | Rows a night |
|---|---|---|---|
| england | 67,658 | [2 December](https://github.com/Anko59/AoeWorld/actions/runs/46920042827) | 1 and 2 |
| pannonia | 179,432 | [23 December](https://github.com/Anko59/AoeWorld/actions/runs/51277381301) | 1 |

`gates/benchmark/reference.json` pins each one's source revision, map hash and
unit count. The lists and their maps lie in the private draft release
`benchmark-pool`.

The `reference` job of the nightly workflow plays them on `dev`, one after the
other, independently of the rotating game. Row 1 uses the
scripted person's normal view. Row 2 tells the simulation the person watches
the whole map while keeping the same camera, orders and delivery. A manual run
can request rows 3 and 4 with `reference_probes`. For scheduled runs, set the
`AOE_REFERENCE_PROBES` repository variable to `true`. Those rows keep
unwatched units still, then also stop the economy of unwatched land.

Each row plays the same list at one and four workers for determinism and
counts the measure window at one worker. The run summary contains phase and
function costs from the line-table build. The reference reports an error if
that profile is missing.

Every night adds a comment for each game to #978. A hidden line in it keeps
the numbers; the [site](../site.md) draws them. **When row 1 costs a tenth more
than on the cheapest of the seven nights before, the job fails** and the
comment names the two commits to look between. Slow growth is caught the same
way. A cost that was meant becomes the normal one after seven nights: there is
no baseline to edit.

To freeze another game, add its pin, give the key of its cache entry to the
`freeze-reference` job and dispatch `benchmark-nightly.yml` on `dev` with
`freeze_reference=true` while the cache still holds the game (seven days).
That run verifies the list against the pin and its draft map before uploading,
and refuses to replace an uploaded list. The capture has its own workflow
group and one runner. Then add the place to the matrix of the `reference` job.

When a map package version changes, rebuild the place from its original map
recipe with `make benchmark-pool`. Check that the tile grid and positions
match, update the list's package hash and the pin, and replace the list in
the draft with the matching map beside it. When a named unit or building is
removed, replace that name in the list with its current equivalent and
verify the resulting placement. Record either prerequisite change in the
reference pin's pull request so the run history identifies the change. A
reference that requires a different map layout or a material composition
change needs a new measurement baseline.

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

## The cost against recent pull requests

The verdict judges no cost when the game is a different one, so a dearer stage could pass unsaid. The
section therefore opens with each stage's instructions per tick against a range
(`crates/harness/src/game_score/pr/ci/cost_range.rs`): the counts of the last 12 pull requests that played
the stage from the same saved position (the stage list of one night, by its hash) at the same size (units alive within a factor of 1.5), and of the `dev` commits
they were compared with. They are read from the performance comments among the repository's last 300 comments.

- A count more than 2 percent outside the range stands first, with the range, the merge base's count and,
  when the stage was counted by phase on both sides, the phase that rose most.
- Such a pull request is marked in its comment and does not widen the range of the next ones. Once merged it
  returns as their merge base: the first pull request on it reads "`dev` had moved before this change".
- The range starts after the last big saving, where a merge base is more than 15 percent cheaper than the one
  before it: beside the old level a stage that lost the saving again would look normal.
- Counts compare only under the same row label, which says which ticks are counted: a new way of counting starts
  a new range, so change the label with it. A few ticks are counted and a short burst in them moves the
  number, so a stage outside is worth a look and not yet a finding.
- With fewer than four such games the stage is "too new to compare".
- Each stage's part names its map and saved position, and the head says when the position differs from the newest
  earlier comment's. A comment that names none (written before #2996) counts as unknown: it enters no range.

It is information: it fails nothing and needs no explanation.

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

The command has an 890-second limit. Each pair gets its own two processes,
adjacent in time. The order alternates across widths of 12, 1, 4 and 2.
Each process settles for 32 ticks, times the requested ticks, then counts
dispatches for 32 more. It compares all eight runs against the first on
three world hashes, the ordered AI command log, and the number, encoded
size and digest of messages to the person each tick. The digest excludes
the welcome, which contains a fresh token and a clock-based world ID.
Both paths use the socket writer's encoder. The command also compares
`wire_violations`, counts by message and rule of repairs or omissions
before encoding. Use the same toolchain for both builds. A mismatch,
rejected frame or skipped tick fails the command.

Each `.cache/thread-stage/{before,after}-{width}.json` contains the following.

- `per_tick` gives mean, median and p95 wall time, process CPU time in
  microseconds, inherited user instructions and instructions per unit.
  An unavailable or multiplexed counter yields `null`.
- `timed_us` gives individual tick times. `phases_us` gives phase totals.
  The fan-out wait includes work that overlaps between branches.
- On Linux, `switches` reports voluntary and involuntary context switches
  in that order, grouped by pool, across the measured ticks. For the same
  interval, `run_ns` gives time on CPU and time runnable on a run queue,
  in nanoseconds from each thread's `schedstat`. This includes inspection
  between ticks. A blocked worker is off the run queue. A zero wait can
  also mean the kernel does not track it. `available_parallelism` is the
  operating system's estimate of the number of usable CPUs.
- `hand_off` gives the number of blocking jobs and their item counts
  during the census. Times in nanoseconds separate waiting to start,
  execution and waiting to resume the async caller. The queue times of
  `intake_lock`, `views_lock` and `delivery_lock` measure the wait for the
  sessions at those steps. The census spans the 30-tick camera cycle.
  `camera` includes the scripted subscription until its return.
  Only in this untimed interval,
  the scripted person's queue feeds the real socket writer on a Tokio
  task with an always-ready in-memory sink. `socket_flush` counts flushes
  and frames. `writer_wakes` counts ticks and wake requests from the writer
  future, excluding the control signals. `writer_poll` includes the initial
  and final polls and time spent encoding and hashing. These are queue
  measurements. There is no network, socket backpressure or browser.
- At width one, `serial_work` reports the simulation instruction meter's
  totals per call site for the same 32 ticks. `largest_parts` sums each
  call's most expensive part. The readings include the cost of the meter,
  especially for many cheap items. Metered loops bypass normal dispatch.
- `dispatch` groups batches by source line. `helpers` counts jobs submitted
  to the sleeping workers, excluding the caller. Each job already owns a
  part of the batch. A worker can take a job without sleeping first, so
  the job count is an upper bound on wakeups. `inline` counts batches that
  requested no helper or found all helpers occupied. Nested batches have
  their own records.

A short stage is useful for comparing scheduling costs. Use the longer
benchmark above for the nightly game and a separate live profile to
measure real socket and decision traffic.
