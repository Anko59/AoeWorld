# Captains' trial

Run **Captains trial** manually on dev during a quiet hour. One Ubuntu runner checks
the [league allowance](../../ai/league/guest/lending/capacity.py) before building.
It uses the latest public AI middle stage and its map from the nightly cache.
The harness checks the AI marker before loading ground and accepts no save path.
Use `make captains-bench` with that same cache layout. The job summary and
`captains` artifact give the grades, sampled instructions, raw legs and field list.
A missing stage, map, clearance class or instruction profile is an error.

## What plays

Today is the shipped Captain, `TodaysCaptain`. Another `CaptainMind` competes
once it is listed in `CANDIDATES` in the harness: it meets Today and every other
listed mind in the same scenes, in points and in cost. None is listed yet.
Still issues no orders and never attacks. Nearest takes the common march order,
then each second attacks the closest visible opponent per unit, resuming the
march without a target. Both controls keep the same officer without command.
This tests the yardstick. Neither is a proposed player.

Draw non-overlapping 48 × 24 rectangles within 128 tiles per axis of public
soldiers. Shuffle that game's priced land fighters without siege and mirror
the first eight, plus one Captain. Use the original ground before harvesting,
without buildings, technology bonuses, training or AI economies. These are
staged encounters, not reconstructions of the original orders.

* **Open** sends both armies to the centre from 16 tiles away. Fidelity's
  widest path between end regions has clearance at least ten half tiles.
* **Unequal** adds the next four soldiers to the right seat.
* **Passage** uses a connected cut with widest path clearance at most five.
* **Ambush** sends the second army from the flank after six seconds of marching.
* **Transit** runs each seat alone to the opposite end on a fresh copy.
* **Interruption** orders a random soldier back towards its own start in second
  three through eight, then reissues the group order four seconds later. Still
  ignores both orders.

Only Passage uses the narrow set. Each field gets three seeds changing simulation
chance and initial positions. Exchange minds without moving either army. Repeat
Today against itself and play all three distinct pairs. One start per kind costs
144 legs, including 24 with two separate marches. Everything runs at the server default of 10 ticks per second on one worker
with the whole cut in view. Any held fight or simplified route placement fails.

## Reading the numbers

At 60 seconds require friendly occupation without enemies within a radius of
ceil(sqrt(initial soldier count)) tiles. Transit requires 90% there. Held time is the
start of the last uninterrupted success. Arrival counts the living inside against
the original soldiers excluding the officer. t90 is the first tick with 90%
inside. Means of times exclude failures and give the number observed.

Compare goal first, then enemy and own losses, survival, expenditure and time.
Lost resources are training prices times fractions of HP missing, including
800 food and 800 gold per fallen officer. With only two armies, destroyed is the
other's loss. Spending is upkeep from 1,000 food per side, excluding deployment.
No credit for unused funds on failure. Judge each kind, including the worst.

Self play checks exact repeatability and shows side asymmetry and variation
between draws. Compare goal differences summed within each field, dropping
ties for a two-sided exact sign test. At a fixed sample size, Bonferroni over
six kinds and three different pairs requires p at most 0.05/18. Even unanimous
results need ten independent decisive fields (60 legs per pair and kind, 1,440
for the whole design). With 20 decisive fields at least 17 must agree.
Do not repeatedly peek and stop at significance. Six cuts from one game are a
calibration only. Replicate on independent public games before selecting a mind.
Budget fixed build and profiling time plus measured native seconds per leg
times the planned legs, rounding each GitHub job up to whole minutes.

## Separate cost table

Replay the first field and seed in both directions under Callgrind, counting
seconds zero and sixteen plus the seconds of the ambush, diversion and reissue
where applicable. Include orders and simulation but exclude grading.
Divide totals by living non-officer soldier-ticks across both armies. Game total
includes controllers and library work. Routes combines search and serving.
Mind uses own instructions in Captain command files (including execution),
the controls and `TodaysCaptain`; a candidate elsewhere counts as other code, with game-score's inline
attribution. This is a joint cost against the named opponent, not a per-seat
counter. Compare against the same opponent. Samples can miss later battles.
The raw native thread times include observation. Neither cost enters the goals.
