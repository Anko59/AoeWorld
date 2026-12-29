# Scale scoreboard (issue #865, Q1)

One frozen workload judges every scale change: the owner's Anatolia save
`1794783742-anatolia` (tick 185,423, 45,447 units, 34,575 buildings, 99 AI
seats, map `61633e71…`), from the 11-15 owner game. Saves, packages, command
streams and reports stay under `.cache/`, never Git. A later save of the same
game at about 62k units (`1794866709-anatolia-2`) is kept for higher rungs.

## Inputs

- Copy the save and its card from the private benchmark archive
  into `.cache/scoreboard/packages/saves/` (real copies; never edit the
  originals). Hard links are fine for the package's `pages/` and
  `navigation/`.
- Asset pack `8f7abe8c…` and its sibling packs, hard-linked under
  `local-assets/packs/`.
- Command stream `.cache/scoreboard/commands-750.jsonl`: 750 ticks
  (185,423–186,172), 12,103 commands, recorded live on `5c34c215a` with
  `--record-commands`. SHA-256 of the save:
  `63b45874ed0cd4f39a2fed5337599bd273233d9e1ae1621b3ded64cad8796dc2`.

```sh
make scale-match SCALE_MATCH_ARGS='--save .cache/scoreboard/packages/saves/1794783742-anatolia.save --package-directory .cache/scoreboard/packages --asset-pack local-assets/packs/8f7abe8c330d7fd710daa076c8ef07de65f8973feed59b99f4d01f9cbc9c4530 --minutes 5 --port 9388 --label q1 --no-summary --out .cache/scoreboard/runs/live.json'
make save-replay AOE_SAVE_REPLAY_ARGS='--save .cache/scoreboard/packages/saves/1794783742-anatolia.save --package-directory .cache/scoreboard/packages --recording .cache/scoreboard/commands-750.jsonl --runs 1 --workers 1 --out .cache/scoreboard/runs/replay-w1.json'
```

Run the replay a second time with `--workers 6` for main-thread instructions.
A behaviour change shifts entity ids and invalidates the stream; record a new
one on the base revision before comparing, and say so.
