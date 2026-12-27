# CI caches and their budget

The repository's Actions cache holds 10 GB; GitHub evicts the least recently used entry when it is
full. On 2026-11-26 it held 10.13 GB in 4,864 entries: Rust caches 7.64 GB (6 entries, three of them
older generations nobody read), Docker layers 2.41 GB, and 4,002 entries (87 MB) written by pull
request runs. The Actions cache is also where the nightly benchmark game keeps its stage lists and
the map of their place: an entry that is not read for days is the first to go when the cache is
full, so the Rust caches must stay far below the limit.

## What is cached

| cache | key | written by | read by |
|---|---|---|---|
| Rust build, one per leg: `checks`, `unit` (the two `static` legs), `browser`, `e2e`, `perf` (the `game-stage` jobs read it too) | `rust-shared-<leg>-<Cargo.toml>-<Cargo.lock, toolchain, tools Dockerfile>` | the job of the leg on a push to dev, when its key is new (`e2e`: shard 1 only) | the same job and the readers below. A new lock file falls back to the newest entry of the leg |
| Docker layers, one scope per Dockerfile | BuildKit `buildkit-blob-…`, `index-<scope>-…` | every job on a push to dev (`DOCKER_BUILD_CACHE_SAVE`) | every job |
| the nightly benchmark game's lists while it plays | `benchmark-chain-<run>-<leg>` | each leg of `benchmark-nightly.yml` | the next leg and the summary job ([stages](scale/benchmark-stages.md)) |
| the nightly benchmark game's stage lists and the map of their place | `benchmark-stages-<place>-<game key>-<stages>` | the summary job of `benchmark-nightly.yml`, when the game reached its last stage | the plan job, to skip a night; the `game-stage` jobs of `ci.yml`, newest entry first |

Sizes, compressed, measured with `gh cache list` on 2026-11-27 after the first dev push that saved the
legs and the first `cache-trim` run: `perf` 464 MiB, `e2e` 342, `browser` 279 (saved by the pruning
save), `unit` 1,182 and `checks` 987 (saved before the pruning, they shrink at their next save), Docker
layers about 2.4 GB, game map 66 MiB. The repository cache went from 10.13 GB to 4.6 GB.

## The rules that keep it small

- Only a push to dev writes a Rust or Docker cache; a pull request restores and never saves. The nightly benchmark game writes its own lists (table above).
- A Rust cache holds the dependencies and not the workspace crates: a checkout gives every source
  file a new modification time, so cargo rebuilds `aoe-*` whatever the cache holds
  (`rust-cache-save` deletes those artifacts and the test executables before saving).
- Legs that build the same thing share one cache: the four `e2e` shards restore `e2e`.
- After each validation run on dev, `cache-trim.yml` keeps the newest entry of each leg and deletes
  the older generations (`.github/actions/cache-trim`). It runs no pull request code; it is the only workflow with `actions: write`, and
  `ci.yml`, which runs pull request code, has none. It never lists `benchmark-…` entries or the Docker layers.
- A new leg needs a line in the table above and a measured size. The release builds in
  `game-stage` share `perf`. On a cache miss, only the dev push builds the release
  harness to populate that cache. The bundle check always builds the optimized client
  and measures it with the debug harness. The debug harness builds in `select`, `required`, `static (light)`,
  `fuzz-smoke` and the `game-score` join share `checks`. A push to dev runs the checks leg,
  so it never seeds a separate light cache.
- On 2026-12-15 the checks entry was 370 MB compressed. In ten matched validation runs,
  the first Cargo build in `static (checks)` compiled 11 workspace packages on a hit.
  Both `select` and `required` compiled 246 packages without it. Using the cached build time
  plus the 3–9 s restore for each would have saved a median 47.5 s across those two jobs.
  `required` still builds the checkout's harness and independently computes the selection.

## One harness build per run

`select` compiles the debug harness (about 100 s on a hosted runner) and every job that starts later in the
run needs the same program. The action `harness-share` uploads that build as an artifact of the run, kept one
day, and `rust-cache-restore` unpacks it in the jobs that follow, so cargo finds it up to date.

