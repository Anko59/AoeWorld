# Measuring a change: `make measure ISSUE=N`

One command answers "did this change make the owner's game cheaper, and did it
still play the same?", and records the answer on the issue.

```sh
make measure ISSUE=1797 AOE_MEASURE_INPUTS=/absolute/path/to/scale-inputs
```

It needs a clean checkout (it measures the head commit) and runs, one after the
other, through the long-job slot (it waits while another long job holds it):

1. `make save-replay` at the merge base with `origin/dev`, one worker, in a
   detached worktree at `.cache/measure/base`;
2. the same at the head, one worker;
3. the head again at six workers, for the determinism check.

It prints and posts on issue N one table: instructions per tick (median and
mean), the movement and combat phases, the guards (hits, kills, units
arrived), every `counters.<name>` the issue body names (engine counters,
[recipe](benchmark-rows.md)), and the final hashes. The head's hash at one and
six workers must match; the base's may differ. Counter rows need a replay that
reports `counters` (#1811); otherwise the table says so. A host without PMU
access gets a warning, not instruction rows that look measured (behaviour may change, the PR
says why). The table is also kept in `.cache/measure/N.md`.

## Inputs

The save, its package and the recording stay outside Git. `AOE_MEASURE_INPUTS`
is their absolute directory; it is mounted read-only into the replay container,
so nothing is copied into worktrees (a merge base older than `make measure`,
whose Makefile has no such mount, gets hard links in its `.cache/measure/inputs`). The directory holds `measure.json`, with
paths relative to it:

```json
{"save": "pkg-asia54/saves/<id>-asia14.save", "package": "pkg-asia54", "recording": "asia14-300.jsonl"}
```

Limits: one machine, one recording, hardware instruction counts at one worker
(above one worker only the hash is compared). Not live-match or
dedicated-hardware qualification.
