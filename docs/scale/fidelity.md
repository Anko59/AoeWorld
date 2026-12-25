# What simplified play costs

Where nobody looks, the game plays towns, marches and battles with simpler rules
([game score](game-score.md) measures how fast, this page how truly).
`make fidelity` cuts moments out of real games, plays each watched, every unit in full, and unwatched,
and says what differs ([#2578](https://github.com/Anko59/AoeWorld/issues/2578)).

```bash
make fidelity FIDELITY_ARGS="--save path/to/<id>.save --package-directory path/to/map-packages --list"
make fidelity FIDELITY_ARGS="--stage .cache/benchmark/reference/stages/late.json --package-directory .cache/benchmark/reference/map --scenario f1"
```

| Id | Moment looked for | Judged by |
|---|---|---|
| `e1` | a town of 10 to 60 villagers with a Steward and no enemy in sight, played for 30 minutes | food and wood a villager brings home a minute, villagers at the end |
| `m1-100`, `m1-500`, `m1-2000` | about so many men of one realm that stand together with the same goal 90 to 320 tiles away, and hardly an enemy between | when half and 95 of 100 have arrived, how many never do |
| `f1-200`, `f1-1000` | two armies that fight each other in the same square, 60 to 450 or 450 to 5,000 men in the smaller one | who wins, the share of men each loses, how long men fall |

## Where the moments come from

- `--save`: a saved game (current save format; `save-upgrade` converts an older one), read from the
  file without loading the whole world. A person's save stays on the machine: the file for the site
  gets figures only, never where anybody stood.
- `--stage`: a stage list of the [nightly benchmark game](benchmark-stages.md). A list has no orders,
  so the computer players play it on for `--minutes` first.

A search goes over everybody in the game and takes the marches nearest to the size asked for and the
battles where most men strike, no two on the same ground and none where a person owns anything. The place is cut out with everybody in it: their
orders, wounds, armies, managers, buildings, animals and felled trees (`WorldSnapshot::cut`). The map,
the realms' techs and their stores stay whole.

## How it is measured

- **Watched** means a person who owns nothing looks at the whole map with single units drawn;
  **unwatched** means the same person looks at nothing. Everything else is the same start.
- Each moment is played `--nudges` times both ways. The first time it is exactly as it was, then
  everybody stands up to an eighth of a tile elsewhere: the engine repeats a start to the last number, so
  this is what makes chance visible.
- **Gap**: the unwatched mean against the watched mean.
- **Spread**: the standard deviation between watched runs of the *same* moment. Two moments differ for good
  reasons, so that difference is not counted as chance.
- **More than chance**: the gap is over two standard errors of the difference of the two means. With one run a
  moment nothing can be said, so nothing is.
- **Price**: instructions per unit and tick of the ticks alone. Each run is played on one thread with a map
  of its own, whose counter sees all the work; `--jobs` only sets how many runs go side by side. Without a
  hardware counter the table shows the time of a core instead.

It writes `fidelity.json` (what the site shows, [the site](../site.md)), `table.md`, which names the game, the
minute and the place of every moment, and `runs.json` (every run by itself, to fit a formula on) to
`.cache/fidelity`.

## Every night

The `fidelity` job of [`nightly.yml`](../../.github/workflows/nightly.yml) takes its moments on `dev` from two
games in turn: the frozen late stage of England, the same every night, and the newest nightly game, another
map each time. It leaves `fidelity.json` as the artifact `fidelity`, which the site reads. GitHub's
machines give no instruction counter, so the price in instructions is measured on our own machine only.

## Limits

- No computer player thinks while a moment is played, so both ways follow the same orders; Generals and Stewards
  go on leading. A town is therefore led by its Steward alone.
- The minutes before a stage list's moments are cut are played by the engine of that night, so even the frozen
  game's moments may shift when the rules change.
- Nothing here is a limit yet: the table reports.
