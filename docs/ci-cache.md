# CI caches and their budget

Only dev pushes save Rust builds. PRs restore the newest dev entry for each job.
On a miss, unit groups fall back to harness tests, SDK bindings to e2e and other jobs to checks.
Dev discards old workspace builds and records the Git index alongside each job's Cargo files.
PRs backdate files with matching mode and blob ID. Cargo checks dependencies and missing files.
The warm job builds the harness once. Consumers verify its Git tree before installation.

[The first split build](https://github.com/Anko59/AoeWorld/actions/runs/52467357686) reached 9.95 GiB of 10 GiB.
Each dev push refreshes the builder, harness, simulation and browser caches.
Other jobs save missing profiles immediately. After a manifest, lock, Dockerfile
or toolchain change, the validation run number modulo three selects which
existing profiles to replace. PRs also advance the number, so a group can wait
several pushes. Cargo checks dependencies on every build.

| Remainder | Profiles | Replacement MiB on 29 December 2026 |
|---|---|---:|
| 0 | perf | 868 |
| 1 | unitsdk and unitrest | 836 |
| 2 | checks, e2e-dev and the Python SDK while present | 944 |

Cache trim keeps the newest entry for each active job. After the Python bindings
leave the tree it can retire the separate SDK profile after a day without a read.
Only dev pushes export Docker layers. Scheduled and manual runs reuse them.

## The missing draw on 29 December 2026

[The completed game](https://github.com/Anko59/AoeWorld/actions/runs/52415748233/job/162219152628)
saved the scenes at 03:20 UTC. [Fidelity](https://github.com/Anko59/AoeWorld/actions/runs/52467402257/job/162310650585)
read the same 71 MiB entry at 06:49. [Cache usage](https://github.com/Anko59/AoeWorld/actions/runs/52476914211)
reached 10,218 of 10,240 MiB at 07:55. [The same lookup](https://github.com/Anko59/AoeWorld/actions/runs/52492093640/job/162392526199)
missed at 09:34. Both the draw and its source game were gone from the listing.
The timing points to eviction. GitHub does not report the cause of an individual miss.

At 11:15 UTC, `gh cache list --limit 1000` showed 488 entries.

| Family | Entries | MiB |
|---|---:|---:|
| Rust builds, including two warm builds | 11 | 4,356 |
| Docker layers | 32 | 2,250 |
| Docker indexes | 438 | 2.8 |
| Benchmark stages and trial legs | 4 | 11 |
| GeoNames | 1 | 4.2 |
| Dev scores | 2 | 0.03 |

At those sizes a full refresh could add 3,927 MiB before trimming. With
existing profiles, the four frequent builds plus one group add at most
2,224 MiB per push. Overlapping builds and new profiles can still fill the
cache. [Fidelity can rebuild a lost draw](scale/fidelity.md#every-night)
from surviving private data or play again. In-run saves travel in encrypted two-day artifacts.
Each handoff uses a fresh random key in its own small `seal-` cache entry.
It is never reused across handoffs. Normal cache expiry applies to that entry.
As with the map itself, workflows able to restore the cache can read it.
This protects public downloads and grants no repository access.

## Timings

| PR run | Cache | Wall time | Native build | Native execution |
|---|---|---:|---:|---:|
| [#3132](https://github.com/Anko59/AoeWorld/actions/runs/52446273767) | miss | 20m29s | ~509s | 468s |
| [#3133](https://github.com/Anko59/AoeWorld/actions/runs/52449735578) | miss | 20m39s | 399s | 517s |
| [#3134](https://github.com/Anko59/AoeWorld/actions/runs/52453272745) | miss | 11m15s | 266s | 165s |
| [#3135](https://github.com/Anko59/AoeWorld/actions/runs/52460285342/attempts/1) | dev | 9m23s (failed) | 64s | 117s |
| [#3137](https://github.com/Anko59/AoeWorld/actions/runs/52465561191) | fallback | 12m55s | 314s | 259s |
| [#3138](https://github.com/Anko59/AoeWorld/actions/runs/52468797698) | dev | 10m19s | 240s | 166s |

Native tests finished last on the cold runs. #3132's build is estimated by
subtracting test execution. #3134 and #3135 selected only the harness.
On #3135 the builder compiled 217 crates in 125s and the browser games
finished last with a screenshot timeout. After splitting, the table gives
the longest native group's times. Both were simulation. The first run
used the old fallback. The second changed server and simulation code
and the builder compiled five crates in 63s. These are individual runs.

On [#3136](https://github.com/Anko59/AoeWorld/actions/runs/52476723216),
the browser took 8m37s of 10m48s. In sequence, web checks took 108s,
the two client suites 183s and rendering 192s, including builds.
On PRs the two packages now run separately from the same dev cache.
Dev runs all three suites together and refreshes the cache.
