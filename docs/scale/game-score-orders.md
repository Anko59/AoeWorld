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

A group moves the places of its soldiers a little when it takes another shape or finds a place taken.
A place within eight tiles of the last one is therefore the same march, unless that march is over and
the soldier has taken an order since (`GameWorld::last_order_tick`): then it is sent out again
([#2706](https://github.com/Anko59/AoeWorld/issues/2706)).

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

The median of seeds 1 to 8 on 2026-12-25 (one worker, the Anatolia map): the old share as `dev`
`969cc2ff4` counts it, the others as the branch of #2398 on that commit does. The games are the same:
every other number of every window is equal. So the difference is the way of counting only.

| scenario | window | old share | marches | short orders | chases | ended: marches / short / chases |
|---|---|---|---|---|---|---|
| natural | early | 94.0% | 88.2% | 97.5% | 33.5% | 292 / 821 / 19 |
| natural | middle | 92.1% | 89.4% | 95.4% | 48.6% | 1,402 / 2,687 / 116 |
| late | late | 80.6% | 81.1% | 92.8% | 38.8% | 5,602 / 1,232 / 294 |
| march | crossing | 81.4% | 97.1% | none | none | 798 / 0 / 0 |
| battle | fight | 40.4% | 9.3% | none | 41.7% | 1,592 / 0 / 19,696 |

In `march` one order moves 800 soldiers. The old count took their detours for orders of their own, so
the share said 81.4% where 97.1% of the soldiers reach their place.

In `battle` the old share was the chases'. Few marches arrive there because they meet the enemy: most
turn into a fight.

## A group sent again close by

Before [#2706](https://github.com/Anko59/AoeWorld/issues/2706) a soldier whose march was over was not
counted when its group was sent again to a place less than eight tiles from the last one. Seeds 1 to 8
on 2026-12-25 (`dev` `b60ff58e9`), counted both ways while the same games ran:

- **The share of marches arrived is the same** for every seed, in every window of the score's scenarios.
- In `late`, the short orders given go from 1,094 to 1,382 a seed to 2,613 to 3,293 (median 1,221 to
  2,914). They are soldiers who had arrived and are moved a little further. The share of short orders
  that arrive goes from 94.3% to 96.8% (median).
- Two marches more were counted in one seed of `late`, and one short order more in one seed of the
  `middle` of `natural`.
- Three times of `late` that count these orders too move by one tick, each on a single seed: the p95 of
  the order to first step (9 to 8, two seeds) and of the march to arrival (700 to 699, one seed).

## Soldiers who turn back

`turn_backs` counts soldiers who walk back over their own track on a march
([#1669](https://github.com/Anko59/AoeWorld/issues/1669)): within a minute a soldier comes again
within a tile of a point he had been four tiles or more away from. The way round a wood does not come
back over itself, so it does not count. An arrival ends the walk, and after a fight a new
track begins, so a new errand or a retreat is no turn back. One walk back counts once, however long
it is, and so does going on again over it. Ships and villagers are left out.

Each is counted where a person is looking (`watched`) or where nobody is, and by its cause:

- **`sent_back`**: until an order came on his way out he was sent on, and since then back. It counts
  however long he still walked on (`sent_back_late`: a tile or more), also by who gave it (a person,
  an AI, a General, others). An order that repeats where he was going sends nobody back;
- **`went_back_first`**: a new order led him on, and he walked back before he went there. It is also
  the way to a goal that can only be reached by going back, so it is an upper limit;
- **`without_order`**: no new order. His route or his place in the army led him back.
  `without_order_soon_after_one` are those within ten seconds of an order that led him on.

`marches` and `watched_marches` are the marches to take a share of. `watched_hard_marches` are those
seen on hard ground for three tiles or more: nature blocks at least five of the 25 tiles around.
