# The General

The General is an original mounted army leader, trained at a completed Castle
in Castle Age for 800 food and 800 gold in 60 seconds, one population slot.
Its 350 HP, 22 melee attack, 5 melee armour, 6 pierce armour, 1.8-second attack
period and 1.40-tile/second speed make it a strong fighter. There is no
one-per-Castle restriction. Ordinary population, training and cancellation
rules apply. The Steward is the economy specialist.

## Command and production

Creation adopts up to 200 living owned land soldiers within 24 tiles, subject
to the ten squad offices, in entity order, excluding civilians, monks, ships
and other leaders. An existing
General's soldiers are never stolen. Later surveys only observe enemies;
ordinary General orders never recruit free or owner-commanded soldiers.
The limit includes prepaid reinforcements. Death releases command immediately;
sheltered/transported soldiers retain their slots but receive no field orders.

## The General's panel

Selecting one owned General shows a panel above the command bar with two modes;
a General starts in **Captain** mode. Captain shows what he manages: soldiers
by role, and the Marching or Fighting sub-mode he is currently in. **Trainer**
shows the five unit-mix sliders, the Train button and the queued recruit count.

## Orders

Selecting a General with its soldiers keeps their membership for move, attack,
and attack-move. An enemy click focuses the army on that target. Shift queues
ground orders on the army. The next leg starts after the commander and squads
finish the current one. Move and attack-move keep their individual behavior
through saves and restores. Selecting a soldier without its own General still
detaches it. A Vassal can call a General within 32 tiles of the Castle when the
General can reach the threat and has no active owner order.

## Engineers and rivers

An Engineer (Siege Workshop, Castle Age, 60 food and 40 gold, 25 seconds) is a
soldier without a weapon who builds. He builds and repairs all a villager may,
as fast as three villagers, and never gathers, farms or fights. Up to ten walk
with a General in a squad of their own behind the archers, on top of the ten
squads that fight. A General takes idle
Engineers within 24 tiles along at each march order; one his owner sent
somewhere stays there until he is ordered together with a General.

At the bank the General compares walks to the goal, including later crossings.
He chooses the shortest walk, breaking ties in favour of less new deck. If
the route exceeds 4,096 steps or 65,536 weighted probes, or reaches unexplored water,
he looks for a known crossing within 24 tiles of the frontier. Engineers lay
the first bridge for the ordinary 25 wood and 5 stone per tile. The ranks wait,
cross together and repeat the survey at the next river. If an optional bridge
cannot be built, they take the existing land route.
On connected land a new bridge must save more than five tiles of walking
plus one per paid deck tile, and the army must be able to afford it.
`GeneralStatus.crossing` and his panel say what happens or why it does not:

| State | Meaning |
| --- | --- |
| Laying | The Engineers are at work on the bridge he waits for |
| NoEngineer | No free Engineer in this army; the march ends at the bank |
| NoPlace | No known site near the bank; the march ends there |
| NoMaterials | He waits and looks again every three seconds |
| Enemies | Visible armed enemies, soldiers or towers, within eight tiles of either end; he waits too |

A new order or Stop ends the wait. Unless selected with the General, an Engineer at work on something else keeps
that job. `economy/general/crossing.rs` holds the rule,
and the counter `army_bridges` counts the bridges laid this way. An AI realm
whose army finds water in its way trains Engineers until it has two and sends
those it has to the bridge; without one it sends a villager, as before.
