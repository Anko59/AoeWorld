# AI SDK

The server plays opponents in Rust. Each seat receives its own fog-filtered view
and issues ordinary gameplay orders. Use the [guest kit](ai-league.md#enter-the-tournament)
to enter a Rust player in the tournament.

| Layer | Location | Responsibility |
| --- | --- | --- |
| Server | `crates/server` | Slot authentication, fog views and `POST /match` |
| SDK | `crates/sdk` | World model, orders, events and bot loop |
| Player | `crates/ai` | Decisions based on the seat's view |

## Rust SDK reference

Implement `aoe_sdk::Bot::decide(&mut self, decision: &Decision, orders: &mut Vec<Order>)`.
Inspect the seat's world and events, then append orders to the vector.
The [order catalogue](ai-completeness.md) covers the actions and observations
available to a player, including [diplomacy](hierarchy/deals.md).

For a socket client, `Client::connect(url, token, options)` joins a slot.
`next_decision()` yields the world and recent events. `send(order)` returns
a sequence number. `run_bot(&client, &mut bot, limits)` handles that loop
and reports decisions and accepted and rejected orders. Set `RunLimits`
to stop at a given tick or after a fixed number of decisions.

`Order::QueueMove` appends a destination. `World::move_queue` lists up to
sixteen destinations in fixed-point subunits (1,024 per tile), active first.
`Order::FormationMove` moves up to 4,096 military units together at the pace
of the slowest member. `Order::SetFormation` rearranges the group while
preserving its route. `Order::SetStance` changes its combat posture.

`Order::Raze { building, raze: true }` lets soldiers destroy a visible, completed
enemy Town Center or Castle. Setting raze to false cancels the order.
`Building::occupation()` returns the occupying PlayerId and progress in fifteenths,
or None without progress or sight.

`Order::Garrison { unit, building }` walks a unit into an eligible owned shelter;
`Order::Ungarrison { building, unit: None }` leaves the [King](hierarchy/conquest.md) inside. Name his id to move him.
`Building::garrison()` exposes owner-visible occupant records and
`garrison_capacity()` gives the limit. Occupants leave map-unit queries while
remaining in the player's population.

The server enforces [shelter rules](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/garrison.md) and ownership.
A Steward in a completed Town Center activates its [domain economy](economy/steward.md).
Manual worker orders release management until the worker becomes idle.

Read `Economy::manager_reserve()` for the realm’s reserve. Its `peaks`, `kept` and
`waiting` arrays use food, wood, gold, stone order. Send
`Order::ManagerReserve { share: Some(10) }` for ten percent of each peak or
use `share: None` to hold today’s amounts. A bot’s own orders can use the reserve.

Spies is a repeatable Imperial Age Castle purchase. Check `economy.state.spies`
for the current price and targets before sending `Order::Research { building, tech: Tech::Spies }`.
Locations grant no sight or targeting rights. After three game minutes the
last position fades for thirty seconds.

A seat with a civilisation reads its rules from `World::civilisation`. `units()` gives each of its units with
its real name, class and the buildings that train it, and `unit_named("Man-at-Arms")` finds its command code.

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
  slot ([fog of war](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/fog-of-war.md)); another player's economy never appears.
  Enemy buildings remain in memory. Rust seats refresh fog early when one leaves sight.
* AI slots get 100 orders per second with a burst of 200 (humans get 10 and 20),
  a half-second heartbeat instead of idle `Tick` messages and normally at most
  one fog update per second. AI tokens never authorise map activation.

Use `World::met_realms()` to list other realms in meeting order.
Contact is permanent and mutual. Starting relatives and allies already know
each other. Public chat and scores remain global.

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
[Capacities](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/capacity.md) documents independent storage and view bounds.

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

The response lists each slot's player, kind, token, primary unit and start tile.
The server seats the AI players. A browser can claim a human slot with `Hello`.

### The standard start

A standard village has a Town Center, a seated King, three villagers and
a scout. Read starting resources from `World.resources()`. The simulation
adds the [starting kit](economy.md) separately from the map chunks.
Use [the conquest API](hierarchy/conquest.md) to track the King and capital.

## Skirmish from the browser

The setup screen gets the opponent limit from `GET /skirmish`. After map
preparation it sends the map hash and opponent count to `POST /skirmish`
with the controller token. The server builds the match with a human in
slot zero, installs it and seats the opponents. Poll `GET /skirmish` for
progress. Use `POST /skirmish/stop` to cancel setup or quit.

In a live match the server plays AI slots on a dedicated,
bounded pool. Each seat consumes the latest delivered fog-filtered view
through its `aoe_sdk::Mirror` and submits orders through socket dispatch. The
simulation applies the ready orders at intake and never joins a brain or awaits
its terrain warm-ups. Live order arrival varies, so recordings store applied orders and their ticks.
The arena and headless game score step Rust seats explicitly for repeatable comparisons.
`make scale-match` uses Rust seats.

`make ai-games AI_GAMES_ARGS="--games 1 --candidates seats.json --rotate"` plays both orders of `[{},{"code":"default","decision_hz":1}]` (default vs 1 Hz).
See [code candidates](../crates/harness/src/ai_games/registry.rs) for registration and JSONL hashes. Keep seats.json outside the map package directory.
Add `--source-package <hash>.json` with `--cut river20 --seats 20` or `--cut ffa50 --seats 50` on the 10k world, or `--cut x,y,width,height --seats 10` on any prepared package. Cuts require the saved source province atlas. They clip
it to the selected rectangle and never regenerate the source atlas. JSONL includes the source hash, half-open tile rectangle and river tile count. Saves and stages: [starts](ai-games-starts.md).
See [decision cost](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/ai-cost.md) for saved inputs, Callgrind and the seat query limit.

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

## Tests and commands

* `make test-league` runs the tournament and guest kit tests.
* `make test-unit` covers the Rust SDK, server and AI crates.
* `make scale-match` runs the [server benchmark](scale/match.md).
  See [session scaling](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/scale/sdk-sessions.md) for socket measurements
  and [where AIs run](ai-league.md#where-ais-run) for tournament isolation.

Use `AnimalKind::role()` for livestock, prey, defensive quarry and predators.
`huntable()` excludes ambient grazers. See [regional wildlife](assets/wildlife.md).

### Army command

Send `Order::CaptainPacify { unit, to }` or use `CaptainPacifySelection` for several
Captains. A normal ground order to a Captain also clears enemies along the
route and at the destination. A selection containing one of his soldiers and
the Captain orders only the Captain. Separately ordered soldiers finish their
queue and then rejoin. See [companies and recruitment](gameplay/captain.md).

A [General](gameplay/general.md) takes `Order::General { unit, order }`.
Set `order` to `GeneralOrder::Move(to)`, `GeneralOrder::Defeat(player)` or
`GeneralOrder::Form { captains, gather }`. Read `unit.general()` for the
current order, target, paid places and each Captain's strength and state.
Only the owner receives this information. A mixed move routes through the
highest selected commander in each army.
