# Game states

The owner, 2026-11-30: "I am not sure the Anatolia map makes a great benchmark. Games get outdated quick
with feature work and that save has many issue that don't make it a good benchmark (it has mixed up
shallows, many many idle villagers because of steward issues, many idle armies, and more. I would rather
have you recreate benchmark maps from time to time (maybe run long games in the CI as nightly and them use
them as benchmarks for the new PRs? That way they never really get old)."

So a game of the game itself, played every night by the current code, is what the [game score](game-score.md)
plays pull requests from. The scenarios of the score that are not staged at a choke or fresh from the start
are *states* of that game: `state-early`, `state-middle`, `state-late`.

## The nightly long game

[`game-states.yml`](../../.github/workflows/game-states.yml) runs once a night (01:41 UTC, before the daily
full run of `ci.yml` at 04:13, which then plays the new set) and by hand. It builds the release harness at
the tip of `dev`, restores the map from the Actions cache ([the geodata workflow](../geodata/workflow.md#the-owners-pinned-map-make-game-map))
and runs `make game-states` (`aoe-harness game-states`, code in `crates/harness/src/game_score/states/`):

| what | value | flag |
| --- | --- | --- |
| the game | 100 seats on the real map, every seat the Rust AI that runs in the server, seed 1, 4 workers | `--seats`, `--seed`, `--workers` |
| the moments | game minutes 10, 25 and 45: the economies have opened and the first armies meet; Feudal and Castle are under way; most seats are Imperial ([the balance baseline](../balance/france-baseline.md) puts the median Imperial seat at minute 38 at 100 seats) | `--minutes` (or `--ticks`) |
| the limit | the game stops at 75 wall minutes: a state not reached by then is dropped, and the summary says so | `--wall-minutes` |
| the check | every state is loaded and played 500 ticks (the whole of its scenario) twice (1 and 4 workers), the hashes compared | `--check-ticks` |

A hand-started run takes the same three numbers as inputs (`gh workflow run game-states.yml --ref dev -f minutes=5,10,15`).
The job has a timeout of 110 minutes. With no map in the cache it says so in its summary and ends green, as
the `game-score` job does.

**The states are the game's own saves.** The long game ends its ticks at each moment and writes
`HeadlessMatch::save`, which is the `save_game` of the main menu (`crates/server/src/gameplay_match/saves.rs`).
A state is resumed the way the main menu resumes a save (`HeadlessMatch::resume`: the same restore and warm-up),
and every seat is played by the Rust AI again. The AI brains keep no memory in the save: they read the world
through their view, as after a resume in the game, so the first 100 ticks of a scenario are a warm-up and the
window is the next 400.

## Which management layers run

The Steward, the General and the Vassal are units the game offers to a player. The Rust AI of every seat
(`aoe_ai::Config::default()`: one Steward, one Vassal, one General, one castle) uses all three: it builds a castle
and buys a Steward (1,000 food and 1,000 gold) and a General (800 and 800) as soon as it can afford them
(`crates/ai/src/play/management.rs`). The 16-minute `natural` game never gets there. The long game lasts 45 game
minutes, and its summary tells, every five game minutes, how many seats have each layer and the orders it had
given (`Layer` in `states/describe.rs`). The Vassal is sent only where a castle is threatened, so it may stay
unseen in a game with few fights. No seat is set up by hand: nothing in the game offers a per-seat configuration,
and a new one would be a new game feature.

The summary of the first night says what happened; this page is updated with it (see the end).

## What a state says it is

Each state has one line, in the nightly summary and in the performance comment of every pull request that plays
it: game time, units and buildings, seats alive, the share of villagers idle (no movement, gathering, building or
garrison order, the census of the game score), the share of soldiers idle (no order, not moving, no target), and
the management layers with their seats and units (the nightly summary, read from the live game, adds the orders
each layer had given and the villagers a Steward manages: those counters are not saved, so after a resume they
start at zero and the comment leaves them out):

```text
state-late: game time 45:00, 31,204 units and 5,310 buildings, 87 of 100 seats alive, 3.1% of 9,800 villagers
idle, 22.4% of 14,100 soldiers idle; management layers: Steward in 40 seats (52 units, 900 orders so far), ...
```

The old save of the owner had many idle villagers and armies and nothing said so; now the line is the first thing
a reader sees. Soldiers that garrison or guard stand idle by this definition: the share is a reading of the
state, not a verdict on it.

## Where the states live: the Actions cache only

One set is one Actions cache entry on `dev`, `.cache/game-states`: `manifest.json` and, for each state, `<id>.save`
(the postcard body of the save) and `<id>.json` (its card). **Never an artifact, a release or a commit.**

A state holds the units, buildings, economies, formations and explored chunks of the match, the content hash of the
map and the resource nodes that changed (their ids and what is left). It holds **no terrain, no map page and no
source layer**: the package it was played on stays the private seed of `game-map.yml`. The ids and the map hash
still say which map the game was played on, and one layer of that map is CC BY-SA 4.0, so a state stays in the
cache with the package.

The key is `game-states-<first 8 digits of the map hash>-s<save version>w<snapshot version>-<date>-<run id>`:
by map, by what identifies the save format (the `SAVE_VERSION` of the save file and the `WORLD_SNAPSHOT_VERSION`
inside it, both written in the manifest), and by date and run. `cache-trim.yml`, after every validation run of
`dev` and every night, deletes all but the two newest sets (`.github/actions/cache-trim`). The size of a set is
printed in the summary of the night (the three saves and their sum).

## What a pull request plays

The `game-score` job restores the newest set of the map with the map (`game-map-restore`, input `states`) and the
harness plays `state-early`, `state-middle` and `state-late` beside `natural`, `march` and `battle`: it resumes the
state, plays 500 ticks (the window is ticks 100 to 500) at 1 and at 4 workers, reports the numbers of every other
scenario for the branch and for the merge base, and checks that both worker counts play the same game. The `late`
scenario and the recipe it seeded (`Start::LateGame`, `--late-percent`) are gone from the game score; the recipe stays
in the server for the instruction kernels and the match benchmark.

- **The reference of `dev`.** The results cache key includes the identity of the set that was played (a hash of its
  manifest): the numbers of a state scenario are a function of it. A pull request whose merge base was played by `dev`
  with another set (before the last night) finds no reference and builds and plays the merge base, which is the case
  of the 14-minute budget; the first push to `dev` after a night makes the reference of the new set.
- **No set, or one this branch cannot read.** The comment says it in one sentence and the three other scenarios play:
  "no game states are available ..." (the cache holds none), or "the game states of the nightly long game cannot be
  played by this branch (they are in save format X and this build reads Y): ... until the next nightly run, or a
  hand-started run of the `game-states` workflow, saves them again". The same sentence covers a state the night
  dropped. The job stays green.
- **After a change of the save format.** A branch that bumps `SAVE_VERSION` or `WORLD_SNAPSHOT_VERSION` plays no state
  scenario until states exist in the new format: once its change is on `dev`, the next night saves them, or
  `gh workflow run game-states.yml --ref dev` does at once; the two sets in the cache never mix, because a build
  reads only the format it has. The pull requests that land meanwhile see the sentence.
- **Numbers.** The usual spread ([game score](game-score.md#the-usual-spread)) is not measured for these scenarios:
  a state is new every night, so a spread across seeds would describe one set, and the seed does not change a resumed
  game. Their judged numbers use the default tolerance of 25 percent.

## Run it by hand

```sh
make game-states GAME_STATES_ARGS='--ticks 40,80,120 --seats 3 --workers 1 --out .cache/game-states-try'   # a try
make game-score GAME_SCORE_ARGS='--scenario state-middle --states-directory .cache/game-states-try'
```

Nothing here is meant for an agent's machine at 100 seats: the long game belongs to CI.
