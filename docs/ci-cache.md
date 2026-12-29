# CI caches and their budget

Only dev pushes save Rust builds. A PR can read the newest dev entry for
its job even after the manifest changes. On a miss, unit groups can use
the harness test cache, SDK bindings can use the end-to-end build and
other jobs can use the checks cache.

During [the first split build](https://github.com/Anko59/AoeWorld/actions/runs/52467357686)
the repository reached 9.95 GiB of its 10 GiB budget. Refresh the builder,
harness tests, simulation tests and browser tests on every dev push.
Other jobs refresh on a miss or when manifests, locks, Dockerfiles or the
toolchain change. Cache trim keeps the latest generation of each active leg.

Dev discards old workspace builds before compiling. Each cache holds
the Git index entries and Cargo records of the same job. A PR backdates
only files with identical mode and blob ID. Cargo checks dependencies and
missing files. The warm job builds the harness once alongside path selection.
Consumers verify its Git tree before installing the executable.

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
