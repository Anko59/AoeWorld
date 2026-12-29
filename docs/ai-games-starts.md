# Starting a tournament game

`make ai-games` plays flat maps or cuts from a prepared source package.
Pass the runner’s flags in `AI_GAMES_ARGS`. The [league](ai-league.md)
chooses the source, rectangle, seat order and seed for each game.

Use `--programs` for seat programs and `--events` for the event log.
`--save-end` stores the final state and seat metadata. To continue, pass
`--from-end` on the same cut with one seat per surviving realm and the
number of additional ticks. The league reads the JSONL result for grading.
See [spectator mode](spectator.md) for recording and playback.

## Historical runner measurements

The following measurements used the retired budget probe.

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

