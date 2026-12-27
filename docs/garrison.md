# Resource ground and garrisons

Placement and navigation both consult the live resource overlay. The immutable
generator still describes a tree, mine or bush after exhaustion; its object
list is not a placement veto. Partial depletion blocks ground until the last
resource is harvested. Prepared navigation keeps that same overlay contract.

## Shelter rules

Town Centers hold 15 occupants including villagers, managers, foot soldiers and the King.
Watch Towers hold 5. Castles hold 20 units of any current kind. Only completed,
owned buildings accept entry. Orders reserve capacity while units walk to the
building, and Stop or a replacement job cancels the reservation. Entry occurs
at the footprint or its adjacent ring, without teleporting approaching units.

Occupants leave the map, targeting, movement, wildlife and vision indexes.
They retain identity, population, hit points and attack cooldown. Town Center
entry deposits carried resources; other shelters retain the load with its unit. Town Centers and towers heal 1 HP every 10 seconds; Castles heal
1 HP every 5 seconds, capped at the unit's current maximum. Loom and
Man-at-Arms also upgrade units inside shelters.

Ungarrison all leaves the King in place. Use **Move King** or click his
portrait to choose another capital. A Palace has room for the King and
six permanent councillors. See [conquest](hierarchy/conquest.md).
Click an occupant icon to eject one mobile unit. Exits are deterministic
free tiles in four local rings. Blocked exits retain occupants. Destruction
opens the footprint and ejects occupants, stacking survivors there if every
other exit is occupied; rare wholly blocked terrain exits retain a
bounded pending release and retry once per second. Units and inventory are
never discarded for a blocked exit.

## Arrows and original data

The original unit records are Town Center 109/71, Watch Tower 79 and Castle 82.
The local numeric survey confirms the healing rates and Castle's 4x4 footprint,
4800 HP, 650 stone, 11 pierce attack and 8/11 armour. No source imagery is
embedded in code or committed.

Empty Town Centers fire zero arrows. An occupied Town Center fires its DAT
base of one plus one per occupant, capped at eleven. Castles fire five plus
one per occupant, capped at twenty-one. This deliberately replaces the old
summed-DPS rule for these two buildings to make sheltered armies visibly add
arrows (#745). The King adds no arrows. Infantry count.

Watch Towers retain one base arrow, plus summed villager/foot-archer DPS
divided by one tower arrow's DPS, floored and capped at five.
Villagers contribute 5 attack per 2 seconds, plus researched arrow equipment;
foot archers contribute their researched pierce damage divided by reload.

The VER 8.9 survey now exposes projectile counts, spawning area and accuracy
dispersion. Castle/TC launch positions span the DAT's half-tile square;
secondary aim points alternate across that same area for spread impacts.
This deterministic fan is a presentation/gameplay choice, not random accuracy
(their DAT dispersion is zero). Offsets are calculated once at launch; normal
projectile flight, hit-distance checks, armour and death handling still apply.
No extra targeting queries or per-tick fan calculations are added.
Entry/ejection cycles preserve the building's reload timer.

Units enter a building only after the Garrison button: click it, then the
building. A right-click on an own drop-off building unloads instead: every
selected villager whose load the building takes brings it there and is then
free, the others walk beside it, or repair it when it is damaged. The building
panel shows owner-visible occupants, their HP and ejection controls. The
current bounded protocol carries occupant records only in their building;
Rust and Python SDKs send the same Garrison/Ungarrison orders as the browser.

Castles require Castle Age. Defensive buildings automatically prefer units,
then armed buildings and other structures. Explicit in-range attack orders
override automatic selection without resetting the reload timer. Empty Town
Centers cannot shoot.

Back to Work releases villagers and reissues their former gather, farm,
hunt or construction order if the target still accepts it. A farmer without a
Steward whose farm another villager works by then takes the nearest free farm
within ten tiles, as at a [gather point](economy.md); with none they stay idle.
This is a choice of ours, not a rule of the original game. The Town Bell
sends nearby owned villagers within 25 tiles to the nearest eligible shelter
with space. Ringing again cancels pending bell orders and sends sheltered
villagers back to work. Soldiers and villagers sheltered independently keep
their orders.
