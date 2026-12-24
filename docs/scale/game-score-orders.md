# Marches, short orders and chases

The [game score](game-score.md) says how well units get where they are sent. Its observer watches
every unit's `movement_order` after every tick. A unit within two tiles of the goal has arrived. An order is one of three kinds, as it looked when it began:

- a **chase**, when its unit had a target to attack;
- a **short order**, when it began within eight tiles of its goal;
- a **march**, everything else.

Only marches count in the share arrived and in the march to arrival. A chase ends where the weapon
reaches, often more than two tiles from the target, so it looked like an order given up. A short
order nearly always arrives, so the share fell whenever the game gave fewer of them, though no unit
moved worse ([#2398](https://github.com/Anko59/AoeWorld/issues/2398)).

An order that did not arrive was replaced by another one, turned into a fight, stopped short, or
was lost with its unit (dead, or inside something). Only `stopped` is a failure of movement.
For a chase, `into_fight` means that it came within reach of its target more than two tiles short of
the goal. A chase that ended closer counts as `arrived`.

The share is a new number, `arrival.marches_arrived_permille`: it must not be compared with
`arrival.arrived_permille` of a report made before it.

## Its usual spread is not measured yet

The eight seeds behind `scenarios/spread.json` were played on 2026-11-27, with the counter that mixed
the three kinds. The entries of the share and of the march to arrival still hold those values, as a
provisional tolerance for `natural`, `late`, `march` and `battle`; their medians are not those of
marches. The stages of a pull request use the spread that the night measures. Measure the four
scenarios again with `make game-score-spread`.
