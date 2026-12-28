# Steward

The Steward is an original AoeWorld unit using the licensed King graphic.
A completed Town Center in Castle Age trains one for 1,000 food and 1,000 gold
in 60 game seconds, adding one living unit. A queued Steward reserves the
Town Center too. Cancellation refunds the full cost; death permits a replacement.

A Steward can move freely and shelter in any completed owned Town Center without
another Steward. Occupants, queued training and incoming garrison orders reserve
the single Steward place. Cancelling an arrival frees that reservation. Leaving
releases its domain and workers immediately, and the old Town Center can train a
replacement. Outside a Town Center it manages nothing, including after destruction.
Settings travel with the Steward when it occupies a different Town Center.
Roaming Stewards can board transports through the ordinary shore rendezvous.

A seated Steward defends his Town Center down to zero HP unless the King
is in exile. A Steward who leaves survives a [capture](../hierarchy/conquest.md)
but stops defending the seat. A Steward still inside when it falls dies.
The victor can send a new Steward. If a different town loses the King and
the entire kingdom passes, a surviving Steward stays in his town and serves
the new realm.

There is no global population ceiling. Completed Houses, Castles and
Town Centers provide space; training waits when that space is full.
[World capacities](../scale/capacity.md) records the matching storage bounds
and the distinction between capacity and performance qualification.

## Deterministic economy

Sheltering a Steward in a Town Center activates its circular domain. Each
game second budgets one domain visit per owner with active Stewards, with room
for up to eight visits in small kingdoms. Owners take turns and each owner
rotates through its domains. The work is spread across ticks, with a ceiling
of four domains on any tick, so a large world may take more than one second
to reach every owner.

An admitted domain scans up to 1,024 spatial-bucket entries and 2,048 of its
owner's buildings, attempts 64 orders and eight resource searches, and checks
32 placement sites. Census and placement resume across passes. A partial
census cannot authorize training or a new foundation. Pathfinding retains
its shared budgets.

### Exact rules (what is adopted, when TCs train, why it stops)

**Territory.** Stewards divide land within 100 walking tiles of their active
Town Centers. Terrain edges and completed bridges determine walking cost, and
the lower Steward ID breaks ties. One Steward owns each connected patch of
the same land resource. The shortest approach to any member chooses its
owner. The zone refresh checks for terrain and office changes about once per
game second. A building belongs to the Steward whose zone holds its centre,
and its footprint must fit the planning radius.

**Adoption.** Each pass a Steward scans its territory and adopts, in entity
order, up to 100 of the owner's villagers: busy ones (gathering, farming,
building) are taken over in place when their existing job also belongs to
this domain; idle ones are given work by the job pass. A worker crossing a
neighbour's territory to serve its farm, resource or building keeps that job
without being adopted there. It can be adopted when it enters the job's domain.
Villagers under a manual order (plain move, garrison order)
are left alone until idle again, and an accepted manual order releases a worker
at once. Soldiers, foreign units and units outside the territory are never
adopted.

**Training.** Training starts OFF. The selected occupied Town Center exposes a
training switch, four resource-mix sliders (0–100, at least one positive), and
a villager-cap slider (0–100, default 100). These settings belong to its Steward
and are confirmed by the server. When training is on, each complete Town Center in the territory with an empty queue
trains one villager per pass (within the original two-order support window per Steward) when the player
has 50 food, until residents (every living villager in the territory, sheltered
ones included) plus queued villagers reach the chosen cap. It stops, and the HUD says why,
when: the census is incomplete (more than 1,024 unit visits in one census),
residents+queued reaches the chosen cap, no Town Center lies in the territory,
food is short, or housing is full. The Steward builds Houses before population
plus queued training fills the player's space, including when its workers are
already busy.

**Towns nobody watches.** With no player looking, an AI town's full visit comes
every 25 to 35 seconds instead of every three. What the town waits for brings the
next one forward: a finished house or drop-off, a villager without work, or enough
wood in store for a building it wanted and could not pay. It also comes after three
seconds when the last one gave its two orders and left more work waiting, but not when
the game refused every one of them: it would refuse them again.

