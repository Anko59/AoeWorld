# Marches, short orders and chases

The [game score](game-score.md) says how well units get where they are sent. Its observer watches
every unit after every tick. A unit within two tiles of its goal has arrived.

The goal of a lone unit is that of its `movement_order`. In a group only the carrier has the order of
the player. A soldier that is blocked gets an order from the engine for a detour, and loses it when
it rejoins the others. So the goal of a soldier in a group is its own place in it
(`formation_destination_slot`): one march per soldier, from setting off to arriving, whatever detours
it takes. Its group keeps that place after the march, so what ends the march of a soldier short of its
place is a minute (600 ticks) within two tiles of one spot:

- if the engine still has it try, it has **stopped**;
- if the engine left it alone all that time, it is **parked**. The engine sets the last soldiers of a
  group down where they stand when the head of the group has arrived and nobody watches. That is a
  choice of the engine, so parked soldiers are shown apart and are not in the share arrived.

A villager of an AI that nobody watches takes no steps on a commute: it waits at its starting place,
then stands at its goal. It is never in a group, so no wait ends its march. It arrives when it lands.
A soldier that gets stuck in the last minute of a window is in neither count.

An order is one of three kinds, as it looked when it began:

- a **chase**, when its unit had a target to attack;
- a **short order**, when it began within eight tiles of its goal;
- a **march**, everything else.

Only marches count in the share arrived and in the march to arrival. A chase ends where the weapon
reaches, often more than two tiles from the target, so it looked like an order given up. A short
order nearly always arrives, so the share fell whenever the game gave fewer of them, though no unit
moved worse ([#2398](https://github.com/Anko59/AoeWorld/issues/2398)).

An order that did not arrive was replaced by another one, turned into a fight, stopped short, was
parked, or was lost with its unit (dead, or inside something). Only `stopped` is a failure of movement.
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
