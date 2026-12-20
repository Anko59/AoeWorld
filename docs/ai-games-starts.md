# ai-games starts from a real game (#2379)

`make ai-games` can start from a real game instead of a fresh map ([plan #2316](ai-sdk.md), task 7).

- `--save <id>.save --packages <packages>` reads a save as a stage list with the ordinary
  loader (current save format only). The save's BLAKE3 is the `source_hash` of the record.
- `--stage-list <stage>.json --packages <packages>` reads a stage stored by
  `make benchmark-stage-from-save` or the nightly game. The file's BLAKE3 is the `source_hash`.
- Alone, either plays the whole stage (`HeadlessMatch::from_stage`): the nightly late stage has
  99 seats. With `--challenge battle|river|economy` it plays a rectangle cut from the list.

Seats are the players that own a unit. `--candidates` entries go to every other seat in turn,
starting with seat 0 (seat 1 in the second game of `--rotate`); the other seats play the reference
AI. Seats and units are laid in the order of the seed, as in every stage game.

## The challenges

The rule sees a stage list (owners, kinds, positions, finished buildings), never orders or hit
points. Windows are 96 tiles square on a grid of 24 tiles, scanned row by row; a tie keeps the
first. Army is every unit that eats upkeep (soldiers, ships, Scouts, Monks, Generals). The rule
is `crates/server/src/gameplay_match/headless/challenge.rs`.

| Challenge | Rectangle |
| --- | --- |
| `battle` | the window with the most army outside the strongest army present, two players holding at least 3 army units each |
| `river` | the same score among windows with at least 24 river tiles and an army unit of two players each (the list cannot tell the banks apart) |
| `economy` | 64 tiles square around the Town Center whose owner has the most Villagers in it |

The cut keeps the units standing in the rectangle, the finished buildings wholly in it and the
players that own a unit there, in the tiles of a map cut at the rectangle (`start_on_region`'s
playfield). A save is read at the tick it holds; choose the tick by choosing the save.

## The record

Each JSONL line gets a `start` object: `kind` (`saved_cut` or `stage`), `name`, `source_hash`,
`map_hash`, `tick` (of the list), `challenge` and `rectangle` (half-open source tiles) for a cut,
`seat_players` (the list's player of each slot) and `candidate_seats`. Two runs with the same
candidates, seed and start give the same line.

Limits: a unit or building that finds no room is skipped, so a cut can start with fewer units
than the save held; the AIs start again from what they own, not from what they were doing.

## Runner budgets (#2408)

`make ai-budgets` (inputs by `AI_BUDGETS_ARGS`: `--budget-world <world>.json --budget-stage <late>.json
--packages <late map directory>`, defaulting to `.cache/budgets/`) plays one game of each start, one
at a time: the waste game (`river20`, 20 seats), the 50-seat cut (`ffa50`) and the late stage
(tick 216,000). Per start it plays a native slice
(`--budget-ticks`, default 1,200) for pace and peak memory (process peak RSS; per-seat AI state is
not separable, so the report gives peak and growth during play per seat), then the same short slice
(`--budget-counted-ticks`, default 100) natively and under Callgrind, which gives instructions per
tick and the multiplier over native pace. Thirty game minutes are scaled from the slice, so wall times
are estimates for the opening of the game. Games in parallel is the smaller of (14 GB, less 3 GB kept
free) over the peak RSS and 12 cores over one worker; a paired sample is two games (both candidate
orders). The report is `reports/perf/ai-budgets.json`.

### Measured (revision 61b93db2a, 2026-12-20)

12 cores, 14,829 MiB, 3,072 MiB kept free; 30 game minutes = 18,000 ticks; one worker per game.

| Start | Seats | Ticks/s | 30 min wall | Peak MiB | MiB/seat | Ir/tick | Callgrind x native | Counted 30 min | Games in parallel (memory/cpu) | Pairs/h |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| waste (`river20`) | 20 | 286.9 | 63 s | 90 | 4.5 | 1.02e5 | 40.7 | 2,551 s | 12 (130/12) | 344 |
| `ffa50` | 50 | 301.2 | 60 s | 113 | 2.3 | 2.35e5 | 42.1 | 2,514 s | 12 (104/12) | 361 |
| late stage | 24 | 3.42 | 5,261 s | 434 | 18.1 | 7.06e5 | 29.3 | 154,159 s | 12 (27/12) | 4.1 |

What the numbers are, and are not:

- Pace and memory come from the 1,200-tick native slice (the first two game minutes); the 30-minute
  wall is that pace scaled up, and a game that grows slows down, so the two cuts' wall times are
  lower bounds. The late stage's pace comes from a 351 s slice.
- Instructions and the multiplier come from a 100-tick window played natively and under Callgrind.
  Valgrind warned "brk segment overflow" on the late stage; its Ir/tick comes from that window.
- The late stage started with 24 seats, not 99: seats are the players that own a unit in the stage
  list, so the list used here holds 24 of them. Its per-seat figures are for that start.
- Per-seat AI state is not separable from the process; MiB/seat is peak RSS over seats.
- Parallel games are bounded by memory and cores only. Memory bandwidth and cache sharing between
  twelve games at once are not measured, so the 12 are a ceiling.

For the tournament budget:

- Memory never limits: the cuts hold 12 games with a hundred times to spare, the late stage 27.
  Cores bound every start at 12 games.
- The two cuts cost about a minute per game, so the corpus-times-canaries schedule fits: about 350
  paired samples an hour at 12 in parallel. They are cheap enough for the selection layers.
- The late stage does not fit. A game runs about 88 minutes, 4 pairs an hour at 12 in parallel,
  and the Callgrind layer would take 43 hours a game at 29x. Task 18's world audit cannot take the
  paired-load Callgrind layer (the plan's own gate), and its eight paired seeds (16 games) need
  about three hours of the whole machine native (two waves of 88 minutes).

