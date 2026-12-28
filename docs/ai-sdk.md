# AI SDK

Multiplayer games against AI opponents written as ordinary Python projects.
An AI is a **separate process** that connects over the same gameplay WebSocket
as the browser, sees only what its fog of war allows and sends the same orders a
person can. It cannot cheat: nothing in the SDK reads simulation state, and the
server filters every message per slot. One Python host process can run many
bots; the target is one human and 99 AIs on one server.
See [trading land for peace](hierarchy/deals.md) for the Python and Rust orders.
```
 browser ──┐                                   ┌── aoe-server ───────────────┐
 (1 human) ├─ /game/ws  Hello | JoinSlot ─────►│ slot 0  slot 1 ... slot 99  │
 Python    │            postcard, per-slot     │  player 0  player 1 ...     │
 host ─────┘            fog-filtered views     │  one GameWorld, 20 Hz       │
 aoe-ai: Fleet → Client ×N (one Rust runtime)  └─────────────────────────────┘
```

`Client.queue_move(unit, x, y, attack_move=False)` appends a tile-center move;
`World.move_queue(unit)` returns the authoritative list in fixed-point
subunits (1,024 per tile), active destination first. The Rust counterparts are
`Order::QueueMove` and `World::move_queue`. The queue holds at most sixteen
destinations per unit. Stop and accepted replacement orders clear it.

`Order::Garrison { unit, building }` walks a unit into an eligible owned shelter;
`Order::Ungarrison { building, unit: None }` leaves the [King](hierarchy/conquest.md) inside. Name his id to move him.
`Building::garrison()` exposes owner-visible occupant records and
`garrison_capacity()` gives the limit. Occupants leave map-unit queries while
remaining in the player's population.
Python uses `client.garrison(unit, building)` and
`client.ungarrison(building, unit=None)`; `Building.garrison` contains
`(id, kind, hp, max_hp)` tuples. The server enforces [shelter rules](garrison.md)
and ownership through the ordinary command queue.
`Client.formation_move(units, x, y, Formation.LINE, queued=False,
attack_move=False)` sends one military group command. `Formation` also offers
`BOX`, `STAGGERED` and `FLANK`; Rust sends `Order::FormationMove`. A group can
contain up to 4,096 owned military units. It assembles around its centroid,
moves at its slowest member's speed, and shares one budgeted route and portal
guidance. Members squeeze locally at obstructions and spread back into slots
on open ground. `queued=True` appends a shared destination (sixteen including
the active leg); `World.move_queue` exposes those points for every member.
`Client.set_formation(units, Formation.BOX)` rearranges immediately and keeps
its route and queued points. Rust uses `Order::SetFormation`. Stop, a replacement
individual order or an attack breaks the group. An
attack-move advances until it can engage a visible nearby enemy.

`Client.set_stance(units, CombatStance.NO_ATTACK)` sets an owned military
group's posture; Rust uses `Order::SetStance`. `Unit.stance` is authoritative.
The other values are `AGGRESSIVE`, `DEFENSIVE` and `STAND_GROUND`. Idle armies
acquire targets without Python orders. Existing `under_attack` events include
the victim, attacker ID, victim tile and building flag, also for building fire.

```python
army = [u.id for u in world.my_units() if u.kind == aoeworld.UnitKind.SPEARMAN]
client.formation_move(army, 120, 90, aoeworld.Formation.STAGGERED)
client.formation_move(army, 140, 110, aoeworld.Formation.STAGGERED, queued=True)
```

The example AI groups nearby marching soldiers using `Config.army_formation`
(default `"LINE"`) and `march_group_tiles`; stragglers take their own local hops.

Layers, each testable on its own:

| Layer | Where | What it adds |
| --- | --- | --- |
| Server | `crates/server` | slots, per-slot auth, fog views, `POST /match` |
| Rust SDK | `crates/sdk` (`aoe-sdk`) | typed world model, every order, events, bot loop |
| Python bindings | `crates/sdk-python` (`aoeworld`) | the SDK for Python, GIL released while waiting |
| Example AI | `ai/` (`aoe_ai`) | a Dark and Feudal Age player and a many-bot host |

