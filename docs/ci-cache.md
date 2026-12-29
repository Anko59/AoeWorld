# CI caches and their budget

Only push jobs on dev save Rust outputs. A PR can read the newest dev entry
for its job even after the manifest changes. The key contains the leg and
revision. Cargo decides which profiles, features and dependencies still match.
On a miss the job can start from the checks cache, or the end-to-end server
build for SDK bindings. The 10 GB cache also holds Docker layers and the
private league snapshots. Cache trim keeps one dev generation per Rust leg.

Dev discards old workspace builds before compiling. Each successful job
stores the Git index entries with its own Cargo records. On a PR the restore
step backdates only paths with identical mode and blob ID. Added and changed
files keep their checkout dates. Cargo checks dependencies and missing files.
The warm job builds the harness once in parallel with path selection.
Consumers verify its Git tree before installing the executable. They keep
their own fingerprints, libraries and test binaries.

## Measurements before splitting native tests

| PR run | Cache | Wall time | Native build | Native execution |
|---|---|---:|---:|---:|
| [#3132](https://github.com/Anko59/AoeWorld/actions/runs/52446273767) | miss | 20m29s | ~509s | 468s |
| [#3133](https://github.com/Anko59/AoeWorld/actions/runs/52449735578) | miss | 20m39s | 399s | 517s |
| [#3134](https://github.com/Anko59/AoeWorld/actions/runs/52453272745) | miss | 11m15s | 266s | 165s |
| [#3135](https://github.com/Anko59/AoeWorld/actions/runs/52460285342/attempts/1) | dev | 9m23s (failed) | 64s | 117s |

Native tests finished last on the three cold runs. The first build is estimated from
elapsed time minus test execution. #3134 selected only the harness. A change
to Cargo.toml twice invalidated the entire cache prefix. #3135 also selected
only the harness. Even with the checks cache the builder compiled 217 crates
in 125s. The browser games finished last, with builds of 72s and 117s in
parallel, then 150s of play including a screenshot timeout. For comparison,
[the preceding workflow](https://github.com/Anko59/AoeWorld/actions/runs/52442428556)
hit the dependencies cache, yet took 15m20s for six native crates, including
387s in tests. It used the previous profile and selector.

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
