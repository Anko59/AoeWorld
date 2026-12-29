# Scale measurements: 100 players, 100,000 units, 16,000-tile map

## Commands

The end-to-end proof with the real server, 99 Python AIs and the browser is
`make scale-match` ([match](match.md)).

- `make perf-scale` (default workload) or
  `PERF_SCALE_ARGS="--players 20 --ticks 200 --fog-off-ticks 0 --server-ticks 0 --out reports/scale/x.json" make perf-scale`;
  options: `--players --units-per-player --side-tiles --ticks --fog-off-ticks
  --orders-per-second --seed --fight-size --hash-every --server-ticks --subscribers
  --idle-world --out`.
- Idle server fan-out: `PERF_SCALE_ARGS="--idle-world --ticks 20 --fog-off-ticks 0 --server-ticks 40 --out reports/scale/perf-scale-idle-server.json" make perf-scale`.
