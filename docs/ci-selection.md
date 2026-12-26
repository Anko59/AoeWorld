# CI selection

Owner, 2026-11-26: "I need a better test run policy, where PRs that touch different parts of the code trigger
different tests. So everything doesn't run all the time."

A pull request runs the jobs, the unit tests and the static checks its change can break, and the `select` job says why.
Owner, 2026-11-30: "To make the CI faster, we can implement different tracks for dependency bumps, roadmap changes, and other simple changes that don't require all the tests like the performance tests. Actually, they should require much less tests. Just linters maybe." So three [tracks](#tracks) run far fewer tests than the crate rule.
The daily full run (04:13 UTC, `schedule` in `ci.yml`) runs everything; a push to `dev` runs everything but three slow jobs that feed nothing the dev build reads (see [the safety net](#safety-net)); the nightly runs its own long jobs and does not use the selection. The code is `crates/harness/src/gates/select/`; the data is
[`gates/ci-rules.json`](../gates/ci-rules.json); `make ci-select` writes the manifest and
[testing](testing.md) describes the jobs.

## The rule

1. **A changed file maps to a crate.** The crate is the one whose directory holds the file, among the workspace
   members and the two crates outside the workspace (`crates/sdk-python`, `fuzz`). `cargo metadata` gives the
   dependency edges; nothing in the rules lists which crate depends on which.
2. **A job runs when a changed crate is in the build closure of a crate it builds or tests.** The job table in the
   rules file names those crates: `browser` (wasm tests: `aoe-client`, `aoe-rendering`, dev-dependencies included),
   `e2e` (`aoe-client`, `aoe-server`), `target-performance` (`aoe-assets`, `aoe-client`, `aoe-protocol`,
   `aoe-server`, `aoe-simulation`), `fuzz-smoke` (the fuzz targets, the Python bindings and `aoe-server`, which the bindings' tests run),
   `game-score` (`aoe-server`: the game played on the owner's map, see [below](#the-game-score-job)). A build follows normal
   and build dependencies only, so a dev-dependency cycle (the SDK's tests use the server) does not make a Rust AI
   change rebuild the Python bindings.
3. **Paths outside crates have explicit rules.** The nightly film scripts in `browser/night/**` run
   `browser-check`, including both Node test suites. A test guards against importing these scripts
   in Playwright or the client. Other `browser/**` and `web/**` paths run `browser` and `e2e`;
   `baselines/**` runs `target-performance`; `ai/**` runs the static checks only; `qa/**` and `reports/**` are
   inputs some tests read; instruction files and skills are inputs of the harness tests; `.github/**`, `.config/**` (how nextest runs every test), `make/**`,
   `gates/**` (except `gates/movement-caps.json`, which only the architecture lint and its tests read, so it runs the
   harness tests, and `gates/lanes.json`, `make/ship.mk` and `make/help.mk`, the agents' lane rules and commands, which
   run the harness tests too), `docker/**` (but the tool images), the Makefile and `.dockerignore` select everything; `deny.toml` runs the static checks that
   compile. Documentation, dependency files and inert workflows take a [track](#tracks).
4. **A file some test reads runs that crate's tests.** A crate whose sources name the file (or the directory that
   holds it, alone or with a dynamic name) runs its unit tests, and nothing else: a golden under `browser/tests/wire`
   that a protocol test includes runs the protocol's tests and their dependents.
5. **Harness changes.** A file of `crates/harness` selects the jobs whose code uses it (`harness_modules` in the
   rules, first match wins): `perf*` selects `target-performance`, `e2e` selects `e2e`, `wasm_test` selects `browser`,
   `game_score` selects `game-score`, `fuzz` and `sdk_python` select `fuzz-smoke`, and a helper a job module calls
   (`ship/run.rs` for e2e, `perf_comment` for both performance jobs) selects that job too. The selector itself
   (`gates/select`, `gates/registry`), the job runner every job goes through (`process`, `jobs/guard.rs`, `resources`,
   the git and lock helpers of `ship`) and the files they use list every job. Every other
   file (agent commands, `ship`, planning, review, the CLI wiring, `devserver`, `disk`, ...) selects no job: the static
   checks and the harness unit tests cover it. The test `harness_reach` reads the `use` graph of the sources and fails
   when a file that a job's code uses selects less than its user, so the list stays true as code moves; a file nothing
   names defaults to the narrowed rule, so a new job module needs a rule of its own.
6. **A path no rule covers selects everything.** A test checks every tracked path against the rules, so a new
   top-level path fails it until someone writes its rule.

## What each change runs

Unit scope is the changed crates plus every crate that depends on them, edges of any kind. The tests in
`gates/select/tests/table.rs` pin each row.

| Change | Jobs that run besides `static` | Jobs skipped | Unit tests | Static legs |
|---|---|---|---|---|
| documentation, the roadmap, Markdown anywhere (even a file a test names) | none | all | none | light |
| `ai/` Python only | none | all | none | light |
| `crates/client` only | browser, e2e, target-performance (bundle size only) | fuzz-smoke | client | checks, unit |
| `crates/rendering` only | browser, e2e, target-performance (bundle size only) | fuzz-smoke | rendering, client, harness | checks, unit |
| `crates/simulation` only | browser, e2e, target-performance, fuzz-smoke, game-score | none | simulation, client, sdk, server, ai, harness | checks, unit |
| `crates/ai` (the Rust AI), `crates/server` | e2e, target-performance, fuzz-smoke, game-score | browser | ai (server), server, sdk, harness | checks, unit |
| `crates/protocol` | browser, e2e, target-performance, fuzz-smoke, game-score | none | protocol and every dependent | checks, unit |
| `crates/map` | browser, e2e, target-performance, fuzz-smoke, game-score | none | map and every dependent | checks, unit |
| `crates/geodata` | none | all | geodata | checks, unit |
| `crates/assets` | browser, e2e, target-performance, fuzz-smoke | game-score | assets, client, harness | checks, unit |
| `crates/sdk-python/src`, `fuzz/fuzz_targets` | fuzz-smoke | browser, e2e, target-performance | none (outside the workspace) | light |
| `crates/harness/src/perf_comment` (both jobs write the comment) | target-performance, game-score | browser, e2e, fuzz-smoke | harness | checks, unit |
| `crates/harness/src/game_score` | game-score | browser, e2e, target-performance, fuzz-smoke | harness | checks, unit |
| `crates/harness/src/review` | none | all | harness | checks, unit |
| `crates/harness/src/ship` | all | none | whole workspace | checks, unit |
| `.github/**` but the inert files below, `.config/**`, `make/**`, `gates/**` but the caps file | all | none | whole workspace | checks, unit |
| `gates/movement-caps.json` | none | all | harness (its sources name the file) | light, unit |
| a bump of Cargo files, the toolchain or `docker/**` (and nothing else) | none | all | none | checks |
| a bump of `browser/package*.json` | browser (`browser-check` only) | all others | none | light |
| a bump of `ai/pyproject.toml` or `.github/dependabot.yml` | none | all | none | light |
| a bump plus any other file | all | none | whole workspace | checks, unit |
| `nightly.yml`, `weekly.yml`, `e2e-repeat.yml`, `cache-trim.yml`, `dev-status.yml`, `dev-checks.yml`, `site.yml`, `bumps.yml`, `CODEOWNERS`, the templates | none | all | harness | light, unit |
| a data file under `docs/` that e2e or harness code reads (`docs/geodata/*.json`) | none | all | the crates whose sources name it | light, unit |
| `browser/night/**` only | browser (browser-check only) | all others | harness | light, unit |
| `browser/tests/**` only | browser, e2e | target-performance, fuzz-smoke | harness (its tests read the directory) | light, unit |
| `deny.toml` | none | all | none | checks |

`native-coverage`, `qualification` and `exhaustive` run on the daily full run, on a run started by hand (`workflow_dispatch` on `dev` or `main`) and on a pull request into `main` (the release candidate), never on a pull request into `dev` and never on a push to `dev` (the skip reason says so).

The **static legs** are the matrix of the `static` job: `light` (`make preflight-light`: format, structure, architecture,
documentation and workflow (`make workflow-lint`, actionlint) checks, no compile), `checks` (`make preflight-checks`:
those plus `deny`, the wasm build and clippy) and `unit` (`make preflight-unit`: `test-unit` for the unit scope, then `perf-smoke` when the scope holds the
simulation, the server or the protocol, or a harness performance module changed). The workflow reads
`static_parts` and `unit_scope` from the `select` outputs; `AOE_UNIT_SCOPE` carries the scope to the leg.

## Tracks

A track is a change whose every path is of one kind; one other path takes the change back to the crate rule.

- **Documentation** (Markdown under `docs/`, `README.md`, `LICENSE`, `THIRD_PARTY.md`, Markdown anywhere that no instruction or gate rule claims): the `light` leg only (format, structure, architecture, `docs-check`). No unit test runs, even when a harness test names the file. Instruction files (`AGENTS.md`, `docs/agent-*.md`, skills) are inputs of the harness tests and keep running them; a file under `docs/` that is not Markdown is data some code reads (`docs/geodata/*.json` feed the e2e matrix), so it keeps the mention rule.
- **A dependency bump**: Cargo files (`Cargo.toml`, `Cargo.lock`, `crates/*/Cargo.toml`, the manifests and locks of `fuzz` and `crates/sdk-python`), `rust-toolchain.toml` and the tool images (`docker/*.Dockerfile`) run the `checks` leg: format, clippy on every target, `deny` and the wasm build, so the tree still compiles natively and for the browser and passes the audit. `browser/package.json` and `browser/package-lock.json` run the `light` leg and the `browser` job in its `check` scope: `make browser-check` (the tooling installs and type-checks), no WebAssembly test. `ai/pyproject.toml` and `.github/dependabot.yml` run the `light` leg. No unit, e2e, performance or fuzz job runs.
- **Inert workflows**: `nightly.yml`, `weekly.yml`, `e2e-repeat.yml`, `cache-trim.yml`, `dev-status.yml`, `dev-checks.yml`, `site.yml`, `bumps.yml`, `CODEOWNERS` and the templates run the `light` leg and the harness unit tests, and no other job. A pull request's CI does not execute them (the schedule, the dispatch or `dev`'s own copy does), but harness tests read them, some as guards (only `cache-trim.yml` may hold `actions: write`; the nightly holds no copy of a push job), so those tests keep running. `ci.yml`, `.github/actions/**`, `docker/**` that is no tool image and any workflow nobody listed select everything.

**What the tracks no longer catch before the merge.** A behaviour change inside a new dependency version (the bump compiles and passes `deny` but no test runs against it); a Markdown file that a test reads (the test fails on the push to `dev` instead). The push to `dev` runs every job but three and the daily full run runs every job, so each of these is caught after the merge, on the next run; when it fails, the tracking issue of CI on `dev` ([issues](issues.md#ci-on-dev-one-tracking-issue)) names the failed job and step and the commits since the last green run.

**Scopes.** The manifest carries what the narrowed jobs run (`scopes`, the `select` output of the same name): `browser` is `check` for the npm bump and for browser jobs triggered solely by `web/**`, `browser/night/**`, `browser/tests/**` and their `gates/e2e-tiers.json` list, provided no game crate names a changed input. These PRs still run browser-check and the selected Playwright tier for web or spec changes. WebAssembly tests use crate-local JavaScript and `browser/webdriver.json`. Changes to those files, shared wire fixtures read by Rust, or other mixed inputs keep the `full` browser scope; `perf` is `size` when `target-performance` runs only because a client crate changed and no simulation, protocol, asset or server crate did (`kernels` of the job in the rules file: the crates whose change runs the pressure step; the instruction kernels it once named were deleted in #1109), `full` otherwise. At `size` the pressure step does not run; `make perf-bundle` (the optimized bundle against its baseline) runs at both scopes. `e2e` is the [tier](#the-e2e-tiers) the `e2e` job runs, its shard count and its spec files (`full` when the job does not run). `required` compares the scopes with the rest of the manifest.

## The e2e tiers

The regular pull request tier fits on one worker with one client and server build.
Run 51975205743 spent 11m43s and 15m29s on two runners. The release builds alone
took 3m47s and 4m51s alongside the client builds. One runner saves the second
setup at the cost of waiting for both sets of tests in sequence. The tier keeps
its 1,200 seconds of test weights. Selections with extra specs keep 600 seconds per shard, and the full
suite keeps four shards. No test timeout or job deadline changes.

Owner, 2026-11-26: "You can also defer to nightly tests that are useful but not critical and slow […] PRs that touch different parts of the code trigger different tests." Owner, 2026-11-30: "Removing tests is also a great way to get CI […] running faster."

The Playwright suite was the longest wait of a pull request: four shards of about 26 minutes (about 3 of setup before the first test, about 21 of tests). [`gates/e2e-tiers.json`](../gates/e2e-tiers.json) puts every spec file in exactly one tier, by path (no spec is edited for it):

- **`pull_request`**: the specs that protect the main journeys (start a game, play, order, train, build, trade, reconnect) and those that caught breakage no client change explains in the last two weeks of CI. They run on every pull request that selects the `e2e` job.
- **`post_merge`**: every other spec. They run on the push to `dev` and the daily full run, which select everything and so run all specs on four shards.

A pull request that selects `e2e` runs the `pull_request` tier, plus every spec file it adds or changes (a new spec runs whatever the file says), plus, for a change to a path of `client_paths` (`crates/client`, `crates/rendering`, `browser/**`, `web/**`, and the few server and map files that decide what a spec sees, such as where a town starts), the specs of the *area* each changed path belongs to (`areas`, first match wins: a client module and the spec directory it feeds). A path of `client_paths` that no area covers runs **every** spec on four shards, because the specs it touches are unknown. A non-spec file under `browser/tests` (a helper or fixture) that no area names runs the specs that import it, directly or through other helpers (the import graph is read from the checkout, `select/imports.rs`); one that no spec imports (a script loaded by path) runs every spec.

Paths that stay uncovered, and so run the whole suite, because every spec depends on them: `crates/client/Cargo.toml`, `src/lib.rs`, `src/playground.rs`, `src/playground_fixture.rs` (the terrain fixture of `tests/synthetic-map.ts`), `src/playground_game.rs`, `src/playground_init.rs`, `src/playground_map.rs`, `src/playground_map/ui.rs` and `src/playground_status.rs` (the client's root, loop, setup and the status text every spec reads); `web/index.html`, `web/play.html` and `web/diagnostics.html` (the pages the specs open); `browser/package.json`, `package-lock.json`, `playwright.config.ts` and `server.ts`; and a helper no spec imports. A helper nearly every spec imports (`tests/game-assets.ts` reaches 136 of 184 specs, `tests/village/fixtures/resources.ts` 79) runs those specs on four shards. The shard count is the weight of the selected specs (the shard plan's `durations.json`) divided by `shards.target_seconds` (600, doubled for the fixed tier alone), rounded up, between `shards.min` (1) and `shards.full` (4); everything selected and the whole suite use `full`; the select summary and `make ci-explain` print the tier, the number of spec files and the shards, and that the rest runs on the push to `dev`. A test without a weight counts as the median, so the shards drift apart as tests are added: renew the weights from the four `e2e-<n>-diagnostics` artifacts of a green run on `dev`, `make e2e-durations E2E_DURATION_ARGS="<the four playwright-shard-<n>-of-4.json> --list <playwright-shard-1-of-4.all.json>"`. The job reads the tier as `AOE_E2E_SCOPE` and drops the tests of the other specs from the shard plan.

A test pins the data: every `*.spec.ts` under `browser/tests` is in exactly one tier and every listed path exists, and the failure says which entry to add, remove or merge. A pull request that adds, renames or deletes a spec edits the file in the same change. A change to the file runs the `e2e` job alone, every spec on four shards: it is that job's data, not a gate of every job (#1109, step 2: four of the last 30 pull requests ran the game job only because they edited it).

**What a pull request no longer catches before the merge.** A change that touches no client code and breaks a post-merge spec (a server or simulation change that only a camera, rendering, landscape or detailed-interface spec shows), and a client change whose area is wrong or too narrow: the `dev` push runs the spec and `dev` is red until the next fix. The daily full run, and the issue that tracks a red `dev` (#1141), are where it shows.

## The game score job

`game-score` is a job like the others, with two lists beside its crate that the other jobs do not have
(`inputs` and `ignore` in its rule, [game score](scale/game-score.md#in-ci)):

- It runs when a changed path is in the build closure of `aoe-server` (the simulation, the Rust AI, the map, the
  protocol, the SDK, core and scenario crates), or is an input the rule names: `Cargo.toml`, `Cargo.lock`,
  `rust-toolchain.toml`, `crates/harness/Cargo.toml` and `crates/harness/src/game_score`. The harness modules
  `game_score` and `perf_comment` select it too, and so does `gates/benchmark/**` (its rows,
  [benchmark rows](scale/benchmark-rows.md)). A push to `dev` always runs it.
- A path under `ignore` never runs it: the tests, benchmarks, examples and notes of those crates are not part of
  any build of the server.
- The rule's `inputs` and the directories of the closure are also what the results cache hashes, file by file and
  less the files `ignore` names, so the list that decides whether the game score runs is the list that decides
  whether a stored result is still true: a change to a test or a note of a game crate neither runs the job nor
  changes the key.

## See why

The reason of a run-everything path names the glob that matched it (`Makefile`, `make/**`, `gates/**`). The `select` job writes one line per job to its summary, "runs because aoe-client builds on aoe-simulation, which
changed (crates/simulation/src/lib.rs)" or "skipped because no changed crate is in the build closure of ...", then the
unit scope line. `make ci-explain` prints the same for the current branch against `origin/dev` (`CI_BASE=<ref>`
changes the base); it counts commits only, so commit before reading it.

## Safety net

The daily full run, a run started by hand on `dev` or `main` and a push to `main` select everything: with no base there is no changed path, and no changed path selects
everything. A push to `dev` selects everything but `native-coverage`, `qualification` and `exhaustive`
(owner, 2026-11-26: "You can also defer to nightly tests that are useful but not critical and slow"; 2026-11-30: "I want faster delivery overall, not just CI."):
they were 65 of the 256 runner-minutes of a push (35, 18 and 11.5) and none feeds `dev-artifacts`, which reads the e2e evidence and the performance report of its own revision. A pull request into `main` runs them, with the `ci` cadence narrowed by its changed paths (a release candidate changes most paths), so a release stays as tested as it was when the push to `dev` ran them.

**What a push to `dev` no longer catches, and where it is caught instead.** A coverage drop or a failure of the instrumented suite (`native-coverage`), a failure of the slow source-qualification tests (`qualification`) and of the 16-seed and full-axis sweeps (`exhaustive`) appear on the next daily full run, at most 24 hours after the merge, or on the pull request into `main` that promotes the revision. `make dev-ci-status` handles it: a push run whose three jobs are skipped ends in success, so it reads green; a failure of one of the three on the daily run turns the tracking issue red (it names the job) and stays red through green pushes, because a push proves nothing about jobs it left out, until a later daily run passes. The push runs of a busy day replace each other while they wait, so the daily run is the one complete run
nothing replaces: it has its own concurrency group (a push neither cancels nor waits for it), and `dev-artifacts`,
`release-candidate` and `main-promotion` never run on it. After a push or the daily run ends, `make dev-ci-status`
(`dev-status.yml`) rewrites the tracking issue of CI on dev ([issues](issues.md#ci-on-dev-one-tracking-issue)).
The next merge cancels a push run that waits, so `dev-checks.yml` also runs the `checks` leg (`make preflight-checks`) once for every merge, in a group of its own that nothing cancels. `required` keeps its name and its rule: it recomputes the manifest at the checked-out revision from the event (`GITHUB_EVENT_NAME`, `GITHUB_REF_NAME`, `GITHUB_BASE_REF`), compares
it field by field (reasons, legs and unit scope included) and accepts a skipped job only when the manifest
deselected it: the three jobs skipped on a push to `dev`, and demanded (`success`) on the daily run, a run started by hand on `dev` or `main`, a push to `main` and a pull request into `main`. `AOE_TEST_ALL=1` forces the whole workspace in any leg, and an unreadable `AOE_UNIT_SCOPE` is an error.

`required` always runs: GitHub counts a skipped required check as passed. In a pull request it fails before its checkout
when a needed job failed or was cancelled; `ci-check` refuses both results as well. A new push cancels the run of the
previous one and starts only when that run's `required` has ended: 5.7 minutes after the push (median of 51,
2026-12-24), of which about 2.3 were its checkout and compile.

## Known limits

- The registry's suite globs still drive the edit, stop, commit and preflight cadences (`make ship`), which hold
  only the checks that compile nothing; only CI's job selection uses the crate graph. `make ci-explain` is the
  truth for CI.
- The mention rule reads source text, so a path built at run time from pieces is invisible to it; the daily full
  run runs the whole suite and catches that.
