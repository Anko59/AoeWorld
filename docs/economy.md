# Village economy

Open the [village controls](village-interface.md) to train villagers, build
drop-off sites and set orders. Keep the Town Center queue clear before
advancing. Build two different qualifying building types for each age.

- [Feudal](economy/feudal.md) unlocks the Market and Blacksmith.
- [Castle](economy/castle.md) lets you train a [Steward](economy/steward.md)
  to run a town and a [Captain](gameplay/captain.md) to lead soldiers.
- [Imperial](economy/imperial.md) opens the last upgrades.
- On a river, try [bank fishing](fishing.md) or build a [Dock](navy.md).

## Military food upkeep

Check the food bill per minute in the HUD before expanding your army.
With the store empty, new military training stops. Once as much food as one
minute of the bill has gone unpaid, soldiers start to desert, the newest first:
what is owed adds up until it covers the newest, however much he costs, and
nobody older goes in his place. Soldiers outside walls go first, and those
sheltered in the realm's own buildings are turned out after them. The gap between bill and income roughly halves
every 80 seconds. A store that
again holds ten minutes of the bill clears the hunger and restarts the grace period.
The hunger alert appears at most once in ten minutes, even after a refill.
Food paid while three minutes of the bill stay in store makes up for as much
that went unpaid. Food eaten as it arrives makes up for an eighth, so an army
fed nine meals in ten keeps its soldiers and one fed by half shrinks. Deserters walk away from
the Town Centers, accept no order and vanish out of everybody's sight, or after
a minute. Villagers, the King, managers, Captains, Generals, Monks, Spies, Engineers,
ships, siege engines and trade carts stay.
Soldiers in an ally's building or aboard a ship do not desert while there.
Those who stay suffer nothing when unfed. Deserters block nobody, walk through
every gate, and a computer player is not told of its own. A click shows one as
Deserting; box selection and control groups leave him out.

## Large food stores and late farms

Food above ten minutes of the army's bill, and above 20,000, spoils by 5% a
game minute. Farms grow 0.40 food a second in the Dark and Feudal Ages, 0.34
in the Castle Age and 0.28 in the Imperial Age, before civilisation bonuses.

## Wood upkeep of buildings

Budget wood for buildings over an hour old. Keep extra wood for repairs,
farms and replacement drop-off sites.

## Roads and bridges

Drag a line of up to 64 explored, clear tiles. Shift appends construction.
A finished road speeds up land units on it, including enemy troops.

Drag between two explored banks to build a bridge. With an Engineer in
the founding crew, the bridge is wooden. Villagers alone and orders placed
without builders start stone bridges. Changing builders and repairing a
bridge preserve the material. Both cost 25 wood and 5 stone per water tile
and have 1,200 HP. Use the F6 Roads & bridges layer to inspect crossings.

## Technology prices

A technology costs the source's price in the Dark and Feudal Ages, four times
it in the Castle Age and twelve times it in the Imperial Age, whatever the size
of the realm. Age advances, Spies and research times are unchanged. The one
rule is `TechRules::priced`, which every row of the `Catalogue` passes. A
civilisation's discounts and the neighbour discount then apply to that price.
The score still counts the source's price. A civilisation's technology whose
effects the game does not apply is not offered.

## Production queue

Clear a blocked training queue by adding housing or freeing an exit tile.
Cancel an entry to refund its original cost. In Rust, send `Order::CancelProduction`
with the building ID and the entry ID from its production queue. Set `batch` to
`false` for one entry or `true` for up to five matching waiting units.

## Defensive Vassal

Garrison a Vassal in your Castle to build defences and roads. Set a
training building's gather point directly on that Castle to give him up
to 20 guards per Vassal. A flag on nearby ground keeps the soldiers under your
command. To take a guard back, give him a direct order. A Captain's
paid reinforcements still join their company.

Keep a Stable without a gather point if you want your Ranger to train
scouts there. Once set, a flag can be moved but cannot be cleared.
The Ranger leaves that Stable’s scouts to you.

## Wildlife

[Regional wildlife](assets/wildlife.md) varies with the habitat of each herd.
Lead owned livestock with a move order. Villagers use bows to hunt game.
A hunter goes on by itself to other game, but takes on boars, elephants and
other beasts that fight back only when told to or when already hunting their kind.
The arrow deals damage on impact. Defensive quarry fights back.
