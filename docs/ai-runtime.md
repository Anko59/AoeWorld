# AI runtime: native Rust, each guest in its own sandbox

An AI is native Rust. The AIs in the tree play inside the server process (`aoe_ai::Candidate`).
In the tournament every AI is a program of its own in a sandbox without network and with a limit on
time and memory ([league](ai-league.md)); guests write theirs with the public kit ([SDK](ai-sdk.md)).

## WASM was measured and not used

On 2026-12-20 an experiment ran the same small decision for 20 bots natively and as WASM in wasmtime
([#2384](https://github.com/Anko59/AoeWorld/issues/2384)). It chose WASM, for its isolation. The
sandboxed programs gave that isolation without a second runtime, so nothing was built on it.

| Measure | Native | WASM |
| --- | --- | --- |
| Decision p50 / p95 / max | 81 / 108 / 161 us | 187 / 251 / 402 us |
| Compile of the module, once | none | 55 ms for 25 KB |
| Linear memory per bot | none beyond the process | 1.13 MiB |

All 4,000 decisions were identical. It was one run on a shared machine, with a stand-in for a real AI.

If a WASM backend is ever wanted, the experiment (`crates/ai-runtime-bench`, `crates/ai-decide`,
`make ai-runtime-bench`) is complete in commit `a4ddfa38a`.