**Containment.** A Steward only gives a villager a job (resource, Farm, foundation,
new building site, replacement target) when a walk exists that stays inside its
own territory. Static ground (water, cliffs, bridges) of the territory is labelled
into components once per territory or bridge change; each check is a few array
reads, never a route search. A villager with no reachable work stays Idle.
Towns nobody watches keep no such labels. There a visit asks the land itself, once for
each two pieces of ground, before it orders a building or a field; it used to send
the order and have it refused at every place it tried. When the population limit asks
for a house, a villager who can walk to the Town Center builds it, not one shut in.
The same holds for work at a tree or a mine: villagers are not sent where no way leads,
and a domain's short list of known ones takes only those with a way from the Town Center.
Ships are not restricted.

**Stalls.** An active Steward samples managed villagers and ships once per
visit. Movement, route search work, a changed load and work applied to construction
count as progress. After eight game seconds without progress, the Steward can stop the
job and find a replacement. A worker waiting to deliver a load keeps its ordinary retry path. An idle
worker with a load gets a delivery order even after its old job has ended. The unit HUD shows idle when there is
no active task behind the old label or when the managed job has stalled.
The manager remembers a failed work site briefly and continues trying idle
workers after a backoff even if the recorded offers stay the same.

The HUD line for a selected Town Center reads "n/100 villagers managed · r in
territory · reason", with the counts coming from the server (the old text
counted only units inside the camera subscription).

Budgets and limits:

The selected villager cap (at most 100) counts living residents, including manual workers and
sheltered villagers, plus queued villagers in every domain Town Center. Training
uses complete TCs with their spawn perimeter and rally inside the domain; it
respects the player's food. Deaths permit
replacements. New adoptions stop at the selected cap.
When the owner lowers the cap, excess managed villagers move to the nearest
neighbouring Steward (or one in the same governed province) with room and
work. Idle villagers that cannot find local work may also transfer there.
Workers stay in place when there is no such Steward. One villager without work
only slows training, however small the town. Ordinary
movement, order budgets and territory adoption still apply.

Jobs use the kingdom's shared stocks and actual deliveries, with default
food:wood:gold:stone weights of 45:30:15:10. The lowest weighted projected
reserve gets priority: current stock plus deliveries in the recent minute of
game time. Comparisons use integer cross-products. Local worker counts do not
stand in for income. Each player retains twelve five-second delivery buckets;
ordinary resource returns and carried loads deposited on garrison entry count
only the amount actually credited. Purchases, spending and refunds do not
create harvested income. Every bucket's epoch and amounts participate in the
canonical hash, including income earned before a Steward becomes active.

Idle workers and unloaded managed gatherers respond to those kingdom needs.
Carried loads finish their ordinary delivery first, and a refused replacement
keeps the current productive job. Training retains its normal admission before
productive reassignment; optional maintenance follows.
A busy worker keeps its job through ordinary stock changes. A weighted reserve
below a tenth of another can redirect one unloaded non-farming gatherer every
12 seconds, up to a quarter of the domain (at least one worker) on the needed
resource. A Food retask prefers a Farm to wild forage, which is finite and
does not count toward the quota. Shore fish are for boats,
so walking villagers never count them as Food supply. Idle dispatch keeps its ordinary
budget, and severe shortages can still redirect the available workforce.
Local searches cover ten tiles and can also probe a completed drop-off, rotating
its building ID between queries. After one local ore probe, the Steward checks
discoveries retained from the domain's outward sweep. A Gold or Stone miss is shared by workers for the
rest of the pass, leaving search budget for other jobs.
The ordinary replacement search itself keeps its existing radius.

