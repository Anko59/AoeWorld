# Village economy

Open the [village controls](village-interface.md) to train villagers, build
drop-off sites and set orders. Keep the Town Center queue clear before
advancing. Build two different qualifying building types for each age.

- [Feudal](economy/feudal.md) unlocks the Market and Blacksmith.
- [Castle](economy/castle.md) lets you train a [Steward](economy/steward.md)
  to run a town and a [General](gameplay/general.md) to lead soldiers.
- [Imperial](economy/imperial.md) opens the last upgrades.
- On a river, try [bank fishing](fishing.md) or build a [Dock](navy.md).

## Military food upkeep

Check the food bill per minute in the HUD before expanding your army.
A shortage stops new military training and halves attack cooldown progress.
Prepaid queues continue. Restore deliveries before ordering reinforcements.

## Wood upkeep of buildings

Budget wood for buildings over an hour old. Keep extra wood for repairs,
farms and replacement drop-off sites.

## Roads

Drag a line of up to 64 explored, clear tiles. Shift appends construction.
A finished road speeds up land units on it, including enemy troops.
Use the F6 Roads & bridges layer to inspect crossings.

## Production queue

Clear a blocked training queue by adding housing or freeing an exit tile.
Cancel an entry to refund its original cost. Use the entry ID from the
building's production queue. In Python, call
`client.cancel_production(building, entry_id)` for one entry or pass
`batch=True` to remove up to five matching waiting units.

## Defensive Vassal

Garrison a Vassal in an owned Castle to build defences and roads. Leave
some soldiers idle if you want the Vassal to recruit them. A General's
soldiers and manually commanded units keep their orders.
