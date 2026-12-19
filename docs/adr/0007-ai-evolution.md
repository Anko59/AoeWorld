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
