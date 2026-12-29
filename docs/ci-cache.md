# CI caches and their budget

Only dev pushes save Rust builds. PRs restore the newest dev entry for each job.
On a miss, unit groups fall back to harness tests, SDK bindings to e2e and other jobs to checks.
Dev discards old workspace builds and records the Git index alongside each job's Cargo files.
PRs backdate files with matching mode and blob ID. Cargo checks dependencies and missing files.
The warm job builds the harness once. Consumers verify its Git tree before installation.

[The first split build](https://github.com/Anko59/AoeWorld/actions/runs/52467357686) reached 9.95 GiB of 10 GiB.
Each dev push refreshes the builder, harness, simulation and browser caches.
Other jobs refresh on a miss or on manifest, lock, Dockerfile or toolchain changes.
Cache trim keeps the newest entry for each active job.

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
