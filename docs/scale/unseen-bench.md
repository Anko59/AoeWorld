# Fights nobody watches: plug in a model

A model is any program. It is run once as `model <starts> <predictions>`.
For every `<starts>/<fight>.json` it writes `<predictions>/<fight>.json`:

```json
{"sides": [{"lost": {"foot": 12, "horse": 3}, "buildings_lost": {"House": 1},
            "curve": [0, 4, 15], "holds": 40},
           {"lost": {}, "buildings_lost": {}, "curve": [0], "holds": 0}],
 "seconds": 140, "winner": 0}
```

A start holds `kind` (battle or assault), the place, `units` with their side (null: bystander),
arm, position, health, target, attack, armour, weapon time, speed and range, `structures`,
the `heights` of every tile, and the time limits. Arms are foot, archers, horse, siege, others,
villagers. `curve` counts units lost so far every 10 seconds. `holds` counts living units in the
middle half of the place at the end. `winner` is the side with more than a quarter left when the
other has not, else -1.

```bash
aoe-harness unseen-grade --fights open -- ./model
```

It prints, per kind of fight, the error against the watched plays, the same for one watched play
against the others (chance), the ratio, and the processor time.
Without `-- ./model` it grades the recorded unwatched plays: today's rules, or those of the
branch that recorded them. Each fight folder also has the plays second by second (`*.jsonl`).

## Record fights

A fight ends when one side has nobody left, or when nothing has fallen for two minutes.
Buildings that attackers would raze after the last defender died are therefore not counted.

Start the nightly workflow by hand with `scene_chain` (a completed public game) and
`record_fights`. It cuts up to 40 big mixed battles and 40 attacks on towns, plays each four
times watched and twice unwatched, prints today's grade and keeps everything in the
`unseen-fights` artifact for 14 days, with the program that grades. Fights on a third of the
ground lie in `kept`: do not show those to authors of a model.