Cargo compares the date of each source file with its record of the build, and a checkout dates every file
now. So the archive names the Git tree it was built from; only when it is the tree of the job's own checkout
are the tracked files given an old date. Before that the job deletes any other workspace artifact.
The archive also holds blake3. Its build script names its C files in the order the disk lists them, and cargo
keeps that order in its record, so the record of another leg's cache would make every crate above it compile
again: the `browser` job lost 91 s that way (run 51722253244). It is dated like the oldest workspace crate, so that
it is not older than the libraries it is built on, which stay those of the leg's cache.
Cargo still decides: a dependency, a profile or a feature that differs is compiled as before. If the
artifact is missing (an old run started again) or is of another tree, the job compiles the harness itself.

`required` does not use it: it checks the selection with a harness it compiled. Nor does `game-stage`, which
runs a release build.

## What one pull request costs

[Run 51975205743](https://github.com/Anko59/AoeWorld/actions/runs/51975205743)
tested [#2892](https://github.com/Anko59/AoeWorld/pull/2892) at `483c0756a837`.
Every Rust dependency cache had an exact hit. Each new runner still compiled
the workspace. The run lasted 104m34s from creation of the selection job to
completion of the required check. The jobs immediately after selection waited
between 21m42s and 87m05s for runners.

The table adds job times from start to finish, excluding queueing. Memory
is the largest individual container peak from the job logs. Concurrent
containers and the runner itself can use more.

| Work on the same change | Measured runner time | Estimated runner time after | Measured peak GiB | Estimated peak GiB after |
|---|---:|---:|---:|---:|
| [Three benchmark stages](scale/benchmark-stages.md#pull-requests) | 52m06s | 42m58s | 4.00 on each of two runners | 4.00 on one |
| [35 Playwright specs](ci-selection.md#the-e2e-tiers) | 27m12s | 21m46s | 3.16 and 2.98 | 3.16 on one |
| Static checks and unit tests | 24m53s | 24m53s | 6.02 | 6.02 |
| Browser, performance and fuzz | 24m47s | 24m47s | 3.28 | 3.28 |
| Selection, score join and required check | 6m36s | 6m36s | 3.32 | 3.32 |
| **One pull request** | **135m34s** | **121m00s** | **6.02** | **6.02** |

- The benchmark jobs both compiled the branch and its merge base. Subtract
  the mean time of one such pair (8m32s and 9m44s). When a base reference
  is available only the branch build repeats. Phase profiles keep two jobs.
- The server and WebAssembly builds ran in parallel within each browser
  shard. Subtract the mean time from job start to completion of both
  builds (5m08s and 5m44s). Keep all test time. With idle runners the
  sequential tests and games can finish later.
- Two comparable changes that select exactly the same work would cost
  an estimated 271m08s separately before, or 121m in [one pull request](planning.md#ship)
  after. Different scope, a review fix or a rerun changes that comparison.

- The first run with one benchmark job ([run 52026506603](https://github.com/Anko59/AoeWorld/actions/runs/52026506603))
  made two release builds where two jobs make four. It still took 51m36s, within the
  48 to 54 minutes of two jobs that evening, since the games themselves ran
  longer on that machine. The lower total is still an estimate.

### Laptop

The last local ship of the same head reused a passing review. It took
1m59s, including 44s of gates and a 0.81s fixture report. Expect about
two minutes for another warm ship. The extra fixture preparation starts
the loader once more. No whole-ship peak was recorded.

| Local work | Measured time before | Estimate after | Memory before and after |
|---|---:|---:|---|
| Focused simulation test at `b9607f92e` | 9m06s | 6m14s if no target links the ordinary library | No matched peak |
| Cold judge before [fixture checks](https://github.com/Anko59/AoeWorld/issues/2949) | 50–167s for 12 builds | Same build, separately timed | About 2.5 GB per build, no reduction assumed |
| [Reviewer build left running](https://github.com/Anko59/AoeWorld/issues/2950) after one review | 4m14s | Docker cleanup time if successful | 4 GiB limit, actual peak unknown. No allocation after removal |

The focused estimate subtracts the 172s library compile and keeps the
274s test build. It gives no credit for fewer benchmark dependencies or
larger compiler cache entries. Those depend on the machine and cache state.