Distant drop-offs prompt normal Lumber/Mining Camp or Mill construction. An
existing eligible distant camp remains usable when a nearer one is
unaffordable; a worker is not sent to harvest a load with no usable drop-off or
admitted camp. When Food work is chosen, farmers reclaim a free paid-for Farm before
opening another plot. Each unfinished Farm keeps one future farmer, while
other economic foundations may take helpers. New Farms tile in three-tile
cells around Mills and Town Centers; full clusters expand with another Mill.
Farm placement resumes across passes within the same 32-site budget, and
continues from the next plot after finding a site. While a Mill is pending,
only farm sites use that placement budget. Exhausting natural-resource
searches leaves the remaining order and placement budget available for farms.
The manager helps unfinished economic foundations with nearby unloaded idle
villagers. Houses and Mills normally get up to three builders, Lumber and
Mining Camps get up to four, and a Farm gets one prospective farmer. When
housing is full and the player still needs its first Mill, idle builders can
fill the work positions around those Houses and Mills. This requires a complete
census. Known managed builders outside a partial census and assignments
earlier in the same pass count immediately. Pending Mills leave completed
drop-offs available for Farm placement after the first Mill is built. The
manager looks for a missing Lumber Camp first, then prepays one normal Mill
reseed for each field that gives its last food within a minute. It pays none
while the food in store, by the Steward's weights, is more than ten times the
wood in store and brought in last minute: those farmers go to other work when
their field ends. Every cost, exploration check,
placement rule and build or train time follows the ordinary simulation rules.

Adopted farmers also build a nearby Mill for an old distant plot when a legal
site exists within six tiles of its centre. Repairs rotate between plots and
retain their searches, using at most half the remaining placement budget so
idle villagers can still reclaim or build Farms. Approaching farmers start
working once their whole body is on the crop, without waiting for an exact
reserved work point.

An accepted manual override releases a managed worker immediately and protects
its busy job until genuine idle. Previously unclaimed busy workers can still be
adopted in place. Military, foreign workers and workers outside
the zone are never adopted. Ejection/death/destruction deactivates management
and releases its tags; current ordinary jobs can finish. Autonomous resource
replacement and return targets stay within an active domain.
A save keeps this list, and which builders were lent to a site and where each
goes afterwards (`snapshot/orders/kept.rs`).

Automatic orders also carry the issuing domain before an idle worker has a
controller. Ordinary resource fallback must obey that territory too; a refused
assignment reserves no managed slot. Manual orders keep their ordinary rules.

The eight-search and 32-site limits still apply per admitted domain. Productive
job probes and ordinary command attempts are each capped at 64, so even a
fully unemployed crowd cannot cause unlimited job scans. Finder telemetry counts returned block lists and candidate/cache checks:
at most 25 lists per query. A bounded query returns up to eight nearest offers for reuse during the current
pass. Each search admission funds up to 1,608 candidate
checks, including retained offers reused by later workers in the same pass.
Every cache entry is counted; unused allowance is shared without admitting
more map searches. Cold map-block construction is
separate: an eight-tile block has at most 32 spatial history-range seeks, 256
retained starting identities and 64 tile probes before deduplication to 64
returned candidates. These are fixed spatial bounds, rather than a scan of the
world's history. Its storage caps are separate too: 4,096 starting identities,
2^20 depletion entries, and an 8,192-entry/32-MiB resource-block cache. At most
four domains and 32 resource searches are admitted in a tick.

The server records this phase as `steward_economy`, with the turns of every
other office (Generals, Vassals, Governors and the rest). A headless game also
times each kind of office and each part of a Steward's visit (`STEWARD_SPANS`);
a live server does not. The synthetic 100-player,
100,000-population test checks the manager's admission and work counts. It does
not demonstrate finished RTS performance or qualify the owner's hardware.

## Presentation and licensed graphics

Selecting a completed owned Town Center shows yellow planning circles around
owned Town Centers. Solid outlines mark active Stewards, and dashed circles
mark inactive ones. The overlay uses the server's land ownership, including whole claimed resource
patches beyond the walk radius. An edge-connected clearing of at most 16
unclaimed tiles is included when that Steward surrounds it on every edge.
Large gaps, openings to the exterior and tiles claimed by another Steward
retain their borders. Routing uses the walking field. Selected managed villagers show “Managed by
Steward”. Steward production is disabled while that Town Center has a queued or garrisoned Steward. Incoming Stewards also reserve its place on the server.
An occupied Town Center also offers “Dismiss idle villagers”: it kills idle owned
villagers in that Steward's territory that no Steward currently manages, including
stopped villagers holding a load, using normal death and population handling. Busy, managed, sheltered, foreign and
out-of-territory units are preserved. An inactive Steward cannot dismiss workers.

