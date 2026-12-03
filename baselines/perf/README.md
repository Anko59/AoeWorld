# Performance baselines

`wasm.json` is the only baseline left: the optimized gzip client bundle that
`make perf-bundle` compares on every pull request. `micro.json` and its
Callgrind instruction baselines were deleted on 2026-11-30 at the owner's
request (#1109): they measured maps built in code for CI only. The notes below
are their history.

The current toolchain is Rust 1.99.1. Its same-source measurements and baseline
decisions are recorded in [performance evidence](../../docs/performance.md).
The dated measurements below describe the original captures.

The values in `micro.json` were captured on 2026-09-17 with the pinned
Rust 1.93.1 analysis image, Gungraun 0.19.4, and Valgrind 3.19.0. ASLR stays
enabled because the local Docker security profile forbids `setarch -R`.
Three repeated local runs produced the same instruction, allocation byte, and
allocation count values for all three kernels. The file binds the smoke
scenario hash to the measurements. This initial baseline is a reviewable
starting point for synthetic kernels, not a game performance qualification.
The fourth case, a bounded 256-color JASC palette decode, was added on the
same pinned image. Three separate runs each measured 238,987 instructions,
17,152 allocated bytes, and 257 allocations. The proposal changed only the
case set: the original three values, tool identities, and workload hash stayed
identical. This extends the required comparison to asset decoding.
`wasm.json` initially recorded the 81,750-byte gzip size of the Binaryen 108
optimized WASM bundle, using gzip 1.12 with `-n -9` for repeatable output.
The browser timing and atlas change raised it to 86,725 bytes (6.09%). The
original 5% gate reported `REGRESSION` at 102,588 bytes when Rust JSON
serialization was used. Moving serialization into the browser reduced the
bundle by 15,863 bytes. The reviewed proposal at 86,725 bytes keeps all
required timing, memory, and resource measurements and is accepted as the new
baseline. The four instruction and allocation cases in the same proposal
remained identical. Future compressed WASM growth is still gated at 5% from
86,725 bytes; this baseline change and rationale are part of the feature PR.

The 2026-09-18 playable world feature adds the authoritative game protocol,
isometric world and unit simulation, local asset manifest and PNG decoding, and
WebGPU plus Canvas game rendering to the browser client. The original 86,725-byte
budget describes the earlier synthetic renderer and is no longer representative
of the shipped client. The unchanged Rust release build, wasm-bindgen 0.2.128,
Binaryen 108 `-Oz --strip-debug`, and gzip 1.12 `-n -9` produced 217,240 bytes
with `make perf-baseline-propose`; the PR CI artifact measured 217,234 bytes.
A size-focused Rust build measured 193,172 bytes but may cost runtime speed;
link-time optimization with one codegen unit measured 209,737 bytes. Neither
restores the old budget. The speed-oriented build remains appropriate until
gameplay and browser timing can be qualified on dedicated hardware. The
proposed 217,240-byte value keeps the same 5% regression threshold. The
instruction and allocation baselines are unchanged; their current comparisons
pass.

`make perf-baseline-propose` writes fresh measurements to the ignored
`reports/perf/micro-proposal.json`; it does not change this baseline. Review
old and new values, scenario/tool versions, and a written rationale before a
future baseline change. CODEOWNERS protects this directory on a configured
remote. The tested Rust comparator blocks only a jump of more than 25%
(`perf::THRESHOLD_PERCENT`; it was 5% until 2026-10-27), so growth below that
is reported as a trend and needs no baseline change.

2026-10-28: instruction rows warn above +1% of their baseline, fail above +3%,
and fail above +10% of the fixed `instruction_reference` (initially equal to the
baseline); DHAT allocation baselines were removed. See
[performance](../../docs/performance.md) (section removed with the gate).
All seven instruction baselines and references were re-taken the same day on
`dev` 96029c0e (Rust 1.99.1, Gungraun 0.19.4): the 25% window had let
`smoke_ticks` drift +23.4% (4,959,397 to 6,118,714) since #610; late game
moved +1.6% (236,784,665 to 240,557,748) and advance +1.2%. The smoke drift came
from #617's free-spot check; #619 cut it to 5,275,671, the smoke baseline. Its
reference stays at the pre-#617 4,986,840, so the remaining +5.8% counts
against the creep guard; the other references anchor it from here.
