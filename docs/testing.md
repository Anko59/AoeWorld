# Testing

## Shared local compiler cache

Run `make compile-cache-start` once after updating the tool images. It starts
one local sccache 0.19.0 storage daemon per user, shared by all worktrees, with
a 5 GiB disk limit under `~/.cache/aoe-sccache` (`HARNESS_SCCACHE_DIR` overrides
the host directory; use an absolute path outside worktrees).
`make compile-cache-stats` prints its cumulative hit/miss
and non-cacheable counts. CI keeps its existing Cargo/target caching.

Build containers use client-side compilation and a shared Unix socket: the
daemon never compiles another container's source. Clients mount storage read-only.
One daemon owns the disk
cache; independent daemons must not share it. Compiler invocations alone use
the `/aoe-source` alias, including Cargo environment paths, arguments and cwd.
Make and the harness retain their absolute host paths for sibling containers.
The source alias remains mounted without the service, so existing binaries can
still resolve embedded source paths. Rust tool images carry a sccache-specific
tag so another worktree rebuilding older tooling cannot replace the adapter.
This is necessary because sccache's Rust keys still include cwd and Cargo
paths; `SCCACHE_BASEDIRS` does not normalize these Rust inputs. No rustc
`--remap-path-prefix` flags are added. Incremental compilation stays disabled.

Missing cache/socket means ordinary compilation, with no cache admission queue.
A stopped daemon also falls back to the compiler; run `make compile-cache-start`
to restart it. To clear it, run `make compile-cache-stop`, delete
`~/.cache/aoe-sccache/cache`, then run `make compile-cache-start`.
The cache is disposable and contains compiler artifacts only. Rust binaries,
proc macros and cdylibs that invoke the linker are not cacheable. This pinned
release also caches metadata-only library checks; final WASM linking still
does real work. Cache hit rate is not an RTS performance claim.

Measured on 2026-11-02, from `623de101` to implementation `27be001e`, using
fresh targets in separate worktrees after filling the cache in another:

| Command | Before (seconds) | After (seconds) | Warm cache hits / misses |
|---|---:|---:|---:|
| `make lint` | 268.35 | 171.98 | 485 / 0 |
| `make build-wasm` | 265.37 | 63.92 | 78 / 0 |

These are noisy shared-machine wall times, including admission and setup:
the WASM baseline queued for 68 seconds; the warm run waited 30 seconds for
load admission. Cargo's production WASM compilation fell from 79 to 26.69
seconds. Both production and diagnostics WASM outputs stayed byte-for-byte
identical (2,339,944 and 639,853 bytes). Cacheable lookups all hit; uncached
binaries, proc macros and nested clippy calls still account for substantial work.

## Focused checks

For bounded core/asset/simulation iteration, use `make test-game-focused
AOE_GAME_TEST_FILTER='test(catalog::packing)|test(browser_content)'` (on one
line). It uses the shared container resource policy and fails if the filter selects no tests;
`make test-unit` remains the full native gate.
If another shared-machine cleanup removes active incremental files, use the
command prefix `CARGO_INCREMENTAL=0`; Make forwards it through Docker and nested
slot commands without changing the target directory or the checks.
Workspace test builds omit compiler debug symbols to fit the shared 4 GiB
container cap, preserving assertions, overflow checks and the same test selection.
After a compiler OOM, `CARGO_BUILD_JOBS=1 make test-unit` compiles serially.
On a disk-constrained checkout, `CARGO_PROFILE_DEV_DEBUG=0` omits development
symbols. Make forwards both settings. Use the normal target directory.

