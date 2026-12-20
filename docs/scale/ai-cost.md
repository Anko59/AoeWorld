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
