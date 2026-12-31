# Conquest

A capital is where the King sits. A domain is the territory that goes with a
Town Center or Castle. A province is the Governor's administrative area.
A single province can hold several independent domains. See [kingdom management](spec.md).

## Under siege

Select the capital to see **King seated**. **Move King** sends him outside.
Select him and choose **Seat King**, then right-click another owned Town
Center, Castle or Palace. He must reach it and enter. The countdown runs in
game seconds from departure, including time on a ship. At zero, enemy soldiers
can occupy even a managed seat at half health. Seating the King restores the defence
immediately. The Palace can house the King but has no
domain of its own. A King inside a Palace dies when it is razed.

Hits only damage a Town Center or Castle. At zero health it is destroyed.
Razing the capital around the King, or a realm's last seat, gives the victor
the whole kingdom.

Soldiers take a seat by standing within 10 tiles of it for 20 seconds with no
defender and no rival attacker there. Villagers, managers, Kings, ships and
unarmed units do not count. The count drains by one each second it cannot go
on. The seat must be at half health or less. With a King or manager inside it
must be at a quarter or less, unless the King is in exile. A seat above half
health is never taken. The building keeps its health.

Below a quarter health armies hold their fire and occupy. After 30 seconds in
which nobody can occupy, they shoot again. **Raze** orders your army to destroy
the seat instead. A ruin below a quarter with no manager, defender or repair
burns down in about three minutes. A realm's last seat never burns.

A flag marks a captured seat on the map. A crown marks the fall of a kingdom.
Select the report to go there. The diplomacy log keeps the two realms' recent
outcomes. The defeated player may still send match chat.

## The border

Recompute ownership at the transfer, using the losing realm's seats before
any owner changes. Walks start at the actual exits. They cost five per
cardinal step and seven per diagonal. Walls, usable gates, terrain and bridges
matter. Fog, province boundaries and the presence of a manager do not.
Within office reach the comparison uses exact tile costs. Beyond it,
buildings and workers share a graph of connected regions in 32 × 32
chunks. Each seat starts at its exits, paying the distance from the
seat through the exit to the chunk centre. Crossing to another chunk costs
the distance between centres. A directed link within a chunk costs one.
This approximates distant borders while preserving which seats can reach
a site. Unobstructed uniform maps use the exact straight walk.
A wall or shore uses an accessible approach. Ground with no route to any
seat remains with the old realm. An embarked worker travels with the ship.
A King in a Palace never changes sides with a nearby town.

A seat changes hands after the attacks of a tick finish. The side with the most
soldiers beside it takes it. Captures give no razing reward. A kingdom can pass twice in that
tick. If both Kings die, neither realm can win. Death by accident or
wildlife ends the reign without crediting a player.

## Player and administrator views

Rust bots use `World::king()`, `World::domain_seats()` and `World::conquests()`.
The same diplomacy frame feeds guest AIs. A seated King is off the map,
just like any other occupant. A bot can name him without finding a map unit.

The headless event stream uses `seat_captured`,
`manager_killed`, `king_killed` and `kingdom_taken`. The two players see the
subject, reported place and outcome. The administrative history also records
the attacker. On `GET /admin/match`, the four kinds are `seat`, `manager`,
`king` and `kingdom`. The losing realm is `id`, the winning realm is `by`.
Player and admin event clocks use 20 reference ticks per second. The
headless TSV converts events to its own game ticks. History survives saves.

## Estimated work

These are estimates from the implementation. Each seated King uses one
ordinary garrison healing timer. In 100 starting towns at 10 Hz the timers
average one visit per tick before Herbal Medicine, with 100 visits together
if their clocks coincide. A King alone does not start a tower target search.

| Rule | Work on an ordinary tick | Additional work when triggered |
| --- | --- | --- |
| Capital and exile | No additional scan or exile timer | One ordered lookup per queried player or seat hit, one clock comparison |
| Delete protection | None | One local unit query per manager or seat, with squared distance to its footprint. A last-seat check visits owned seats |
| Capture threshold | None away from combat | Compare integer quarter HP and inspect at most 20 occupants. Pending claims are checked in hit order |
| Domain transfer | None | Visit the former owner's workers and buildings. Check short walks against nearby seats. Resolve distant claims by region, sharing terrain between captures. See `counters.capture_ground_tiles` alongside `counters.domains_captured` |
| Kingdom transfer | None | Visit the defeated realm's units, buildings and outstanding shots. Reassign soldiers in place and cancel orders. Equal raw sight passes once per visible tile. Changed radii and shared AI reports use ordinary sight updates |
| Reports | No new report | Append one outcome, two log entries and the relevant alerts. Admin history is read on demand |

A transfer only needs to know which sites go with the selected seats.
A clear shortest path can settle that question without filling a walking
field. If only seats that stay behind are in reach, a site can change hands
only if it would transfer under the distant rule. In that case the game
checks for a short walk before giving it away.

Nearby destinations on the regional graph can find their winner by tracing
incoming edges. Unresolved destinations share forward searches in groups of
neighbouring chunks. Each handover uses the current seats and workers.
The game reuses walking fields only on matching terrain, and refreshes
affected region labels when walls, bridge decks or gate access change.
The ground counter counts tiles labelled during the transfer, so a second
capture on unchanged ground may add no tiles.

`make conquest-bench` runs one synthetic release-mode kill on flat ground
with fog and 100,000 independently tracked militia. It prints the handover
and whole tick, including the cost of returning the changed units, in microseconds against the 100,000 µs budget at 10 Hz.
It checks both armies' sight and every survivor's owner.

In one run the transfer took 58.365 ms and the entire tick took 77.610 ms.
Before the owner and watch indexes moved in bulk, the same workload took
111.155 ms for the transfer and 127.865 ms for the tick. These are single
measurements on a shared machine with a stationary army. They do not
qualify a complete game, populated country map or specific hardware.

The scale row `fights.capture_percent` divides captured domains by captured
domains plus razed completed seats in the measured window. It reports no
percentage for an empty window. The two counts remain available in
`counters.domains_captured` and `counters.seats_razed`.
