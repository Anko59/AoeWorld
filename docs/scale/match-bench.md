# match-bench: the closed-loop in-process match (rung 0)

These measurements are historical. The profiling commands below have been retired.

Movement rework phase 0 ([delivery plan](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/movement/pathfinding-rework-delivery.md) §2, §5).
`make match-bench` plays the owner's late game of 2026-11-06 in one process, without a server
or Python hosts, and reports what breaks first as units grow.

- **World.** A procedural France map (`perf_scale::world::package`), one village per seat on a
  grid, then `GameWorld::seed_late_game` with the owner's seat shapes
  (`LateGameSeat::owner_human` / `owner_ai`, shared with `scale-match --late-game`) times
  `--scale`: units, farms, houses and camps times the factor on `sqrt(factor)` times the radius.
  The map side keeps the owner's density (2,000 tiles at 100 seats and 1x, growing with
  `sqrt(seats x scale)`) unless `--side-tiles` is given. 1x at 100 seats is about 9,700 units.
- **Seats above 128.** The world takes `WorldLimits::for_match(seats)`: the simulation's seat
  storage follows the match. The 128-seat `MAX_ECONOMY_PLAYERS` is the wire's (phase 7c).
- **Bots** (`match_bench/bots.rs`, closed loop): every second idle villagers return to the nearest
  resource; seats under their starting count train a villager and soldiers every 10 s; each AI seat
  sends its idle land army as one Line attack-move at a neighbouring seat every 60 s; slot 0
  splits its army into four Line attack-moves 300-700 tiles away every 45 s, and its Generals
  march. Each seat's main Town Center gets a garrisoned Steward. Vassals are not used.
- **Determinism.** `--threads 1,2,6,12` replays the same match per worker count and compares the
  canonical hash every `--hash-every` ticks; `--compare a.json,b.json` compares saved reports
  (runs in separate processes). Unequal sequence lengths fail comparison, even when the
  shared prefix agrees; the first unmatched tick is reported.
- **Instructions.** `--callgrind` re-runs the binary under Callgrind (cache simulation, one
  worker): `--warmup` ticks uninstrumented, then `--counted` ticks collected only inside
  `counted_tick`. The profile is split into the stages of `perf-stage-counters` plus whole tick
  phases and a `bookkeeping` sum (index relocation, vision, collect_changed, building memory).
  Where Callgrind lost track of who called whom, the report keeps the total alone and gives the
  reason in `not_split_because` (#2839; seen on the owner's arm64 Mac, where `free` seemed to
  call the route searches).
  Simulated LL misses x 64 B stand in for DRAM bytes: `perf_event_paranoid` is 4 here.
  Cached profiles bind every option, the selected scale and the executable's contents;
  only a successful Callgrind process leaves a reusable completion marker.

Stewards spawn on the first passable tile around the main Town Center, so they can enter
without a route from a fixed offset. Setup fails with the seat and error if a required
Steward cannot be spawned or ordered inside. Earlier measurements below predate this check: their missing
Stewards mean they do not qualify the documented one-Steward-per-seat workload. They have
not been remeasured after the review fixes.

```sh
MATCH_BENCH_ARGS="--ticks 2000 --threads 6 --scale 1,5,10" make match-bench
MATCH_BENCH_ARGS="--seats 1000 --ticks 2000" make match-bench
MATCH_BENCH_ARGS="--ticks 6000 --threads 1,2,6,12" make match-bench
MATCH_BENCH_ARGS="--scale 1,5,10 --callgrind --warmup 100 --counted 3" make match-bench
```

Reports go to `.cache/match-bench/` (ignored). Wall time is on a shared machine with the load
recorded, not pinned cores.

Timed runs attach an index observer. `phases.index_collision` measures body relocation and
`phases.index_chunks` measures all-unit presence-bucket relocation across the tick, excluding
spatial queries. These spans are included in the outer tick phases; do not add them to movement
as separate work. Clocks accumulate nanoseconds before reporting milliseconds. Observer
overhead is part of the tick, so use the same observer on both versions in a comparison.
