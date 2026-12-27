# Instructions by phase of the tick

#1109 step 12, asked by #1370 (section 7, item 3): where the instructions of a
tick go, every thread, so that the scale work picks its next item from a
measurement and not from a guess. The rows are
`cost.counted.phases.<phase>`, per tick, in the comment beside the instruction
rows.

## How a phase is counted

A counted play (`game_score/counted.rs`) writes one Callgrind file per thread.
Each file lists every function with its own instructions, its source file and
the instructions of each call it makes (`game_score/profile.rs`).

- **Own instructions, not inclusive ones.** Inclusive costs do not work here:
  work that rayon runs on its pool thread is not under the function that asked
  for it, Callgrind renames recursive calls (`f'2`), and on arm64 it loses the
  call stack (#2839). Own costs are exact
  and never overlap, so the phases always add up to the instruction row.
- **A phase is a set of source paths** (`profile::PHASES`, first match wins):

  | phase | source paths |
  |---|---|
  | route search | `crates/map/src/navigation` |
  | route serving | `route_scheduler`, `route_cache`, `navigation_cache`, `planning` |
  | AI seats | `crates/ai`, `crates/sdk`, `ai_seats` |
  | viewers | `server/src/gameplay/{fanout,frame,deliver,resources}`, `visibility` |
  | Steward and offices | `steward`, `office`, `general`, `vassal`, `navy` |
  | combat | `combat`, `garrison` |
  | orders | `server/src/gameplay/commands`, `orders` |
  | movement | `game_movement`, `movement`, `formation`, `steering`, `spacing`, `collision`, `terrain/clearance` |
  | economy | `economy`, `gather`, `construction`, `research`, `wildlife` |
  | map pages | `map_store`, `crates/map`, `server/src/maps` |
  | library | lines of no file of the game, outside its functions |
  | other | the game's files no entry names |

- **A line counts for its own source file.** Inlined code keeps the file it was
  written in, so one function has instructions from several files. Library code
  inlined into a function of the game (one with `aoe_` in its name) goes with the
  game's file that holds most of that function. Until #2917 the first file named
  decided for the whole function. That was often a file of the standard library,
  and it changed with the order in which the threads' files were read: one
  profile gave the offices 0.9M to 3.8M.
- **Other library code is a phase of its own.** Allocation, hashing, copies and
  the standard library's generic code that was not inlined go to `library`,
  whoever called them. Until #2917 they went to their callers, which are wrong
  wherever Callgrind loses the call stack. In one late game it is 21% of a tick.
- **Line tables are needed.** Callgrind knows a function's source file only in
  a build with line tables. The counted play is built with
  `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` when that variable is set (the
  `game-score-ci` target passes it through); otherwise no Rust function has a
  file and the phases are left out. The log says which share of the
  instructions is in the phases of the game; it is 0% without line tables.

## First numbers

Counted before #2917, so only the sum is right. England's early list (made
locally, 4,282 units), ticks 1,201 to 1,220, on this Mac, every thread, 94.6M
instructions a tick: map pages 18.5M, AI seats 17.5M, route search 14.8M,
other 14.2M, economy 10.5M, movement 10.0M, viewers 7.2M, combat 0.8M, route
serving 0.7M, orders 0.25M, Steward and offices 0.07M.

## Wall time by phase

Every play also prints wall milliseconds per tick by server phase to its log
(`play::print_phases`), first for the ticks in which the restored game settles,
then for the measured ones. Read the second list: the settling ticks restart
every AI, office and route. Names nest, so they do not add up. The parts of the
offices' turn, of the marching columns, of combat, of gathering and of spacing
(`STEWARD_SPANS`, `COLUMN_SPANS`, `COMBAT_SPANS`, `GATHER_SPANS`,
`SPACING_SPANS`) are timed in these headless games only. The `combat` phase
holds garrisons and surrender, the `spacing` phase ships and relics
(`spacing_ships`, `spacing_relics`). A part that runs on several workers sums
their time.

The Stewards' orders are counted by kind, sent and refused
(`counters.steward_sent_*`, `counters.steward_refused_*`), and their refused
gather orders by reason (`counters.steward_gather_*`). `steward_gather_check` is
the time of the checks an order passes before its work starts,
`steward_gather_start` that of finding a place at the node and a way to it.
`counters.stray_*` count the searches of a town for villagers idle outside every
one, `counters.town_maps` the maps of all towns built to tell who stands outside.

## Where it runs

Every pull request counts instructions on all three stages (#1109 step 12c); the
phases need a build with line tables, which misses the compile cache, so a stage
is counted by phase only when it is asked for (#1109 step 12b). Valgrind replays a
stage in about 6 (early), 13 (middle) and 35 (late, 137k units, 12-08) minutes per side:

From a snapshot (#1109 step 12d): replaying the 1,200 ticks of lead-in under Valgrind
took 35 minutes a side on the late stage, so the first one-worker native play writes the
world at the window's first tick (`--snapshot-out`) and the counted play restores it
(`--snapshot-in`, `HeadlessMatch::from_snapshot`), lets the AIs think again for
`counted::RESETTLE` ticks (200), then counts the slice (every eleventh of 210 ticks).
That is a different number from the replayed window's; a window with no snapshot is
still counted by replay.

- **On a pull request**, by one line of its description, for instance
  `game-score-count: middle late` (any of `early`, `middle`, `late`). Its own
  prefix: a `game-score:` line explains a move. Those stage jobs build the
  branch and the merge base with line tables and count both; the job's log
  then names the functions of both sides, the largest difference first. The job of
  the early and middle stages has a 240-minute deadline, that of the late
  stage 300, as its counted play alone may take two hours; the comment comes
  when the slowest ends.
- **Every day on `dev`**, by the daily full run of `ci.yml` (04:13 UTC), which
  sets `AOE_COUNT_STAGES=early,middle,late`: every stage of the newest list,
  counted by phase, in its stage jobs' outcome on the run page. At most two
  of those jobs run at once.

## Function profile

The same counted play provides the function profile for #1109 step 13. In each
requested stage job's run summary, each counted window lists up to 15 functions
from the tested revision with their source files and instructions per tick.
Ranks use each function's own instructions across all Callgrind threads. The profile uses the stage's existing line-table build and
counted play.
