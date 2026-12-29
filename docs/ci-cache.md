# CI caches and their budget

The repository's Actions cache holds 10 GB; GitHub evicts the least recently used entry when it is
full. On 2026-11-26 it held 10.13 GB in 4,864 entries: Rust caches 7.64 GB (6 entries, three of them
older generations nobody read), Docker layers 2.41 GB, and 4,002 entries (87 MB) written by pull
request runs. The Actions cache is also where the nightly benchmark game keeps its stage lists and
the map of their place: an entry that is not read for days is the first to go when the cache is
full, so the Rust caches must stay far below the limit.

## What is cached

Validation drops dev debug info. The test profile already does so. Both disable
incremental compilation. The pinned toolchain supplies the default linker.
Each leg restores dependencies from dev, keyed by leg, profile manifest, lock file,
toolchain and Dockerfile. Dev builds the harness and test profiles from clean
workspace outputs. The lint job removes all workspace outputs, including Clippy
fingerprints, before adding the builder's archive to the checks cache. The unit
cache holds the test binaries and their own profile.

The warm job and unit leg on PRs compare the cached Git index entries with the
checkout. Only files with matching paths, modes and object IDs receive an old
timestamp. Cargo checks the changed sources. The warm job shares its build,
including the current tree ID, with consumers in the same run.

Lint and unit take only the verified executable. Lint keeps all checkout dates
fresh. Browser and performance jobs remove workspace outputs, unpack the shared
build, verify the tree ID and date the checkout to reuse the libraries. A missing
artifact falls back to Cargo. The game stage uses the release profile separately.
Pull requests never save caches. The cache trim workflow keeps the latest dev
generation per leg and leaves game inputs alone.

## What one pull request costs

Before the change, [run 52374228140](https://github.com/Anko59/AoeWorld/actions/runs/52374228140)
spent 15 seconds restoring caches for checks. Image preparation and startup took
about a minute, the optimized web build 117 seconds and two lint builds 133 and
22 seconds. The unit leg restored in 10 seconds, reached the shared harness in
another 35, then spent about 321 building tests and 211 running them.
[Dev run 52404745054](https://github.com/Anko59/AoeWorld/actions/runs/52404745054)
compiled the selector in 122 seconds and the aggregate in 88. Its first e2e shard
built WASM in 155 seconds and the server in 229, partly overlapping. The browser
job spent 78 seconds on tooling, then 31 building its harness and at least 140
building release tests. These logs combine compilation and linking. They do
not isolate linker time. Runner queues are additional.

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