Before committing, use `make fmt-check`, `make structure-check` and focused tests for each
touched crate; run `make lint` and `make perf-wasm-cap` yourself when you want clippy's or the
wasm size's answer before CI's (`make lint` also compiles the test targets of the wasm32
packages `make test-wasm` runs; clippy is not denied for wasm32 yet). `make pre-commit` checks
the staged index with formatting, structure, architecture and docs, and compiles nothing. The
agent Stop hook and `make ship` run the same light checks ([local gates](local-gates.md)).
Standalone `make preflight` also builds WASM and runs native tests through pinned
cargo-nextest, separate doctests, and a smoke benchmark. The test profile optimizes map, simulation, server, and procedural
hashing (BLAKE3) code for the
full-distance offline movement/replay regressions; debug assertions and integer
overflow checks remain enabled. Distances, tick limits, and gate floors are
unchanged. Standalone `make preflight` runs `test-unit`
only for the affected crates: the crates owning the files changed since the merge
base with `origin/dev`, plus every workspace crate that depends on them,
transitively (`cargo metadata`). A file outside every crate (root `Cargo.toml`,
`Cargo.lock`, toolchain, `.cargo/`, `gates/`, `Makefile`) selects the whole
workspace; a change under `web/`, `browser/` and `docs/` only runs no Rust unit
tests and says so. The first and last lines of the run, and so the gate
evidence, show `test-unit: N of M crates (changed: a, b; dependents: c, d)`.
CI selects for itself: a pull request's unit leg runs the crates the `select` job
named (`AOE_UNIT_SCOPE`, [CI selection](ci-selection.md)); a push to dev, the daily run, a plain
`make test-unit` and `AOE_TEST_ALL=1` run the full suite.

For local iteration, `make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-simulation
AOE_NATIVE_TEST_FILTER='test(navy::)'` runs a Nextest filter inside the shared heavy
slot. `make test-wasm-focused AOE_WASM_TEST_PACKAGE=aoe-client
AOE_WASM_TEST_FILTER=dead_naval_units` runs matching library tests with the same
browser runner, capabilities and deadline as `test-wasm`. Use the relevant focused
tests for each touched crate; client changes also require `make perf-wasm-cap`.
These developer-selected runs do not write full-gate PASS reports; CI runs those gates.

