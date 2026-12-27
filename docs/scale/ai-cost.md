# AI decision cost

Run `make ai-cost AI_CANDIDATE=default` for the reference strategy or replace
`default` with a [registered name](../../crates/harness/src/ai_games/registry.rs).
The command uses the analysis image, which supplies Valgrind and its client
headers. `make ai-cost-test` compares two reference runs with a strategy that
also does private arithmetic. Both targets use the long-job pool.

Each JSON line gives the candidate, state, BLAKE3 of the input file, total
Callgrind Ir, decision count and instructions per decision.
The latest raw profiles are saved alongside the input files as `<state>.callgrind`.
Compare the same input hashes on the same binary and toolchain. This measures a seat on fixed
inputs. The game-score row `cost.counted.phases.ai_seats` measures aggregate
AI work during play, including the effects of earlier actions.

## Recording and replacing inputs

On first use the harness runs two reference seats with seed 3 and saves the
first seat from join through its 200th decision. Missing files are generated
individually under `.cache/ai-games/probes`. Regenerate after input format or
reference changes with `make ai-cost AI_GAMES_ARGS="--save-probes"`.

| File | Square side in tiles | Starting units |
| --- | ---: | --- |
| opening.bin | 128 | Ordinary village |
| developed.bin | 256 | 25% of the late-game recipe |
| large.bin | 512 | Full late-game recipe, including the owner's army in slot zero |

These are synthetic games. To supply other states, populate another directory
with the same three filenames and use `AI_GAMES_ARGS="--probe-dir <directory>"`.
Use trusted local files only. Each is a Postcard stream from
`HeadlessMatch::capture_probe` with the welcome, civilisation rules and ordered
deliveries of acknowledgements, terrain chunks and fog-filtered observations.
The map, seat count and start recipe come from `HeadlessPlan`. For Task 7,
enable recording when seating the staged match and feed the same recorder
through 200 decisions to replace large.bin with the 99-seat input.

The child reconstructs the mirror and starts a fresh brain. It replays
warm-up deliveries without counting them. Callgrind collects only during
each decision's feed and decide, including private strategy work. Candidate
orders never reach a game during replay. Later verdicts and terrain deliveries
remain those of the recorded game, even when the candidate would change them.

In games, each seat allows 1,000,000 SDK View calls per decision. Every query
costs one unit regardless of result size. The next call aborts the decision
through the stepped runner's failure path before its orders can be dispatched.
This provisional limit is independent of the order budget. Private loops
without queries need the runner's separate process watchdog.

## SDK comparison with 199 computer players (#2977)

On 27 December 2026 the SDK changes through `133f38eaf` were measured on
`a4ddfa38a` and again on the tournament mix from `45a6122db` (local merge
`944d1a194`). The SDK diff was identical in the two pairs. The first pair
seated 100 default players and 99 Harvest Ledger players. The second used
the game's mix with seed 3. Slot zero stayed inactive.

Mean thread CPU in milliseconds per game tick includes processing observations,
thinking and requesting terrain. Each program row counts just its own seats.

| Seats | Opening before → after | Late before → after |
| --- | ---: | ---: |
| Original 199 | 3.661 → 2.624 | 100.76 → 74.99 |
| Mix of 199 | 2.428 → 2.061 | 95.03 → 68.01 |
| 49 Iron Castle Tide | 0.460 → 0.368 | 17.91 → 12.89 |
| 50 Wind behind the Swords | 0.463 → 0.368 | 19.56 → 12.95 |
| 50 Knight Wave Harvest | 0.748 → 0.667 | 27.84 → 20.69 |
| 50 Harvest Ledger | 0.757 → 0.657 | 29.72 → 21.48 |

In the late mix, terrain requests fell from 13.21 to 1.65 ms per tick.
Total instructions per field unit per tick fell from 1,410 to 1,034.
The estimated private mirrors averaged 121.33 MB before and 91.82 MB
after. Cloning the final views and detaching their fog and catalogue
indices gave 128.79 MB before and 92.79 MB after. The latter counts
live allocation bytes for the copies, excluding shared terrain.

The opening ran for 1,200 ticks and the converted World 23 save for 200
from tick 140365, with 255,569 units in the field at the start. Both games used
the same regenerated map. Conversion omitted 390 resource edits that no
longer fit the relief. Costs exclude the first 200 and 40 ticks respectively.
The equality check includes every tick. Each pair matched the outgoing
messages, ordered terrain keys, processed orders and verdicts (41,086
original, 54,377 mix), and all 199 serialized final views in each game. A separate
four-worker check with timers off matched both one-worker runs in each pair.

These are single instrumented runs on a shared Ryzen 5 4600H with one
Rayon worker. The busiest of five phases in the late mix averaged 76.50 ms
of AI CPU after the change. The whole stepped tick averaged 481 ms elapsed.
Live server speed and the nightly Callgrind row require separate measurements.
