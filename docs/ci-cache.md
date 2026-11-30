# CI caches and their budget

The repository's Actions cache holds 10 GB; GitHub evicts the least recently used entry when it is
full. On 2026-11-26 it held 10.13 GB in 4,864 entries: Rust caches 7.64 GB (6 entries, three of them
older generations nobody read), Docker layers 2.41 GB, and 4,002 entries (87 MB) written by pull
request runs. The Actions cache is also where the owner's game map package lives
([`game-map.yml`](../.github/workflows/game-map.yml), 66 MiB, read twice a week): an entry that is
not read for days is the first to go when the cache is full, so the Rust caches must stay far
below the limit.

## What is cached

| cache | key | written by | read by |
|---|---|---|---|
| Rust build, one per leg: `checks`, `unit` (the two `static` legs), `browser`, `e2e`, `perf` (the `game-score` job reads it too) | `rust-shared-<leg>-<Cargo.toml>-<Cargo.lock, toolchain, tools Dockerfile>` | the job of the leg on a push to dev, when its key is new (`e2e`: shard 1 only) | the same job on every run; a new lock file falls back to the newest entry of the leg |
| Docker layers, one scope per Dockerfile | BuildKit `buildkit-blob-…`, `index-<scope>-…` | every job on a push to dev (`DOCKER_BUILD_CACHE_SAVE`) | every job |
| game map package | `game-map-<request>-<generator>` | `game-map.yml`, by hand, from a private draft release | the `game-score` job (`game-map-restore`) |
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
  `ci.yml`, which runs pull request code, has none. It never lists `game-map-…` or the Docker layers.
- A new leg needs a line in the table above and a measured size. The `game-score` job has none: it builds the
  harness in release as `perf-bundle` does, so it restores the `perf` leg and never saves.
- `select` and `required` restore no cache: measured 2026-11-30 with the `unit` leg (exact hit, 1.1 GB
  restored in 4 s), `make ci-select` took 96 s against 104 to 130 s on three runs without it. The
  dependencies were fresh; the 74 s that remain compile the workspace crates the harness uses,
  which no cache can hold (a checkout renews every modification time).
