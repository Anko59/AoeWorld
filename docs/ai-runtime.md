# AI runtime: native Rust in the server, a sandbox for each tournament AI

By default the server plays its AI seats itself, in native Rust (`aoe_ai::Candidate`). With
`AOE_AI_RUNTIME=python` they are Python programs that join over the socket ([SDK](ai-sdk.md)).
In the tournament every AI is a program of its own in a sandbox without network and with a limit on
time and memory ([league](ai-league.md)); guests write theirs with [the guest kit](../ai/league/guest/README.md).

## WASM was measured and not used

On 2026-12-20 an experiment ran the same small decision for 20 bots natively and as WASM in wasmtime
([#2384](https://github.com/Anko59/AoeWorld/issues/2384)). It chose WASM, for its isolation. The
sandboxed programs gave that isolation without a second runtime, so nothing was built on it.

| Measure | Native | WASM |
| --- | --- | --- |
| Decision p50 / p95 / max | 81 / 108 / 161 us | 187 / 251 / 402 us |
| Fuel per decision (about instructions) | not measured | 3.3 M |
| Rebuild after a one-line edit, tiny crate | 0.28 s | 0.23 s |
| Rebuild after a one-line edit, `aoe-ai` | 1.3 to 2.5 s | not measured |
| Compile of the module, once | none | 55 ms for 25 KB |
| Linear memory per bot | none beyond the process | 1.13 MiB |

All 4,000 decisions were identical. It was one run on a shared machine, with a stand-in for a real AI.

If a WASM backend is ever wanted, the experiment (`crates/ai-runtime-bench`, `crates/ai-decide`,
`make ai-runtime-bench`) is complete in commit `a4ddfa38a`.

## Optional tournament opponents

Run `make ai-pool` from the game checkout. Use `target/release/aoe-server-pool`
in place of `aoe-server` for play. The ordinary build and pull requests need no
AI archive. The six programs maintained with the game keep the normal level choices.
The optional build also deals today's AI and the successful batch entries into
**Mix of the best**. It uses the existing seeded deal, scoreboard names and save IDs.
A missing ID on load or an unwinding pool panic gives the seat to today's AI and
logs the change. A panic discards that decision and the next uses the existing
seat mirror and sequence. A linked player shares the process. This cannot recover
from a hang, process abort or memory exhaustion.

[The list](../crates/harness/src/ai_games/pool/batch.json) pins one revision of Anko59/AoeWorld-ais.
Use only trusted local authors. This build runs native Rust with server privileges.
A new batch replaces the list. Choose active light and middle entries, strongest
lower rating bound first within each family, one family each before repeats.
Skip guests, maintained IDs and copies. This batch uses the league's active style
filter and skips a sampled token-window Jaccard overlap of 97% or more with any
previous pick or maintained winner. The proposed total CPU rule is off.

The harness reads Rust modules from the pinned Git objects and supplies its own
manifests. Each crate has to build against this checkout and play 300 ticks against
today's AI on a small map. A failure leaves that entry out with a line in the log.
The survivors link into a separate play binary outside the game workspace, one
implementation per AI with independent state per seat. No per-seat processes run.

On 27 December, replaying two league recordings through Storm and Tide gave
14,639 and 12,213 outgoing messages both ways. Processing an already decoded
delivery locally took 309 and 346 µs of CPU on average. Encoding, sending to a
seat process and receiving its reply, including the child's CPU, took 637 and
753 µs. Private memory at the end for the single-seat driver was 5.3 and 4.9 MiB
locally and 4.0 and 3.5 MiB across parent and child. Shared executable pages are
excluded. These are replay measurements on the league SDK, not a live match
or a measure of incremental memory for hundreds of seats.
