# 0007: AI evolution

Keep three fitness axes separate. Finished-game placement labels strength.
Count decision instructions separately from the server load caused by play.
Never blend these axes into one score. Use closeness only as a scheduling
surrogate calibrated against finished games.

Allocate evaluation time by measured ranking transfer between game types.
A fixed ladder would discard specialists before testing where they compete.
Keep a frozen benchmark field for comparison over time and a moving league
to challenge candidates that overfit it.

Until a runtime benchmark selects a sandbox (#2344), run code candidates
only in separate headless processes on this machine. Process separation
contains crashes and hangs but leaves filesystem and network access intact.

## Headless runner (#2351)

`make ai-games AI_GAMES_ARGS="--games 4 --workers 2 --rotate"` plays eight
games, at most two at once. Each runs in a fresh harness child with one
Rayon thread. Records stay in seed and rotation order in
`.cache/ai-games/games.jsonl`. A failed game has `outcome: "failed"`, a
reason and a null result. Success uses the result condition as the outcome.
Both carry the checkout HEAD, seed, seat count and ordered config hashes.
Bump `rules_version` (currently 1) when tournament rules change. It is
independent of the server result schema.

- `--wall-seconds 110` covers child startup, map preparation and play.
  The parent watchdog kills and reaps a timed-out child.
- `--memory-mib 2048` sets both Linux RLIMIT_AS limits before starting the
  game runtime. This limits virtual address space including mapped files,
  not resident memory. Allocation failure can appear as a crash. Docker's
  memory budget is shared by the batch. Size worker counts accordingly.
  The parent stops a child that writes more than 64 MiB to stdout.
- `--max-decisions 1000000` caps completed decisions across all seats.
  Check after each stepped tick, including all decisions due together.
  There is no SDK instruction meter. A single stuck decision is bounded
  by the wall watchdog.
- `--idle-minutes 2` fails a game after two consecutive game minutes
  (1,200 ticks) without an AI order from any seat. View subscriptions
  do not reset this timer.
