# Game score

The game score plays real maps in process with the server’s Rust AI.
[Benchmark rows](benchmark-rows.md) names the measurements and
[benchmark stages](benchmark-stages.md) describes the nightly game and its film.

## Run it

```sh
make game-map
make game-score GAME_SCORE_ARGS='--scenario late --workers 1,4'
make game-score GAME_SCORE_ARGS='--scenario natural --ticks 3000'
make game-score-counted GAME_SCORE_ARGS='--scenario stage-late --stage-directory .cache/benchmark/stages --package-directory .cache/benchmark/map --workers 1 --count-slice 20'
```

The last command needs a stage list and its matching map. With several packages
in the directory, select one with `--map-hash`. Keep maps, recordings and
reports outside Git.

## Scenarios

`natural` starts with villages and `late` seeds the owner’s late game.
On the map with the recorded ford, [march and battle](game-score-chokes.md)
also measure passage through the ford and combat there. Omitting `--scenario`
plays the applicable scenarios in this set. Use `--seed` to change the layout.

CI plays `stage-early`, `stage-middle` and `stage-late` separately. Each starts
the AIs from the buildings, units and resources in the saved position. The
measurement window opens after two game minutes of settling.

## Reading the files

`--out` defaults to `.cache/game-score/game-score.json`. The report contains a
header and one entry per scenario. Each window covers ticks after `from_tick`
through `to_tick`. Read `service` for what the players got, `cost` for the
work it took and `efficiency` for cost per unit of service. A missing value,
such as cost per arrival when nobody arrived, contributes no comparison.

### Counted instructions

Callgrind counts one worker’s replay of each window, including all runtime
threads. It samples 20 ticks in CI, 11 apart. A counted stage can restart
from a temporary snapshot taken at the window boundary. Native times
depend on the runner. Compare instruction counts for the same position,
and check the unit count and the service rows alongside them.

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

Seat 0 simulates a human player (#1109, step 3) (`crates/server/src/gameplay_match/headless/human.rs`). It joins as a
browser's `Hello` does, through an in-memory channel in place of the socket. It subscribes
a 64 by 36 tile view: on its home, then each of the eight directions 40 tiles around it, one
every 30 ticks. Every 300 ticks it moves its four lowest-id units to where it looks. All of it
follows the tick number and its order budget counts game ticks, so two runs stay one game.
The messages are encoded after the timed tick, since a socket encodes on its own task.
The other 99 seats are the Rust AI.

## Determinism

Each worker count plays in a separate process, in sequence. Zero means
the number of cores. The first run supplies the window rows. The others
must agree on world hashes, applied orders and deterministic service rows.
When hashes or orders differ the runner repeats the comparison with finer
hashing to locate the first difference. `--no-orders` omits the order log.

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
  base-*/              private detached worktree removed at the end of the job
```

`make game-map` and `make game-score` use `packages` by default; `--package-directory`
and `AOE_MAP_PACKAGE` still name another place. CI names its own: the map of the stage
lists, `.cache/benchmark/map`. The geodata sources (7 GB) stay in `.cache/geodata` of the checkout.

## In CI

The batched push to dev plays the stages of the nightly benchmark.
The reference is the preceding green dev push run. Each stage compares against
that revision on the same map, using the results cache or building the base when
needed. The joined result reports stage faults. Drops on key rows beyond the
measured spread appear on the game metrics page and in one tracking issue.
The dev run summary holds the full verdict and all stage tables, including the
instruction cost per tick and per unit alive. The same summary names the PRs
measured together. The public pages keep the game and client rows.
The range uses recent dev reports and counts each batch once. An author can add a `game-score:`
line to the PR description to explain an expected change. It is optional.
Dev repeats the instruction count to show how closely it agrees. The daily
run also counts instructions by phase.

When all comparable service rows agree, the comparison judges increases in
cost per unit of service exactly. In a different game the verdict compares
service changes against the spread across seeds. The key rows are checked
in either case. A flagged stage can play four more seeds on both sides and
compare the medians. The stage report notes a failed replay.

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
  make game-score GAME_SCORE_ARGS="--seed $n --workers 1 --out <directory>/seed-$n.json"
done
make game-score-spread GAME_SCORE_SPREAD_ARGS="--reports <directory> --commit <sha> --date <YYYY-MM-DD>"
```

The nightly workflow measures the spread for each saved stage separately.
It applies only to the same stage list.

## Ranked starts

A ranked runner records one window from the start to the final tick, including a partial
last minute. The stage recorder observes the whole game and the first reference seat.
Peak memory includes the observer and its stored stages. The viewer clock and built-in
AI retaliation count do not apply to these external programs.
The separate observations artifact carries registered numeric rows, phase microseconds,
engine, map, AIs in seat order, size, duration and the result digest. The league matches
these to the issued main-branch draw and its score. A lane still has to pass the usual
replay check. Bad measurements never replace a score or count as another game.

After verification the league keeps compact stage lists at minutes 10, 30 and 50 when
reached. Only public map cuts in the kit qualify. Of the most recent 50 games, the kit
takes the newest on each of up to six cuts. Each scheduled draw samples a game and then
one of its moments. The lists contain what remains on the map. Standard benchmark AIs
take over, so these short runs and the [Unseen land](fidelity.md) probes never rank.
The night of 100 realms and pinned comparisons keep their original inputs.

Nightly performance counts one saved arena on dev and its first parent, after both
support ranked starts. For a trend worth checking, take the published kit at the
revision printed in the draw step, the workflow run ID and the two engine versions.
Use the same kit and ID in both checkouts. Compare the printed scene SHA-256 first.

```sh
python3 ai/league/guest/lending/draw.py "$KIT" .cache/benchmark "$RUN_ID" > .cache/ranked.env
. .cache/ranked.env
make game-score-counted GAME_SCORE_ARGS="--scenario stage-$stage --stage-directory .cache/benchmark/ranked --map-hash $package --package-directory .cache/benchmark/map --seats $seats --workers 1 --count-slice 20"
```

Compare `cost.counted.per_tick` and `cost.counted.per_tick_per_unit` in the
`measure` window of `.cache/game-score/game-score.json`. Shared machine time over
different games cannot tell which merge changed the cost.
