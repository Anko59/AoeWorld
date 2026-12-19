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
Rayon thread and a private temporary package directory. The parent writes
each worker batch before admitting the next. Success requires a clean exit,
a parent-generated random nonce, matching game metadata and a complete
server result. The nonce separates records from incidental stdout. Code
with access to the child process or request file can read it. Records stay in seed and rotation order in
`.cache/ai-games/games.jsonl`. A failed game has `outcome: "failed"`, a
reason and a null result. Success uses the result condition as the outcome.
Both carry the checkout HEAD, seed, seat count and ordered config hashes.
Bump `rules_version` (currently 2) when tournament rules change. It is
independent of the server result schema.

- `--wall-seconds 45` covers child startup, map preparation and play.
  The parent watchdog kills and reaps a timed-out child. A crash, timeout or
  invalid response fails only that game; every other game still runs and
  reports its own outcome, so records do not depend on the worker count.
  Dropping a failed candidate from later games is the scheduler's choice
  (#2316 Task 22), not the batch's. Reasons are bounded to 1,024 UTF-8 bytes.
- `--memory-mib 2048` sets both Linux RLIMIT_AS limits before starting the
  game runtime. This limits virtual address space including mapped files,
  not resident memory. Allocation failure can appear as a crash. Docker's
  memory budget is shared by the batch. Size worker counts accordingly.
  The parent stops a child that writes more than 64 MiB to stdout.
- `--max-decisions 1000000` caps completed decisions across all seats.
  Check after each stepped tick, including all decisions due together.
- `--decision-ms 1000` times each seat decision separately. A call over
  budget fails on return. The child watchdog handles calls that never
  return. This branch has no per-decision instruction count: the work
  counter and its ceiling come with #2359 (Task 4), so records carry
  `decision_wall_ms` and `decision_instruction_limit: null` until then.
  The total decision cap cannot bound work within one call.
- `--idle-minutes 2` fails a game after two consecutive game minutes
  without an order from any individual seat. Each seat has its own timer
  at the match simulation rate. View subscriptions do not reset it.