The original DAT's King (unit 434) supplies the pose IDs and timing. Its SLPs
1767/1771/1764/1768 are absent from the trial DRS, so the private asset import
uses the licensed DE `u_king_west_{idle,walk,death,decay}A_x1.sld` animations.
Only bounded selected frames enter the existing actor atlas. Source and derived
images remain outside Git and container images.

For a repeatable local capture, `POST /maps/reset?scenario=steward-territory`
prepares two overlapping Town Centers, 40 busy farmers and two Stewards waiting
outside (four-times clock). Garrison the first to watch it adopt every farmer,
then the second to see the territory split with a double line.
Fog is disabled, and inherited military opponents and Wolves are removed so
the waiting farmers survive this management comparison.

`POST /maps/reset?scenario=steward-farming` prepares a resource-free plot with
24 idle villagers, one Mill, a Steward entering its Town Center, and enough wood. The 20-times clock makes normal farm construction and reseeding
visible in a short capture; it does not change the manager's work budgets.

`POST /maps/reset?scenario=steward-kingdom` prepares twenty busy farmers, nearby
forest and a completed Lumber Camp, with 30,000 Food/Gold/Stone and 1,000 Wood.
Its four-times game clock preserves ordinary orders and manager budgets.
Recenter on the stationary Scout to frame the farm clusters and forest.

`POST /maps/reset?scenario=steward-stability` uses the same paid working Farms
with 1,800 Food, 1,000 Wood and a Steward waiting in a clear spot outside its
Town Center. Garrison it during the headless showcase take to observe the first
moderate productive adjustments. Farmers retain their real carried loads and
finish normal deliveries before changing jobs. It uses the same four-times
demo clock and ordinary management budgets.

`POST /maps/reset?scenario=steward-throughput` prepares forty idle villagers,
known forest, a Lumber Camp and an ungarrisoned Steward. Its ordinary 20 Hz clock
and real garrison/gather orders make the dispatch burst visible without time
acceleration. Fog is disabled for this local capture scene.

Villager training and optional reseeds/drop-off repairs retain their original
two-order support window. The larger shared budget serves productive worker
orders; it does not divert a burst of busy farmers into optional repairs.

## Coastal work

The spatial census includes owned Fishing Ships within the coastal service area.
Ships have their own roster and use no villager slots. Busy ships are adopted
in place and idle ships receive ordinary work orders. The player can give
a ship a manual order. The Steward waits for that job to end before adopting it
again. Leaving the Town Center releases the fleet, and autonomous replacement
fish and return targets remain in the active territory.

A coastal domain keeps up to eight known explored shoals and checks for
additional fish near idle ships. If a legal completed Dock serves that water,
idle ships first reuse a free paid Fish Trap or resume an unattended foundation.
If natural work runs out while Food is the domain's priority, an idle ship
buys a Fish Trap on legal explored water near the Dock. It pays the normal
100 Wood and builds for the ordinary 40 game seconds. After the last load is
delivered, a managed ship tries to rebuild the spent trap on the same site
at the normal price. A player-controlled ship can still let its trap collapse.

A coastal domain can use a known shoal or its waiting fleet to find a Dock
site. It reuses an existing foundation and replaces a lost builder. The training switch
covers both villagers and Fishing Ships. A completed Dock trains a ship with
Food priority, available Wood and an empty queue while the existing boats
have productive work.

`POST /maps/reset?scenario=steward-fishing` prepares a synthetic flat coast,
a Steward entering a Town Center, eight villagers and one fishing ship already on
an ordinary fish job. It starts without a Dock; normal construction and
Food-priority training grow the fleet. Its one-Hz game clock runs twenty times
faster under the server ticker for local recording, with fog disabled.

The `steward-clearings` capture scenario shows two four-by-four gaps in a
claimed forest past the walking radius. The `steward-spent-fishery` scenario
starts with a Dock, two idle boats and a third fishing a trap with two Food left.
Use the normal play client to view both scenarios.
