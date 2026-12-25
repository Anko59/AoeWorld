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
| Rust build, one per leg: `checks`, `unit` (the two `static` legs), `browser`, `e2e` (`e2e-build` reads it too), `perf` (the `game-stage` jobs read it too) | `rust-shared-<leg>-<Cargo.toml>-<Cargo.lock, toolchain, tools Dockerfile>` | the job of the leg on a push to dev, when its key is new (`e2e`: shard 1 only) | the same job and the readers below. A new lock file falls back to the newest entry of the leg |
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
  `game-stage` share `perf`. The debug harness builds in `select`, `required`, `static (light)`,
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

## One client and server build per run

Each browser shard needs the release server and the browser client, and compiling them took 4.4 minutes in each
of them (median of 75 shards, 2026-12-25). `e2e-build` compiles both once, with `make e2e-build`, and the action
`browser-share` hands them to the shards the way `harness-share` does for the harness: cargo's own records, the
Git tree they are of, one artifact kept one day. The shards run the same `make test-e2e` as before, and cargo finds
both programs up to date. Both jobs restore the same leg, so the dependencies are the same files.
When the artifact is missing, does not unpack or is of another tree, the shard compiles both itself. When
`e2e-build` fails, `e2e` is skipped and `required` refuses a skipped job that was selected.