`UnitKind.STEWARD` (Rust `UnitKind::Steward`) trains at a Town Center with
`client.train(town_center.id, aoeworld.UnitKind.STEWARD)`. Garrison it in any completed owned Town Center without a Steward
with the normal command to activate the [domain economy](economy/steward.md).
A roaming Steward has no `Unit.home_castle` (that field is used by Generals).
A Villager's `Unit.managed_by`
identifies its controlling Steward. Both are optional entity IDs, visible only to
the owner. The Rust getters return `Option<EntityId>`; Python returns `int | None`.
Manual worker orders release management until the worker becomes idle.

Vassals train at Castles; the example AI lets them place foundations while local threats justify development.

## Slots, tokens and what a slot sees

A match has *N* slots numbered from 0; slot *i* controls player *i* and nothing
else. Every slot has a 192-bit token (48 hex digits) created with the match.

* `JoinSlot { version, token }` (client message variant 19, appended after the
  browser's variants and pinned by a golden in `crates/protocol`) authenticates
  for exactly that slot. An unknown token is answered with `Error 403` and the
  socket closes: it never takes a human seat. Presenting the token again
  reconnects; the old connection ends on its own when its socket closes.
* `Hello { version, resume_token }` is unchanged, so the browser keeps working:
  with a slot token it resumes that slot, otherwise (including a token of another
  world) it takes a **human** slot, preferring one nobody sits in. Several pages
  may play the same human slot at once and all of them share its token. AI slots
  are never reachable without their token. There is no controller lease and no
  spectator role.
* A controller's commands apply to its player only: an order naming another
  player's unit is answered `RejectedNotOwner`. Snapshots, tick deltas, the
  fog state, wildlife, projectiles and resource amounts are computed per
  slot ([fog of war](fog-of-war.md)); another player's economy never appears.
  Enemy buildings remain in memory. Rust seats refresh fog early when one leaves sight.
* AI slots get 100 orders per second with a burst of 200 (humans get 10 and 20),
  a half-second heartbeat instead of idle `Tick` messages and normally at most
  one fog update per second. AI tokens never authorise map activation.

## Starting a match

`POST /match` replaces the running game. It is refused unless the server was
started with `AOE_MATCH_TOKEN` (at least 16 characters) and the request carries
the same value in `X-AoeWorld-Admin-Token`.

```json
{"flat": {"tiles_per_side": 500, "seed": 3}, "slots": ["human", "ai", "ai"]}
```

Optional `"start_units": {"villagers": n, "militia": m}` adds units beside
standard kits for tests and [scale proofs](scale/match.md). The sum must be at
most 65,532 per seat to bound startup allocation; it never limits later
training. The response reports `seeded_units`. Population has no gameplay cap.
[Capacities](scale/capacity.md) documents independent storage and view bounds.

`GET /match/stats?since=n` (same secret) returns the per-tick records of the
server (`[tick, total_us, sim_us, late_us, orders, units, missed, planning_us]`)
that `make scale-match` reads. `planning_us` measures route planning during order
issue, fair polling and lookahead, including component refresh; it is diagnostic
and does not enter authoritative replay state.

Name the ground with exactly one of:

* `"flat": {"tiles_per_side": 128..4096, "seed": n}` a flat synthetic ground: one
  elevation, so only trees, bushes and ore obstruct movement. This is the place
  to develop and test an AI (generated terrain without source data is rugged,
  and its cliffs wall off most village sites). Needs the server's map package
  directory (`AOE_MAP_PACKAGE_DIRECTORY`, default `local-assets/map-packages`).
  Natural resources come from the procedural landscape (forests, a few berry
  bushes), but every village also gets the standard start (see below), so
  each has gold, stone, sheep, deer and boar. A map under about 300 tiles can
  have few trees besides the start's twelve.
* `"map": {MapRequest}` a generated package (the browser's map creator
  request); `"map_hash": "<64 hex>"` a package the server already holds.

Villages are placed on a ring (up to 8 players) or a grid (more) spread over the
whole map, each near its ideal point, on ground that connects to a large walkable
region where the terrain has one, and kept apart. Give each player room: about
40x40 tiles (a 100-player match wants 800 or more tiles per side).

The response lists each slot: `slot`, `player`, `kind`, `token`,
`primary_unit_id` and `start_tile`. Give an AI slot's token to its process; the
browser's human slot needs no token (a plain `Hello` claims it).

```
AOE_MATCH_TOKEN=change-me-0123456789 AOE_BIND=127.0.0.1:9000 aoe-server
python -m aoe_ai match --url http://127.0.0.1:9000 --admin-token change-me-0123456789 \
    --humans 1 --bots 99 --tiles 900 --minutes 20
```

## Skirmish from the browser

The setup screen's **Opponents** setting (0 to 99) plays a match against the AI without any command
line; by default the server plays the AI slots itself (`AOE_AI_RUNTIME`, below). For `python`, `make dev`
installs the wheel into `target/dev-ai/site` and runs the server in the SDK image with
`AOE_AI_COMMAND="python3 -m aoe_ai host"`. After the map job, the browser calls `POST /skirmish
{"map_hash", "opponents"}` (controller token): the server builds the match (slot 0 human, the rest AI,
standard starts), swaps it in and seats the Rust AI, or starts one Python host per 13 AI slots. `GET /skirmish`
reports the phase (`opening_map`, `placing_villages`, `starting_ai`, `connecting_ai`, `ready`,
`failed`, `cancelled`, `stopped`) with measured counts. The hosts are killed by
`POST /skirmish/stop` (Cancel, Quit to Main Menu), when another match or map replaces this one,
when they exit, or when nobody has held the human seat for five minutes.

`AOE_AI_RUNTIME=rust|python` (default `rust`) picks where AI seats play (skirmish, `POST /match`,
`AOE_ARENA=1` arena). In a live match, `rust` plays every AI slot on a dedicated,
bounded pool. Each seat consumes the latest delivered fog-filtered view
through its `aoe_sdk::Mirror` and submits orders through socket dispatch. The
simulation applies the ready orders at intake and never joins a brain or awaits
its terrain warm-ups. Live order arrival varies, so recordings store applied orders and their ticks.
The arena and headless game score step Rust seats explicitly for repeatable comparisons.
`python` uses the hosts above. `make ai-compare` plays each seed with both, and
`make scale-match SCALE_MATCH_ARGS="--ai python"` uses Python.

`make ai-games AI_GAMES_ARGS="--games 1 --candidates seats.json --rotate"` plays both orders of `[{},{"code":"default","decision_hz":1}]` (default vs 1 Hz).
See [code candidates](../crates/harness/src/ai_games/registry.rs) for registration and JSONL hashes. Keep seats.json outside the map package directory.
Add `--source-package <hash>.json` with `--cut river20 --seats 20` or `--cut ffa50 --seats 50` on the 10k world, or `--cut x,y,width,height --seats 10` on any prepared package. Cuts require the saved source province atlas. They clip
it to the selected rectangle and never regenerate the source atlas. JSONL includes the source hash, half-open tile rectangle and river tile count. Saves and stages: [starts](ai-games-starts.md).
See [decision cost](scale/ai-cost.md) for saved inputs, Callgrind and the seat query limit.

Rust seats check visible threats around their Town Centers on every decision
and check other occupied sites on a short cadence. A single scout draws a
local interceptor. A push recalls available military. Spare troops can intercept
a visible raider at another Town Center before joining that recall. Villagers
under fire or near an outmatched defence take reachable shelter or move away
from the attackers. An occupied Town Center and nearby towers use the normal
building fire rules. An outmatched seat asks an ally to defend the threatened site.
After eight seconds without local contact, the surviving army can retaliate
against the raiding player if it can see the last contact tile or saw it clear
during the hold. A renewed raid clears that confirmation. The game score counts
counter-attacks when their first offensive order is issued.
Returning from shelter does not replay the villager's earlier damage event.

For the in-game raid demonstration, POST `/maps/reset?scenario=ai-raid` and
open `/?play=1#x=138&y=103&zoom=.65`. The match starts paused. Resume to see
the Rust seat defend its village and march on the raiding player's Town Center.

```sh
AOE_PRESET_MAPS=qa/skirmish-presets.json DEV_PORT=8097 make dev   # France prepared at boot
```

## Writing an AI in Python

```python
import aoeworld
from aoeworld import UnitKind, ResourceKind

client = aoeworld.connect("http://127.0.0.1:9000", slot_token, decision_hz=2)

def on_tick(client, decision):            # called every decision point
    world = decision.world                # an immutable snapshot
    for villager in world.idle_units(UnitKind.VILLAGER):
        node = world.nearest_resource(ResourceKind.WOOD, *villager.tile)
        if node:
            client.gather(villager.id, node.id)
    for event in decision.events:         # what happened since last time
        if event.kind == "under_attack":
            ...

client.run(on_tick, until_tick=20 * 60 * 10)   # ten game minutes
```

Production buildings retain a server-owned rally point across reconnects. In
Python, use `set_rally(building, x, y)`, `set_rally_resource(building, resource)`,
`set_rally_building(building, target)` or `set_rally_animal(building, animal)`;
these return ordinary order sequences. Buildings expose `rally_position` and
optional `rally_resource`, `rally_building` and `rally_animal` identities. Rust
uses `Order::SetRally` with `RallyTarget` and observes `Building.state.rally_point`.
Known resources may be in explored fog; undiscovered targets are refused.

`client.farm_reseed(mill, add=True)` prepays one farm rebuild at an owned,
completed Mill; `add=False` removes and refunds one. Buildings expose
`farm_reseeds` and, for farms, `food_remaining`. Rust sends
`Order::FarmReseed { building, add }`. The example AI pays one for each farm in
its last minute, preserving its house wood reserve and waiting for the server's
count before adding another entry.

`client.auto_scout(unit, enabled=True)` toggles server-owned cavalry exploration;
`Unit.auto_scout` reflects the authoritative state. Rust uses
`Order::AutoScout { unit, enabled }`. Move, Stop and combat orders cancel it.

* **Decision rate.** `decision_hz` decision points per game second (the game runs
  20 ticks a second, so `decision_hz=2` is every 10 ticks). Decisions are tied to
  the game clock, not the wall clock, and a slow bot skips points instead of
  queueing them. `client.run(on_tick)` loops; `client.wait_decision(timeout)`
  does one step (the wait releases the GIL, so other threads run); `aoeworld.Fleet`
  waits for any of many clients and returns every due decision, so one thread
  drives a hundred bots; `aoeworld.AsyncFleet` is the same for asyncio.
* **Orders** are methods of the client and return a sequence number; the
  server's verdict arrives as an `order_result` event carrying that number and a
  `CommandResult` (`ACCEPTED` or a `REJECTED_*` reason). Orders are applied on the
  next server tick, so a snapshot taken right after sending does not show them.
  Building orders require every footprint tile to be explored and otherwise
  return `REJECTED_UNEXPLORED_PLACEMENT`. The site finder uses exact fog memory,
  never coarse overview pixels; scout unknown ground before building there.
* **The world** holds own units, buildings and economy, visible foreign units,
  remembered foreign buildings (`visible` says whether in sight), wildlife,
  explored resource nodes, the fog (`visibility(x, y)`), walkable tiles
  (`passable`) and a building-site finder. Nodes appear only on explored tiles:
  scout. Exploration is remembered for the whole map from the server's 256x256
  strategic overview (coarse) and tile-exactly inside the view window. Resource
  amounts are the last ones seen.
* **The view window.** The server describes foreign units, fog and wildlife only
  inside the slot's subscribed region; own units are always reported. The SDK
  moves a window (`view_size`, `view_padding`) over the slot's non-scout units
  and buildings so a bot pays only for what it can act on. When their spread
  exceeds the window, it centers on the living army's mean position: centering
  halfway between home and a distant army would hide the army's opponents.
  Rust AI views also include fog-visible hostile units within the defence
  radius of each completed Town Center. Terrain, fog and wildlife follow the
  subscribed region.
* **Rules tables.** Fetch both seat responses at `/civilisations/match/{rules|native}/{world}/{primary}` for Python
  `Catalogue(rules, native)` or Rust `rules::Catalogue::decode(&rules, &native)`. Use `unit(kind)` for names, portraits and profiles,
  `current(kind, researched)` for rank and `train_place` or `build_place` for cells. Both seat and public rules expose
  `trainable(site)` and `training_options(site, age, researched)`. Public `unit_profile` gives line, age, class and strength.
  `unit_counter_bonus` and `unit_building_bonus` give class bonuses. `technologies()` lists prerequisites, upgrades, unlocks and stat changes.
  `building_cost`, `unit_cost` and `tech_cost` give prices. Python `build_seconds`, `building_size` and `building_requires` describe construction.

`world.land_route(x, y, tx, ty)` searches explored terrain and ignores temporary occupancy.
`None` means the exact explored terrain does not prove a connection. Rivers, cliff edges and
blocked diagonals remain barriers. `world.land_frontier(x, y, tx, ty)` finds the nearest
reachable tile toward the goal. `world.land_known(x, y)` checks for exact endpoint data.
Rust callers can use `World::land_reachable` to check a connection without building a path.
The Rust AI searches a march's route once and takes each later hop from the rest of it.
`World::resources_in(kind, area)` (Rust) is `resources` on one area, read from its chunks only.
The Rust SDK expands each tile at most once in a detailed route search. This
bounds work around obstacles and can choose a slightly longer detour. The
region graph still supplies a route when the detailed search runs out of budget.
`client.focus_view((x, y))` centers a bounded subscription on a tile, and `client.focus_view()`
restores the connection's original view policy. The example AI briefly surveys large idle
settlements to learn exact terrain for jobs while the army is away.

### Events

`unit_spawned`, `unit_died` (`mine` tells whose), `building_completed`,
`building_destroyed`, `research_completed`, `age_advanced`, `under_attack`
(`id`, `attacker`, `is_building`, `x`, `y`), `order_result`, `server_error`,
`world_reset` (the server started another match: reconnect). They are derived
from the deltas the slot receives, so they cover exactly what it can see.

## Python API reference

`aoeworld.connect(url, slot_token, decision_hz=2.0, view_padding=28, view_size=128,
fetch_terrain=True, orders_per_second=90) -> Client`; `aoeworld.start_match(url, admin_token, slots,
tiles_per_side=500, seed=1, terrain="flat", map_hash=None) -> MatchInfo`. Exceptions: `AoeError`,
`ConnectionClosed`, `Refused` (bad token, bad secret).

`Client`: `wait_decision(timeout=None) -> Decision | None`, `run(on_tick,
until_tick=None, max_decisions=None) -> RunSummary`, `world`, `closed`, `close_reason`, `orders_sent`,
`close()`, and the orders `move(unit, x, y)`, `stop(unit)`, `gather(unit, resource_id)`,
`build(builders, kind, x, y)`, `build_wall(builders, x1, y1, x2, y2, kind=PALISADE_WALL)`,
`construct(builders, building)`, `cancel_construction(b)`, `farm(unit, farm)`, `train(building, kind)`,
`research(building, tech)`, [`cancel_production(building, entry_id, batch=False)`](economy.md#production-queue), `attack(unit, target)`,
`hunt(units, animal)`, `market_buy(building, resource)`, `market_sell(...)`, and
`market_trade(building, resource, buy, lots)` (100 units per lot, priced consecutively).

`World`: `tick`, `tick_hz`, `seconds`, `map_size`, `me`, `economy`,
`my_units(kind)`, `idle_units(kind)`, `visible_enemies()`, `unit(id)`,
`my_buildings(kind, complete_only)`, `known_enemy_buildings()`, `building(id)`,
`town_center()`, `unfinished_buildings()`, `animals()`, `resources(kind)`,
`nearest_resource(kind, x, y)`, `visibility(x, y)`, `passable(x, y)`,
`find_build_site(kind, x, y, max_radius, gap, avoid)`; `avoid` lists top-left tiles
the server refused, which are never returned.

`Unit`, `Building`, `ResourceNode`, `Animal`, `Economy` (stockpile, population,
`age`, `researched`, market prices, `can_afford`) and `Event` are read-only
objects. `Building.queued_units` lists the training identities visible in the slot's
building view, in queue order. Types and enums are in the `python/aoeworld/` stubs.

## Rust SDK reference

`aoe_sdk::Client::connect(url, token, ConnectOptions)` joins a slot;
`next_decision()` yields `Decision { world, events }`; `send(Order)` returns the
sequence number; `Order` has one variant per browser order (move, gather, build,
wall, construct, farm, train, research, attack, hunt, market buy and sell, stop,
and the three cancels). `run_bot(&client, &mut bot, RunLimits)` runs a `Bot`
(`decide(&Decision, &mut Vec<Order>)`) at the decision rate. `start_match` calls
`POST /match`. `World` mirrors the Python queries; `rules` holds the cost tables.

## The example AI (`ai/`)

`aoe_ai.Brain` is the player; `Host` runs many in one process. Each decision it
builds one `Context` (the snapshot, a spending budget, order helpers) and runs
the managers in priority order, sharing one `Blackboard` (orders in flight and
their verdicts, refused nodes and sites, planned buildings, scouting progress,
attack state, counters):

| Module | Job |
| --- | --- |
| `play/buildorder.py` | the plan: stage (Dark, advance, Feudal), when to Loom and click Feudal Age, which buildings come next |
| `play/research.py` | advances ages, then schedules affordable research from the SDK technology tree |
| `play/economy.py` | villagers without pause, shares of food, wood, gold and stone, sheep then berries then deer and boar, farms when the land runs dry |
| `play/constructor.py` | Lumber Camp and Mill, camps beside far resources, Barracks, Archery Range, Blacksmith |
| `play/military.py` | trains a mixed army, reinforced by counters and siege, and rallies it |
| `play/scouting.py` | surveys home, then scouts across the map and recovers stalled scouts |
| `play/combat/` | recalls soldiers, reassigns stalled groups, engages nearby enemies, and counterattacks the raider’s known base |

The build order: villagers from the first second, a Lumber Camp and a Mill at 8 villagers (they also satisfy the age's two-kinds
rule), Loom at 10, and at 21 villagers with those standing it stops training
villagers, saves 500 food and researches Feudal Age. While the age researches
it raises the Barracks; in Feudal Age the Archery Range, the Blacksmith, Double-Bit
Axe, Horse Collar (once farming), Wheelbarrow, Gold Mining and the Blacksmith
upgrades, and an army from every Barracks and Range. No unit is trained in the
Dark Age: its food belongs to villagers and the age.
At the Feudal villager target, farms and reseeds save Barracks and house wood;
paid foundations release it. Barracks builders precede idle jobs during age-up.
Failed hunters use berries, paid farms or wood. One rotating woodcutter at its forest
can fund a nearby camp without route queries, after the age-up Barracks is paid.
From the start of Feudal, the next unpaid Castle prerequisite keeps its wood
budget ahead of extra farms, reseeds and army spending. Paid foundations and
pending build orders do not reserve that cost twice. Existing soldiers rally
before idle workers use the decision's bounded route-query budget.
At the configured 28-villager Castle threshold, enough gold shifts allocation toward food;
empty-handed miners are redirected one per decision, preserving loaded returns. When only gold is
missing for the age, up to two of the nearest farmers or woodcutters mine, even under a Steward.
Live resource jobs also rebalance one empty-handed worker per decision toward the target shares.
Rally orders and resource changes can otherwise keep all workers busy while wood is short.
Villager queues drain and optional upgrades wait during this preparation;
military production is funded before extra farms until the configured Feudal
army minimum is met, then the age receives the food reserve. At 34 workers it
raises a University and Siege Workshop. With 40 workers and 24 soldiers it saves
for Imperial Age. Research favours upgrades to fielded lines and new unit unlocks.
It lets one busy producer drain for funded research and keeps other queues working.
Training counts living and queued units by line, favours counters to visible armies
and boosts siege that can damage known targets. A threatened Dock draws from the
same rules, with a separate fleet cap.

Robustness: every order is remembered until its verdict arrives; a refused
node, animal or site is never tried again, a refused unit kind is substituted
until the age changes, a villager that falls idle right after an order waits
four seconds, and a hunted animal nobody finishes is dropped. Everything is
read from the fog-filtered world: nothing is assumed about enemy positions
beyond "villages are spread evenly over the map".
Workers carrying resources without a gather job are reassigned. The AI links
automatic farmers to plots by pose and tile, leaves them at work, and cools down
refused farm orders. Nearby soldiers or scouts protect workers from wolves and
attacking boars. Workers fight together if no defender is nearby.

Castle Age AIs can fund their first Market while keeping wood for a Lumber Camp.
Markets buy stone for expansion, and shortages send more workers to known ore.

Idle and marching soldiers engage nearby visible enemies. Stalled marches stop
after the configured interval and get a fresh route on a later decision. Refused
attacks cool down for that soldier and target while alternatives are tried. A
fogged building remains a target until its destruction is observed.
Tunables are in `config.py`. `python -m aoe_ai --help` lists the launcher modes.

### The standard start

Every village of a match starts like the Arabia start of Age of Empires II:
Town Center, 3 villagers and a scout, 7–8 sheep, 7 berry bushes, 4 gold and 5
stone nodes, 12 trees (topped up beside the natural ones), 3–4 boar, 4–6 deer
and a wolf, placed by the simulation's deterministic starting kit
([economy](economy.md), [wildlife](economy.md#wildlife-and-hunting)). The
official guide lists, per player, 8 herdables, 3 forests, 6 fruit bushes, 2
aggressive and 4 wild hunt, 7 tiles of gold and 5 of stone
(<https://ageofempires.com/learn-to-play/defending-your-empires-aoe2>). A bug
gave only the first village of a match its kit (the guard looked for any
starting node in the world); `gameplay_match` tests now check every village of
several flat matches. These nodes are in no map chunk, so the SDK builds them
from the resource feed's ids (`World.resources()`); before that fix bots never
saw their berries and gold.

### The AI arena ([long runs](ai-scaling.md))

`make ai-arena` plays seeded matches as fast as the machine allows
(`ARENA_SIZE`, `ARENA_BOTS`, `ARENA_MINUTES`, `ARENA_SEEDS`; defaults 300 tiles,
2 bots, 30 game minutes, seeds 1-5) and prints JSON: per seed and bot, the Feudal
minute, villagers (and peak), army (and peak), attacks launched and landed,
losses and kills. A server started with `AOE_ARENA=1` has no tick clock; the
driver (`ai/aoe_ai/arena.py`) advances it with the admin-token call
`POST /match/step {"ticks", "orders"}`. The bots are ordinary clients: same
protocol, same SDK, same fog-filtered view, and `decision_hz` counts game
seconds. The driver steps one decision period, waits until every bot has its
decision, lets them decide, then steps again; the step waits for the orders the
bots sent, and the real-time order budgets (server and client) are lifted.
Fresh flat and generated SDK matches send the terrain seed as the top-level
village-layout seed too. Previously only terrain was seeded, so same-seed
comparisons could place villages differently and did not isolate gameplay
changes. Remaining timing differences include a bot whose map window moved during a step (the
driver then adds a tick) and wildlife updates reaching a bot within a few
milliseconds of its poll. A game finishes in a fraction of its length, but the
wall time still grows with the armies and the machine's load.

Each arena process also writes `.cache/ai-arena/seed-<seed>-<run>-<pid>.jsonl`:
minute snapshots of jobs, positions, stockpiles, wildlife and decision counters,
sampled order refusals with their arguments, and damage events identifying the
attacker. These are SDK observations, not privileged simulation state.

### Measured arena play

`ai/tests/test_full_game.py` plays seeds 1-5 on a 300-tile flat map, two bots, up
to 30 game minutes, and requires per bot: Feudal Age, at least ten soldiers at
once (`SOLDIERS`) and, per match, one landed blow (an enemy's health fell with
our soldiers within 12 tiles). `sdk-python-test`, which blocks `ci`, runs it because all five seeds passed on the revision that
introduced it (development machine, shared, so wall times only indicate):

| seed | Feudal minute (bot 0 / 1) | army peak (0 / 1) | blows landed (0 / 1) | wall |
| --- | --- | --- | --- | --- |
| 1 | 12.5 / 12.4 | 50 / 60 | 1 / 65 | 880 s |
| 2 | 12.1 / 12.0 | 66 / 47 | 95 / 0 | 1078 s |
| 3 | 12.5 / 12.1 | 25 / 56 | 0 / 135 | 307 s |
| 4 | 12.7 / 12.4 | 38 / 17 | 122 / 0 | 233 s |
| 5 | 12.4 / 12.4 | 33 / 14 | 67 / 0 | 222 s |

Full 30-minute games; the test stops a seed as soon as it is proven, and wall
time grows with the armies and the machine's load (two arenas ran side by side
here). The weakest bot of any seed peaked at 14 soldiers, so ten is met with a
margin, but five seeds are a sample: if a later change breaks the gate, fix the
AI or the threshold, and move the test to a non-blocking cadence rather than
tolerating a flaky blocking gate. Reasons the earlier live runs showed thin
armies: foundations whose builder was lost stayed unbuilt for ever (the Archery
Range and second Barracks never stood; the AI now sends a villager to
`construct` a foundation that stopped advancing), too much gold and too little
food for a Feudal army (shares moved to food), and hunters held by animals they
could never kill (now stood down after 40 s without progress). The Feudal time
(about 12.5 minutes) is later than a good player's. Synthetic two-bot workloads
on a flat map show neither finished RTS performance nor dedicated-hardware
qualification.

`python -m aoe_ai host --tokens-file` plays many existing slots in one process and
writes a JSON report with per-bot drop and rejoin counters (the scale harness uses it).

## Tests and commands

* `make sdk-python` builds the wheel (`target/wheels`); `make sdk-python-test` builds the server
  and a wheel, then runs `pytest` for the bindings and the example AI against a local server.
  Both run in the pinned `aoeworld/sdk-python` image (`docker/sdk-python.Dockerfile`).
* `cargo test -p aoe-sdk` (through `make test-unit`) tests the model, orders and two bots on a
  local server; `crates/server/tests/service/slots.rs` and `network/match_http.rs` test slot isolation,
  per-slot fog and `POST /match`.

## Scale: one human and 99 AIs

See [session scaling](scale/sdk-sessions.md) (sockets, 99 seats) and [AI runtime](ai-runtime.md) (where AIs run: in the server, over the socket, or in the tournament's sandbox).
