# ai-games starts from a real game (#2379)

`make ai-games` can start from a real game instead of a fresh map ([plan #2316](ai-sdk.md), task 7).

- `--save <id>.save --start-packages <packages>` reads a save as a stage list with the ordinary
  loader (current save format only). The save's BLAKE3 is the `source_hash` of the record.
- `--stage-list <stage>.json --start-packages <packages>` reads a stage stored by
  `make benchmark-stage-from-save` or the nightly game. The file's BLAKE3 is the `source_hash`.
- Alone, either plays the whole stage (`HeadlessMatch::from_stage`): the nightly late stage has
  99 seats. With `--challenge battle|river|economy` it plays a rectangle cut from the list.

Seats are the players that own a unit. `--candidates` entries go to every other seat in turn,
starting with seat 0 (seat 1 in the second game of `--rotate`); the other seats play the reference
AI. Seats and units are laid in the order of the seed, as in every stage game.

## The challenges

The rule sees a stage list (owners, kinds, positions, finished buildings), never orders or hit
points. Windows are 96 tiles square on a grid of 24 tiles, scanned row by row; a tie keeps the
first. Army is every unit that eats upkeep (soldiers, ships, Scouts, Monks, Generals). The rule
is `crates/server/src/gameplay_match/headless/challenge.rs`.

| Challenge | Rectangle |
| --- | --- |
| `battle` | the window with the most army outside the strongest army present, two players holding at least 3 army units each |
| `river` | the same score among windows with at least 24 river tiles and an army unit of two players each (the list cannot tell the banks apart) |
| `economy` | 64 tiles square around the Town Center whose owner has the most Villagers in it |

The cut keeps the units standing in the rectangle, the finished buildings wholly in it and the
players that own a unit there, in the tiles of a map cut at the rectangle (`start_on_region`'s
playfield). A save is read at the tick it holds; choose the tick by choosing the save.

## The record

Each JSONL line gets a `start` object: `kind` (`saved_cut` or `stage`), `name`, `source_hash`,
`map_hash`, `tick` (of the list), `challenge` and `rectangle` (half-open source tiles) for a cut,
`seat_players` (the list's player of each slot) and `candidate_seats`. Two runs with the same
candidates, seed and start give the same line.

Limits: a unit or building that finds no room is skipped, so a cut can start with fewer units
than the save held; the AIs start again from what they own, not from what they were doing.
