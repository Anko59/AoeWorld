# AI runtime: native Rust or WASM (#2384)

Decision for the AI script language of #2344 and for third-party candidates:
**compile to WASM and run it in wasmtime.** Reference and in-tree candidates stay
native Rust (`aoe_ai::Candidate`). Nothing else decides: the measured overhead is
small against a 20 Hz tick and WASM is the only backend that isolates a bot.

`make ai-runtime-bench` writes `reports/perf/ai-runtime-bench.json` (flags via
`RUNTIME_BENCH_ARGS`: `--ticks`, `--entities`, `--compile-reps`). It feeds 20 bots
the same 200 states of 600 entities (12 KB observation, about 1 KB of orders) and
runs `aoe-ai-decide` (`crates/ai-decide`) natively and as wasm32 in wasmtime 50
(`crates/ai-runtime-bench`). The test `backends` requires identical orders from all
20 bots; the run gave 4,000 of 4,000 identical.

| Measure | Native | WASM (wasmtime) |
| --- | --- | --- |
| Decision p50 / p95 / max | 81 / 108 / 161 us | 187 / 251 / 402 us |
| Fuel per decision (about instructions) | n/a | 3.3 M |
| Incremental rebuild, one-line edit, tiny crate | 0.28 s | 0.23 s |
| Incremental rebuild, real `aoe-ai` crate | 1.3 to 2.5 s (first run 5.9 s) | not measured |
| Module compile (Cranelift, once per module) | n/a | 55 ms for 25 KB |
| Linear memory per bot | none beyond the process | 1.13 MiB (cap 16 MiB) |

The WASM boundary costs about 2.3 times native per decision on an observation that
is copied in and the orders copied out: about 0.1 ms more. Even 100 bots deciding
every tick add about 19 ms of CPU per second at 20 Hz, spread over workers.
Resident growth for 20 instances read as 0: wasmtime reserves memory lazily, so the
linear memory figure is the honest one.

Isolation, tested in `a_misbehaving_guest_is_stopped_and_cannot_reach_the_host`:
- No host access: the module has no imports and the linker is empty, so it cannot
  touch files, the network, clocks or the simulation.
- Instruction cap: an infinite loop traps with "all fuel consumed" at 50 M fuel
  per decision; the host and the other bots go on.
- Memory cap: a 4 GiB hoard stops at 16 MiB of linear memory (`StoreLimits`) and
  traps; a fresh bot still decides.
- A trap kills only that bot's instance; the host gets an `Err` to replace the bot.
  Native code has none of these limits: a loop or a panic takes the process down.

Limits of this measurement: the decision is a reduced stand-in (nearest-target
loops over synthetic observations), not the real `Candidate` with SDK `World`
views; real candidates are heavier, so the relative overhead is likely smaller, but
that is not measured. The compile row compares a tiny crate only: a real script
compiler's latency (#2344) is its own work, and Cranelift compile of larger
modules grows beyond the 55 ms seen here. Numbers are one run on a shared machine.
