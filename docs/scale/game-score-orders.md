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

## The old share and the new one on the same games

The median of seeds 1 to 8 on 2026-12-25 (`25d222cd`, one worker, the Anatolia map). The old share is
every kind together, arrived over ended. The difference between the first two columns is the way of
counting: the games are the same.

| scenario | window | old share | marches | short orders | chases | ended: marches / short / chases |
|---|---|---|---|---|---|---|
| natural | early | 94.1% | 88.0% | 97.5% | 33.5% | 293 / 821 / 19 |
| natural | middle | 92.1% | 90.1% | 95.3% | 49.0% | 1,430 / 2,692 / 124 |
| late | late | 80.3% | 80.8% | 92.2% | 32.7% | 2,616 / 1,239 / 337 |
| march | crossing | 81.4% | 82.5% | 80.1% | none | 877 / 590 / 0 |
| battle | fight | 41.2% | 14.3% | 25.6% | 42.8% | 1,024 / 79 / 18,851 |

In `battle` the old share was the chases'. Few marches arrive there because they meet the enemy: most
turn into a fight.