CI runs `make preflight` as two parallel legs of its `static` job (#388):
`make preflight-checks` (`deny`, `build-wasm`, the static checks and clippy) and
`make preflight-unit` (`test-unit`, then the smoke workload), the harness's
`preflight --part checks|unit`; together they run every gate `make preflight`
runs, and the job is green only when both legs are. A change without Rust code
runs one `make preflight-light` leg instead (`--part light`: format, structure,
architecture and docs checks, no compile). Each leg restores the cargo
registry and `target/` cache that the last push to `dev` saved (key: leg,
`Cargo.lock`, toolchain pin and tools Dockerfile; restore-key: the leg alone);
pull requests only read it, so they cannot evict it from the repository's 10 GB.

**Source-qualification tier (#388).** `make test-unit` excludes, and
`make test-source-qualification` runs exactly, the tests listed in
`SOURCE_QUALIFICATION` in `crates/harness/src/native/tiers.rs` (one list builds
both nextest filtersets, so a test is in exactly one run; the new target fails
when no test matches, and a harness test resolves every listed name's module
path to a real test function in some workspace crate). The list's name is
historical: its criterion is runtime over 20 s, not subject, so the full-scale
benchmark and timing measurements live here too.

| Test | Crate | Quiet-machine time |
| --- | --- | --- |
| `source_qualification::tests::orchestration::synthetic_flat_sahara_geographic_movement_exercises_full_routes_and_replay` | aoe-server | 74-90 s |
| `source_qualification::tests::orchestration::synthetic_flat_sahara_package_exercises_full_offline_qualification_contract` | aoe-server | 24-72 s |
| `source_qualification::movement::tests::continuous_source_free_run_completes_all_repeated_waypoints` | aoe-server | about 51 s |
| `map_store::navigation::tests::performance::large_navigation_lazy_tick_measurement` | aoe-server | about 158 s |
| `map_store::navigation::tests::performance::large_navigation_static_tick_measurement` | aoe-server | about 20 m 44 s |
| `game_world::economy::benchmark::tests::late_game_full_population_replays_identically_on_one_and_four_workers` | aoe-simulation | minutes |
| `game_world::economy::benchmark::tests::sleep::work_sleep_replays_the_full_late_game_workload` | aoe-simulation | about 260 s |
| `gameplay_match::tests::ai_seats::relics::a_castle_age_rust_ai_builds_a_monastery_and_banks_a_relic_in_skirmish` | aoe-server | 511-516 s on CI (#1209); per-PR: `aoe-ai` `tests::relics` cover the AI's relic decisions, the full path has none |
| `game_world::tests::scale_hooks::passes::idle::movement_tables_do_not_revisit_all_jobs_in_the_late_game` | aoe-simulation | 70-96 s on CI (#1209); no per-PR counterpart for the sleeping economy |

The budget is 3600 s (`SOURCE_BUDGET`, `budget_s` in `gates/registry.json`; the CI job 75 minutes). `.config/nextest.toml` ends a hung test after 1200 s (3600 s for the benchmark and timing tests); the unit job's `UNIT_BUDGET` (2400 s) guards a hang, it does not judge runner speed.

The late-game replay keeps a per-PR variant,
`game_world::tests::scale_hooks::determinism::the_late_game_replay_agrees_across_one_and_four_workers`,
at eight seats; it asserts it holds more than `2 * parallel::SHARD` simultaneous
movers, because below that threshold `par_map_into` runs sequentially and
agreement across worker counts would prove nothing. The two navigation
measurements have no per-PR variant: route-planning admission caps simultaneous
movers near 209 on a small world whatever the unit count or seat count, so a
cheap navigation test cannot reach that threshold, and their cross-worker
property is checked post-merge only.

The tier is a `qualification` gate (`gates/registry.json`), so it runs
post-merge, on the daily full run, not on the push to `dev`; a PR that changes walkability, pathing or source
qualification should also run it locally. The tests stay byte-identical.

**Exhaustive tier (#388).** `make test-unit` also excludes, and
`make test-exhaustive` runs exactly (`--no-tests fail`), the tests listed in
`EXHAUSTIVE` in the same `tiers.rs`: the 16-seed landscape sweeps and the
full 1024-axis geodata preparations and round-trips. The `exhaustive` gate has
the `ci` cadence (it blocks it, like `coverage`; it is not
source qualification, so it has no `qualification` cadence) and a CI job like
`qualification` (the daily full run, a run started by hand, a push to `main` and a pull request into `main`; never a pull request into `dev` and never a push to `dev`); a
harness test checks every listed name is a real `#[test]` function. Where a
test sweeps seeds or axes, a fast variant of the same assertion stays in
`make test-unit`, so a gate change or a regression visible on two seeds is
still caught per PR. Measured under load (12 cores, load 11-16):

| Moved to the tier | Time | Per-PR counterpart in `test-unit` |
| --- | --- | --- |
| `landscape_patches::tests::wilder_regions_..._on_all16_seeds` | 62 s | `..._on_two_seeds` (seeds 0 and 255, same bounds) |
| `landscape_patches::tests::stand_edges_do_not_align_to_chunk_cell_or_lattice_grids` | 61 s | `stand_edges_do_not_align_to_grids_on_two_seeds` |
| `landscape_patches::tests::openings::most_forested_country_..._on_all16_seeds` | 52 s | `..._on_two_seeds` |
| `landscape_patches::tests::openings::groves_and_forests_below_the_large_radius_are_solid` | 47 s | `..._are_solid_on_two_seeds` |
| `landscape_patches::tests::cover_follows_a_wildness_gradient_without_a_step_at_cell_borders` | 39 s | `cover_follows_a_wildness_gradient_on_two_seeds` |
| `overview::tests::vector_compose_tests::offline_gdal_overview_composes_typed_vectors_and_roundtrips_all_roots` | 165 s | none: one 1024-axis fixture; other `vector_compose` and `field_axes` tests cover worker options and coupled roots |
| `overview::tests::field_axes_tests::offline_field_axes_prepare_independent_canonical_pyramids` | 95 s | `..._at_reduced_axes` (its 128/32/64/16 iteration) |
| `overview::tests::field_axes_tests::landscape_water_and_vegetation_are_accepted_and_published_at_the_elevation_axis` | 95 s | `landscape_water_and_vegetation_axes_are_accepted_at_the_elevation_axis` (the axis acceptance asserts) |
| `hyde::hyde_tests::production_archive_stream_prepares_the_independent_1024_axis` | 75 s | none: the 2 and 128 axis HYDE tests run the same path; only the 1024 streaming windows are tier-only |
| `terrain::tests::rivers::source_river_water_never_invents_invisible_crossings` | 20 s before periodic fords | `subcell_meandering_river_blocks_water...` checks blocking water and visible fords and flood-fills both banks from one seed; the tier also searches a bank-to-bank route |

Tests above 20 s in the aoe-harness crate (QA source and
gate review) stay in `test-unit`: they are the only guard of the gate machinery.

**Expiring flaky-test quarantine (#391).** [gates/flaky.json](../gates/flaky.json)
is a strict array of `{test, gate, issue, added, reason}` entries. `gate` is
`test-wasm` or `test-e2e`, `issue` is a tracking issue such as `#391`, and
`added` is a UTC `YYYY-MM-DD` date. Unknown/missing fields, duplicate gate/test
pairs, empty metadata, invalid dates and future dates fail validation.
`make docs-check` and both browser gates reject entries older than 14 days:
remove fixed entries or resolve the tracking issue before expiry.

Nothing is skipped. After an ordinary completed failure, Rust retries the
named quarantined case at most twice per gate run (WASM: only those). A recovery prints
`flaky: <test> passed on attempt N (quarantined, #391)`; three failures still
fail the gate. For `test-e2e`, an unlisted case gets one immediate retry, and
a pass there is recorded as flaky ([flaky tests](flaky-tests.md#count-flakiness)).
WASM entries use the full runner name; E2E entries use the spec path relative
to `browser/tests`, without `.spec.ts` (for example `memory.shared-surfaces`).
E2E retries select one failed case by file, line, column, project and escaped title.
Case tracking, recovery and retry validation compare the file, line, column,
project and title path as a list; flattened titles are for display and selection
only. Playwright's global retry count stays zero. The initial shard applies once,
so retry selection cannot move a case into another shard. Filtered local
`make test-e2e` runs use quarantine too; duel checks do not.
The reporter supplies the selected test IDs, full-run status and raw step/error
evidence. Every selected case must have a completed result; a runnable case
reported as skipped fails the gate. Only assertion errors in `expect` steps
outside setup/teardown qualify. Hook or fixture failures, worker exits, test
timeouts, whole-run timeouts and interruptions fail without recovery.

Each recovered pass appends one JSON object with `test`, `gate`, `issue` and
`attempt` to the run's fresh JSON-lines report: `reports/wasm/quarantine.jsonl`,
`reports/e2e/playwright.quarantine.jsonl`,
`reports/e2e/playwright-shard-i-of-n.quarantine.jsonl`, or
`reports/e2e/filtered.quarantine.jsonl`. These countable records survive a later
failure in the same run; CI uploads them with the browser reports. E2E keeps
the original Playwright JSON plus separate retry JSON files. Incomplete reports,
compile errors, cancellations and runner failures do not earn quarantine retries.

Completed E2E failures name each unresolved case's spec location, project and
full title path, actual `failed` or `timedOut` status, duration in milliseconds,
and first error line (up to 200 characters). Diagnostics show at most 40 cases,
name the omitted count, and retain the report's expected/unexpected/skipped/flaky
counts. A completed timeout never earns a quarantine retry. `interrupted` means
a selected case lacks a final result, has status `interrupted`, or the report
contains global errors; those diagnostics name the affected cases and global
error lines too. A retry error retains unresolved initial-run failures alongside
the retry diagnostics. Original JSON reports retain the complete evidence.

The proof that a flaky browser test is fixed is `make test-e2e-repeat`, run by the
`e2e-repeat` workflow ([flaky tests](flaky-tests.md)).

`make test-wasm` runs the client browser integration tests and the
client and rendering library `wasm-bindgen-test` cases in pinned headless
Chromium through a disposable ChromeDriver container. On failure it retries the
browser suites exactly once when at least one named failed test reports a runner
WebGL context/graphics error (#391), even alongside value assertions or other test
failures. The log names the tests with context errors; the second full run decides
the gate. Each test keeps one two-retry quarantine allowance for the entire gate,
including the whole-suite fallback. Exhausted quarantined failures fail immediately
rather than obtaining more attempts through that fallback. Only the existing
narrow WebGL2 creation, lost-context, graphics,
shader, and link error messages qualify. Caught Rust panics include the runner's
`JS exception that was thrown:` / `RuntimeError: unreachable` section; that is
normal test failure detail. An unlisted pixel-only failure does not retry.
Incomplete or unrecognized diagnostics, compile errors, non-1 exits, cancellation, and timeouts
fail immediately. Complete failed-run stdout is kept
under `reports/process/` for classification alongside the usual bounded excerpt;
classification is limited to 8 MiB and requires a complete stderr tail. Native
suites and the duel's focused checks do not retry. Browser-only regressions
must use `#[wasm_bindgen_test]`; native `#[test]` cases in WASM-only modules do
not run in this gate. It writes
`reports/wasm/browser.json`; a successful WASM compilation alone does not pass
this gate. `make test-e2e` runs both an explicit WebGPU project under Xvfb with Vulkan
SwiftShader and a game-only project with default browser launch settings. It and
`make duel-check` first validate the stored packages in `local-assets/map-packages`;
packages from before a format change fail with an "invalid stored map package"
error, which names the files and says to regenerate them or move the directory aside.
In `make duel`, a wasm run that panics (a shared helper's assertion prints no test
name) or aborts after printing tests is a failed run, saved in `check.json` with the
panic's location and assertion. At green the implementer keeps its attempts and sees
them. At red a nameless panic counts only inside a file the tester changed; a panic that
follows a named, pre-existing failing test belongs to that test and never counts. Otherwise
round 1 refuses the check and keeps the tester's work, and an attack round drops the attack.
Game checks cover rendered pixels, movement, resize, and compatibility startup
after a missing WebGPU API, null WebGPU context, or unavailable adapter. WebGL2
checks require real shader pixels, depth/material parity, moving units, bound-
context startup failure, and idle/interactive context restoration. Explicit
software compatibility checks deny both WebGPU and WebGL2, keeping Canvas 2D
coverage rather than silently testing the accelerated tier.
The WebGPU project also checks actual canvas background and four sprite colors in a full-page
screenshot, along with reconnect and independent subscriptions.
`make test-memory-source` requires an already activated real-pack source map,
`AOE_POLISH_SOURCE_URL`, and `AOE_POLISH_SOURCE_HASH`. It checks a bounded camera
route on WebGPU, forced Canvas and default Chromium; missing inputs fail this
focused target. Ordinary E2E skips that external qualification when inputs are
absent. See [render polish](geodata/render-polish.md) for RSS bounds and limits.
`make coverage` records LCOV and JSON, excludes inline test modules from the
production-line denominator, and reports counts and missing sources for the
overall total, protocol, asset parsers, and policy/report logic.
The coverage run instruments the native Playwright harness and server, and the
native browser WASM runner. It selects the server built by cargo-llvm-cov and
requires graceful shutdown so its execution counters are written. These are
native coverage records, not instrumentation of JavaScript or browser WASM.
Browser, WASM, asset, performance, QA, and artifact gates need
separate evidence.
The offline geographic regression runs all five 20 km orders and replay through
the same movement executor as source qualification, using persisted synthetic
pages. Source-specific northbound and connectivity diagnostics remain in
`make map-source-qualify` and focused diagnostic tests; the synthetic movement
fixture does not claim those real-source results.
`make fuzz-smoke` runs 512 libFuzzer cases against each DRS, SLP, palette,
pack-manifest, map-package/request, environmental-page, and compact-chunk parser.
The map campaigns begin with generated valid seeds; accepted package/page/chunk
values must retain their meaning and identity through serialization roundtrips. It uses a separately pinned nightly toolchain and keeps
new corpus inputs and crash artifacts outside Git. `make fuzz-nightly` gives
each target a 300-second campaign in five completed 60-second segments. Both write versioned reports under
`reports/fuzz/`; a discovered crash fails the gate.
When active corpus pressure warrants maintenance, the harness copies all active
inputs into ignored, content-addressed `fuzz/archive/` storage before running
coverage-guided `cargo fuzz cmin`. It restores canonical seeds afterward and
keeps crash artifacts untouched. Between nightly segments and after a completed
target, material corpus growth triggers archive and minimization before fuzzing
continues. If storage is still above 85% it tries other large corpora
and fails if headroom cannot be restored. During each target it watches the fixed active
corpus and artifact quotas and cancels the target at a 95% guard; cancellation
or fewer than five completed nightly segments is a failure. Reports record
segment counts, completed fuzz seconds, maintenance, each target's elapsed time
and outcome, and the storage snapshots. Archived inputs
are outside the active quota and must be retained separately.


Pull-request CI runs `make ci-select` against the base commit and records the
selected jobs in `reports/gates/selection.json`. A pull request runs only the
jobs and unit tests its change can break, derived from the crate dependency
graph ([CI selection](ci-selection.md)); unknown paths and missing base
information select every job. The `select` job writes one "runs because" or
"skipped because" line per job to its summary, and `make ci-explain` prints the
same for the current branch against `origin/dev`. The aggregate `required` check
recomputes the selection at the checked-out revision and requires success for
each selected job; only unselected jobs may be skipped. `make ci-check` validates
that contract locally when supplied the manifest and job results.

**Sharded browser suite (#388).** The Playwright suite ran on one serial worker
and took 19.5 of 20 minutes on the 4-core runner, behind `browser-check` and
`test-wasm` in the same job. CI now runs it as the `e2e` job, a matrix of
parallel jobs, `AOE_E2E_SHARD=i/n`, beside the `browser` job (`browser-check`, `test-wasm`).
A push to `dev` and the daily run run every test on four shards; a pull request runs the tier
`select` chose on two to four ([e2e tiers](ci-selection.md#the-e2e-tiers), handed over as
`AOE_E2E_SCOPE`: the harness drops the tests of every other spec from the shard plan). The registry's `e2e` job holds `test-e2e`, so it
is selected exactly when that gate is, and `required` takes the matrix result,
which is success only when every shard passed. Each shard builds its own server
and WASM bundle, then runs `make test-e2e`. The harness discovers the tests,
assigns longest-duration tests first to the least-loaded shard (stable title
and shard-index ties), and passes `--test-list` to Playwright. Unknown tests
weigh the median committed duration. The filtered discovery and execution
must both match the assignment exactly. Its container is named
`aoeworld-e2e-shard-i-of-n-…`, it writes `reports/e2e/shard-i-of-n.json` (the
release evidence's fields plus its shard) instead of `reports/e2e/pass.json`,
and CI uploads `e2e-i-diagnostics`. On a `dev` push each shard also uploads
`e2e-evidence-i`, and the `e2e-evidence` job runs `make e2e-evidence`, which
refuses unless every shard 1..n is present, passed and names one revision, then
writes `pass.json` and uploads `release-e2e-evidence`. The shards together run
every identity of their scope once. `make test-e2e` without `AOE_E2E_SHARD` runs the whole suite and writes
`pass.json`. `make coverage` is native-only and runs no browser suite. `AOE_E2E_SHARD` must be
`i/n` with `1 <= i <= n <= 16` (and n is the scope's count); it does not apply to the duel's focused specs.

Regenerate `crates/harness/src/e2e/shard/durations.json` with
`make e2e-durations E2E_DURATION_ARGS='path/to/shard-1.json path/to/shard-2.json path/to/shard-3.json path/to/shard-4.json'`
using disjoint Playwright JSON reports from one complete run. Weights are
summed attempt milliseconds rounded to seconds (minimum one); the command
prints simulated shard minutes using the original measurements. To refresh
the real discovery partition fixture too, run `make e2e-list` and append
`--list .cache/e2e-list.json` to `E2E_DURATION_ARGS`. The list format
`[project] › file › suite › test` follows Playwright 1.64.1's `loadTestList`;
line numbers are deliberately omitted so source edits preserve weights.

**Focused runs (`AOE_E2E_SPECS`).** To reproduce one spec through the
slot-managed command, name it: `make test-e2e AOE_E2E_SPECS=tests/village/selection-density.play.spec.ts`.
The value is a space- or comma-separated list of paths or globs under
`browser/tests` (`*` stays in one directory, `**` crosses directories); each
must select at least one `*.spec.ts`, or the run fails at once and names the
pattern. The harness passes the resolved specs to Playwright on one worker and
writes its JSON report to `reports/e2e/filtered.json` (recreated each run). A filtered run exits with Playwright's status, so a failing
selected test fails it; it expects no release evidence (`pass.json`), which
only the whole suite writes. The harness creates
`reports/e2e/` itself. `AOE_E2E_SPECS` is refused when `GITHUB_ACTIONS` or `CI`
is set, so a filtered run can never count as the CI e2e, and it cannot be
combined with `AOE_E2E_SHARD`.

**One server per worker (#388).** `make test-e2e` starts `AOE_E2E_WORKERS`
disposable game servers (`1..=8`, default 3), each on its own free port and
with its own copy of the map store, and gives the browser container their URLs
in `AOE_BASE_URLS`. Set `AOE_E2E_PORT_RANGE=8200-8209` to restrict those host
listeners to an inclusive range; occupied ports are skipped, and exhaustion
fails without falling back to another port. Unset, the OS chooses free ports.
The same setting bounds the WASM test HTTP server and WebDriver; browser
debugging uses a pipe.
Playwright runs that many workers; the fixture in
`browser/server.ts` points a test at the server of its `parallelIndex`, so no
two workers share server-wide state. Every spec imports
`test` from that file, not from `@playwright/test`. `--shard` and workers
combine: each shard runs its tests on all workers. The coverage run keeps one
instrumented server and one worker (`AOE_E2E_WORKERS` above 1 is refused with
it), and the duel's focused specs run on one. Each worker also runs a software
WebGPU browser, so a loaded host can push a heavy test past its 30 s timeout;
lower `AOE_E2E_WORKERS` there. CI sets it to 1: on GitHub's 4-core runner three
servers per shard timed out heavy rendering and memory specs (#457's first run), so
the parallel workers serve local machines with more cores.
Do not claim a complete gate until they exist and pass at the exact revision.

## Failure output

When a supervised command fails, times out or is cancelled, the harness keeps
its full output in `reports/process/<program>-….log` and prints a failure
excerpt before the `exited with …; log: …` line: failing test lines, `panicked
at` with its assertion lines, `test result: FAILED`, and compiler `error`
lines with their location, de-duplicated and capped at about 40 lines and 4 KiB
(or the last 15 non-empty lines when nothing matches). Read the excerpt before
the log path: the last line of console output is often not the cause.

## Rust test placement

Tests live in `tests.rs`, `tests/` or `*_tests.rs` (`#[cfg(test)] mod tests;`), next to the module's existing tests
and shared builders; a new file goes in an existing `tests/` directory declared by its `mod.rs` (`make duel` enforces this). Extending or folding existing tests is welcome; losing an assertion never is.

## CI image builds

Every validation job first runs the `.github/actions/docker-setup` composite
action. It points the runner's Docker daemon at `mirror.gcr.io` for Docker Hub
pulls (base images stay digest-pinned; the daemon falls back to Docker Hub when
the mirror misses), switches to the containerd image store, and sets
`DOCKER_BUILD_CACHE=type=gha,version=2`. The Make image targets then pass
`--load --cache-from` with one GitHub Actions cache scope per Dockerfile, so
unchanged tool images are restored from layers rather than rebuilt; a push to
`dev` also passes `--cache-to` (`DOCKER_BUILD_CACHE_SAVE`), a pull request never
writes the cache. A cache export failure is ignored and a missing cache only
means a full build. Release jobs (`dev-artifacts`, `release-candidate`,
`main-promotion`) use only the mirror, the default image store and uncached
builds. Locally `DOCKER_BUILD_CACHE` is empty and `docker build` is unchanged.

## Registry and plans

[Registry v2](../gates/registry.json) owns path globs, suite implications,
prerequisites, cadence metadata, and the validation job map. Use `make gate-plan`
for a conservative PR plan and `make gates-docs` to regenerate the registry table;
`make test-harness` exercises the Rust harness and CLI regressions in Docker, one process per test (nextest, as `test-unit`: the fixtures set `PATH` and other process variables, so threads of one process race).
For red/green work, `make test-harness-focused HARNESS_TEST_FILTER=<substring>`
selects matching test names; it does not replace the full gate.
Unknown paths and unavailable CI comparison bases select every job. CI's job
selection reads `gates/ci-rules.json` and the crate graph, not the registry's
suite globs (those still drive the edit, stop, commit and preflight cadences, which hold only light checks).
The manifest retains the requested and resolved base, the registry and rules
hashes, the jobs with their reasons, the static legs, the unit scope and the
dependency-first list of gates the selected jobs execute; aggregate validation
recomputes them all.

Plans do not imply automatic edit/stop interception. The opt-in local `gate-run`
executor is available; protected judging and CI migration remain subsequent work.
Existing Make/CI dispatch remains active; full suites run in CI rather than
being required at each handoff.
Source/artwork/hardware checks are explicit qualification plans, never silently
substituted by synthetic tests. Release publication is not a generic cadence.
Pull requests into any branch receive the same validation, so a stacked pull
request is tested before its parent merges; protected branch publication is unchanged.

## Exact static inputs

`make pre-commit` now checks an exported index tree, not unstaged working bytes.
Formatting (including fuzz), structure, test placement, architecture and docs
checks always run. Native workspace/all-target Clippy and wasm test compilation
also run, with the [test-first exception](shipping.md#tester-and-implementer-make-duel). A nonempty
Index change containing only Markdown paths classified as docs/static by the
gate registry skips compiler checks only for additions and content edits. Deletions, renames,
type or mode changes, instructions, unknown paths, data and
mixed changes retain compiler checks. Git's effective hook index
is forwarded into Docker: `commit -a` and pathspec commits use temporary indexes,
not necessarily the ordinary index. No source `write-tree` or index refresh runs.
Private Git metadata disables checkout conversions; raw file bytes and modes
are checked against that exact tree before/after each static check.

`make scope-check` reports index identity and affected paths without running gates.
A full resolved commit ID may be passed to the Dockerized CLI's `scope-check
--revision` option; symbolic refs are refused. Working preflight still checks
working source and runs the same native tests/smoke. Exported index/commit inputs
exclude ignored reports, original assets, untracked files, and copied caches; Cargo outputs stay
outside exported inputs. Linked worktrees and split indexes are covered.

These are consistency checks, not hostile same-user isolation or a trusted
judge. Reverted edits between probes, mutable caches, arbitrary candidate build
scripts, and source bootstrap compilation remain limits. Bare/unborn roots,
non-UTF-8 paths, conflicts, intent-to-add, symlink/gitlink input paths, and indexes
outside this checkout's Git metadata fail closed. Shared cadence execution and
protected-base authority remain subsequent stack work; no provider hook is
claimed installed.

## Local shared execution and evidence

`make gate-run HARNESS_CADENCE=edit HARNESS_SCOPE=working` runs the selected
named checks in deterministic prerequisite order. Before first use, build
`make tools orchestrator-tools` and supply an existing user-owned evidence
directory outside the repository and all caches via `HARNESS_EVIDENCE_DIR`.
The default `/tmp/aoeworld-harness-evidence` must also be prepared/owned by the
caller; Docker auto-created root-owned directories are not a writable substitute.
The evidence mount is added only to this bootstrap coordinator, not normal gate
containers. Direct Dockerized `gate-run --job JOB --output DIRECTORY` runs all
declared validation-job members and prerequisites, including static CI's full
preflight; `--scope commit --revision FULL_OID` selects a committed input.

Every selected gate gets PASS, FAIL, UNAVAILABLE, or SKIPPED. Missing retained
success output, missing capabilities, blocked dependencies, and budget exhaustion
are not PASS; changed input identity makes the entire ledger INVALID. Logs retain
bounded stdout and stderr even on success, with digests and truncation flags.
Ledger/log writes are atomic, mode 0600, fsynced, and outside declared writable
input/cache mounts. The versioned semantic BLAKE3 registry hash is shared with CI
selection; set-like arrays are sorted and all scheduling policy is bound.

Linux SIGINT/SIGTERM cancel the CLI's owned command group and retain non-PASS
results. Pipe reads cannot wait indefinitely on escaped descendants: nonblocking
per-poll quotas and a 200 ms drain grace bound captured output; escaped sessions,
Docker-daemon work, and uninterruptible kernel waits are separate limits. The
CLI includes scope preparation/image observations/final verification in elapsed
time and subtracts preparation from execution budget, but Git endpoint probes
are not themselves wall-supervised. External Cargo/target caches are projected
into exported containers rather than copied, and remain mutable inputs.

This ledger always says `authoritative: false`, even when every named command
passes. Candidate bootstrap/Make and same-user filesystem access can forge
local evidence. Post-run immutable Docker ID observations do not prove the
images a hostile Make used. Source-assets, real-geodata, and hardware capabilities
remain unavailable without qualified inputs; no environment flag manufactures
qualification. Existing CI and preflight gates remain unchanged.
