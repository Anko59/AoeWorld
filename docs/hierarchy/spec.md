# Management hierarchy: specification

Status: redesigned with the owner on 2026-12-13 (Story #1967), replacing the 11-25 ladders of abstract offices.
Owner, 12-13: "the hierarchy was management units, like the steward and vassal. That mostly sit in a headquarter
building. Control an area, visible in the far view, and the hierarchy layer beneath them in this area. With a
headcount limit." Build it as written, and change this file in the same pull request when a decision changes.
Values marked *default* are proposals the owner may change; build them until he does. Mechanics marked **LATER**
wait for the owner; do not invent them.

Why: the game targets 2M units on real country-size maps with up to 99 AI realms on one 12-core, 14 GB machine
(the scale goal of the [issue tree](../planning.md)). No manager can look at every unit every tick, and no CPU can
simulate every unit nobody watches. The hierarchy solves both: a strict chain of managers where each commands only
the level below it and thinks at its own pace, and where land nobody watches is played by its managers instead of
by its units (section 6). The player sees and commands every manager.

Owner rules this spec follows:

- Every manager is a visible hero unit the player can select and order. The lowest layer (work crews, squads,
  squadrons) is never personified (12-13).
- Not every manager sits in a building: Generals, Captains, Abbots and Rangers are field heroes (12-13).
- Higher-ups create the layer below them; until a higher-up exists, the player trains that layer by hand, as today.
- A dead manager is replaced only when the player trains a new one; its branch keeps its last orders meanwhile.
- "It should look right to a human playing." Unwatched play uses heuristics and never chases exactitude (11-24).
- "Solve, not cap": no counts or budgets that hide work (11-23). Headcounts are design capacities of a manager,
  cadences are intervals, neither is a performance cap.
- The player can always command any manager or any unit directly, and the player's order wins.
- No supply or attrition: armies fight anywhere at full strength (owner 11-25).
- AIs are Rust rulers (11-24); the Python SDK stays as a thin client over the same intents.

## 1. Vocabulary

| term | meaning |
| --- | --- |
| Province | A connected region of the map, generated from geography (section 2). The Governor's area. |
| Track | A line of command for one kind of work: Economy, Works, Army, Navy, Church, Intelligence, Trade. |
| Manager | A hero unit that commands the layer below it. Seated managers sit in a building and own an area; field heroes lead a force wherever it goes. |
| Crew | The unpersonified lowest layer of a track (work crew, build crew, squad, squadron); members are ordinary units. |
| Office | The record behind a manager: its track, area or force, orders, reports and subordinates. It outlives its holder and is vacant while nobody holds it. |
| Intent | An order to a manager: what to achieve, where, with what priority. Given by the player, a council seat or the manager above. |
| Report | A summary from a manager to the one above, the council and the player: state, needs, threats, progress on intents. |
| Watched | A tile inside any human player's view plus a margin; unwatched otherwise (section 6). |
| Detail mode / office mode | How land is simulated: units one by one (watched) or by its managers' heuristics (unwatched). |

## 2. Provinces

- Generated once per map package, from the same geodata that builds the map: watershed basins first, split by
  ridges and coasts, merged or cut to about 100-300 tiles across (area about 10k-90k tiles). Islands and coastal
  strips are their own provinces. Generation is deterministic and stored in the package with stable ids.
- Each province stores: tile set (as chunk-run encoding), centre and seat site (best settlement tile), adjacency with
  crossing points (bridges, fords, passes, harbours), resource totals by kind, terrain mix, travel time to each
  neighbour along roads and paths.
- Procedural maps get provinces from the same generator over their synthetic terrain.

The generator partitions the package's composed land into four-connected regions. Local drainage basins follow elevation
and water. Low passes join basins toward the area target, while a coastal band follows the shore. A region can
span up to 1,024 tiles in either direction. The map-wide pass aims for 160,000 tiles, then joins fragments
below 80,000 tiles where the combined area fits within 300,000 tiles. Isolated islands, narrow strips
and map-edge fragments can remain smaller. Stable IDs use the first member tile in row-major order.

The atlas lives in `pages/<content-hash>/provinces-v3.bin` and is published before its package manifest. Its chunk
runs are exact. Terrain and resources are counted from the same composed land used by the game. A passable
settlement site is ranked by historical population evidence, slope and proximity to the centre. The crossing
times are nominal walking times on immutable terrain paths between seats. Far-view borders come from a bounded
projection of the runs. Place names are generated because the package's historical field supplies population
estimates and no named settlements. They are the far view itself (#1970): a province is owned when your Governor is seated in it (whatever a rival has built there), ungoverned (red hatch) when you hold the most buildings there without one, or an enemy's.

- A province is owned by the realm whose Governor sits in it. A province with no Governor is *ungoverned*: its
  Stewards and Vassals keep working, and the far view shows it as such. Two realms' Governors in one province make
  it contested.
- A Steward belongs to the province its Town Center stands in (for its Governor and reporting), but its
  walking domain is its own radius only: provinces do not clip it, so a domain may cross a province border.

### The capital and conquest

Every new realm begins with one King in its first Town Center. His current seat is the capital.
Only an explicit order to move the King lets him out. Seat him again in a completed Town Center,
Castle or Palace of his own realm. He takes a shelter place, costs no housing, adds no arrows,
and cannot be trained, deleted or converted. A King can travel by ship. Deleting his transport
or his capital is refused. A realm cannot delete its last completed seat.

A completed Town Center or Castle falls to the enemy whose hit crosses its threshold. A King,
Governor, Steward or Vassal seated there holds it to zero HP. Otherwise the threshold is half
of maximum HP. A manager walking to the seat gives no protection. Leaving ends protection
immediately, so a town already below half falls on the next enemy hit. While hostile units are
within 30 tiles of the seat or manager in question, deletion of that target is refused.

The seat keeps its id and stands at one quarter of maximum HP. Its seated managers die. A
Governor's death leaves his province ungoverned. Each other domain stays with its own ruler.
Buildings and civilian workers follow the nearest completed seat by [walking distance](conquest.md#the-border), measured by region beyond office reach, with
lower seat id breaking ties. Province lines never stop a walk. Soldiers stay with their realm,
including those who must leave shelter. Buildings outside the two seat kinds can still be razed.

Killing the King or taking his occupied capital wins the kingdom, including its stock and army,
regardless of the number of defenders. Three minutes without a capital puts the King in exile.
All his seats then count as empty until he sits again. Losing the final completed Town Center or
Castle ends the reign even while the King is away or in his Palace. The same rules decide
human and AI defeat. See [conquest](conquest.md) for events, examples and the cost of each rule.

## 3. Managers

Two kinds of manager. **Seated** managers sit (garrisoned) in their building and own an area; leaving the building
releases the area, as the Steward does today. **Field heroes** lead a force and have no territory; their orders name
places. The kingdom layer is the small council (section 8).

| Track | Crew (not a unit) | Leader | Province | Council seat |
| --- | --- | --- | --- | --- |
| Economy | work crew of about 20 villagers | **Steward**, seated in a Town Center: up to 100 villagers in its walking domain | **Governor**, seated in the province's main Town Center or Castle: Stewards and Vassals according to the province’s land and resources | **Chancellor** |
| Works | build crew | **Vassal**, seated in a Castle: roads, bridges, walls, repairs | the Governor | the Chancellor |
| Army | squad of about 20 soldiers | **General**, field hero: 10 squads (200 soldiers) | none | **Marshal**: up to 12 Generals |
| Navy | squadron of about 10 ships | **Captain**, field hero on a flagship: 3 squadrons (30 ships) | none | **Admiral**: up to 8 Captains |
| Church | monks | **Abbot**, field hero: about 10 monks; attaches to a General (heal) or a town (relics, conversion) | none | **High Chaplain** |
| Intelligence | scouts and outposts | **Ranger**, field hero: about 8 scouts; sweeps provinces or watches a border | none | **Spymaster** |
| Trade | trade carts and cogs | **Merchant**, seated in a Market: routes from own to allied markets, about 40 carts | none | **Master of Coin** |

**Pioneer**: a one-shot field hero created by the Chancellor (or trained by the player). It leads about 10 villagers
and an escort to a far site, founds a Town Center, hands it to a Steward and dissolves. A town founded in an
ungoverned province waits for a Governor.

**Creation.** The Governor creates and pays for its Stewards and Vassals and founds Town Centers where its province
has resources. The Marshal raises Generals at the realm's Castles, the Admiral Captains at Docks, the High Chaplain
Abbots at Monasteries, the Spymaster Rangers, the Master of Coin Merchants at Markets. A higher-up spends from the
realm's stock (its treasury share, section 8). Before the higher-up exists, the player trains these managers.

**Automatic settlement (#2193).** Divide land area by 25,000 tiles and initial land resources by 10,000 units,
rounding each up. The smaller result is the Steward target. The Governor favours its seat first,
then the most distant towns, keeping at least 64 tiles between automatic seats. It founds one Town Center at a
time on explored, reachable land to fill gaps. With a completed town, each pair of districts calls for a Vassal.
The Governor staffs separate Castles, favouring those far from existing Vassals. A queued or
incoming manager counts against demand. If 25 villagers still lack a place, the Governor also
staffs standing Town Centers nearby. Explicit royal orders take precedence, even above target.
The province card counts the entire province and names the eight nearest towns and one Castle.

On its five-second visit the Governor ranks gaps in Steward coverage and tries clearings on known land.
It checks the price of a town and its Steward together and sends an available villager who can reach the site.
Governors keep the Steward’s cost available while the Town Center is under construction.
Automatic purchases leave funds for outstanding royal town, appointment, building, road and bridge orders
and for army lines still awaiting a place in a queue. Foundations and queue entries are already paid for.

**Provincial sight.** With fog on, the Governor posts lookouts at dark passes, road and bridge approaches,
borders and then interior gaps. A site must be explored, even when its sight will extend the known frontier.
The Governor sends a new worker if an unfinished Outpost loses its builder. Ordinary vision decides when the
ground needs watching again. Roads, chunks and the pool of available workers are sampled in rotation.

**A Governor never stops in silence.** Each visit notes why a Steward, a Town Center, a Vassal or an Outpost could
not be ordered: a resource short or kept for an earlier bill, an age, houses, a full queue, no Castle or Town Center,
unexplored, blocked or dangerous ground, no villager in reach. The board lists every reason. The messages tell of the
Governor's own work after a minute of waiting, at most once in ten minutes, and of a royal order at once.

**Succession.** None automatic. A manager's death leaves its office vacant; its crew or subordinates keep their last
orders, which makes killing commanders matter. The player trains a new holder, which takes the vacant office.

**Influence.** A seated manager acts only inside its area; a field hero acts on its own force.

**Player orders.** An order to a manager replaces its current intent and is marked *held by the King*: no council
seat or higher manager may replace it until the player releases it or it is done. A direct order to a unit detaches
it from its crew until released or done.

**Names and heroes.** Every role has a title per civilisation (the Governor is an Earl, a Comte, a Strategos, a
Satrap, a Daimyō, a Noyan) and a hero sprite per civilisation group, taken from the licensed DE data (#1977).

### Training, ages and costs (*default*)

| Manager | Trained at | Age | Cost |
| --- | --- | --- | --- |
| Steward | Town Center | Feudal | 1,000 food, 1,000 gold |
| Ranger | Stable | Feudal | 200 food, 200 gold |
| Vassal | Castle | Castle | 1,000 food, 1,000 gold |
| General | Castle | Castle | 800 food, 800 gold |
| Captain | Dock | Castle | 500 wood, 500 gold |
| Abbot | Monastery | Castle | 400 gold |
| Merchant | Market | Castle | 400 wood, 400 gold |
| Governor | a Castle or Town Center in the province | Castle | 1,500 food, 1,500 gold, 300 stone |
| Pioneer | created by the Chancellor or the player | Castle | 300 food, 300 gold, plus its villagers |
| Palace (the Wonder, per-civilisation art) | villagers | Castle | 1,000 wood, 1,000 stone, 1,000 gold |
| Each council seat | Palace | Castle | 1,000 gold |

### Names and art per civilisation (#1977)

Each civilisation names every role (an Earl, a Comte, a Strategos, a Satrap, a Daimyo, a Noyan govern a
province). The one table is `web/interface/hierarchy/titles.js`: 15 roles (the 9 managers and the 6 council
seats), 14 cultural groups with a title for every role, and one entry per imported civilisation naming its
group and the titles it overrides. The Rust build resolves it into `aoe_core::manager_title`; the browser
reads the same file (`civ-titles.js`). A civilisation or role the table does not know uses the generic English
name. The selection card, the selected unit's name and the alerts use the owner's title; the role line of the
card keeps the generic role.

Art is the DE DAT's own per-civilisation records, never new pictures (`aoe_core::manager_titles::art`): the King
(unit 434) draws the Governor and Pioneer in the civilisation's region, the Merchant (1572) the Steward and the
Merchant, the Monk (125) the Abbot and the mounted envoy (1186) the Ranger. The General, Vassal and Captain are three
different DE heroes, listed one civilisation a line in that module: a civilisation's own where the DAT has one, else one
from its region. Many stand-ins are therefore shared between civilisations, some civilisations have foot, chariot or
elephant heroes, and the Americas use only American heroes. The server's art import streams these units for each
civilisation and the client draws them where the art category has them, else the stock pose (also until the page knows
the player's civilisation). Gaps: the Captain, Merchant and Pioneer cannot be trained yet, and the council seats have
no units.

## 4. Intents and reports

Intents name a goal, a place (province, town, landmark, officer or tile), a priority and an optional deadline. They
never name individual units below the receiver's crews. The same goal and place replaces the receiver's earlier
intent instead of stacking.

| manager | intents |
| --- | --- |
| Governor | focus (resource mix), found town (near a place), train Steward, build (kind, place), fortify, road (from, to) |
| Steward / Vassal | today's sliders and settings; Vassal: build, road, bridge, wall line, repair |
| General | march, attack, defend province, hold, retreat to, siege town, recruit (mix, size), garrison |
| Captain | control zone, blockade port, ferry (General, from, to), scout sea |
| Abbot | attach to General, collect relics (province), convert (target), build monastery |
| Ranger | scout province, watch crossing, track army, build outpost |
| Merchant | open route (market), carts (count) |
| Pioneer | settle (province, near) |

Reports go upward every cadence of the reporting manager: strength (units by kind, health), work rate, stock,
needs (units, resources, builders), threats seen (with intel age), progress on each intent, and an alert (attacked,
holder killed, intent impossible) that reaches the council and the player's feed at once.

The Spymaster's threat map (every enemy army, town and fleet seen, with size, position and age) is the one shared
read every seat and manager may use.

## 5. The office engine

- One generic engine runs every manager: office records, a cadence scheduler (each office on its own phase, spread
  over its interval), intent and report queues, creation of lower offices. Tracks plug in decision functions:
  `decide(office view, intents, reports) -> intents for subordinates + actions`.
- Cadences: crews every tick, leaders 1 s, Governor 5 s, council seats on their own wake-ups (section 8).
- Decisions run in parallel: every office due this tick decides on a worker against a read-only world view; actions
  are applied on the main thread in office-id order, so results do not depend on thread count.
- The leaders reuse today's logic: the Steward and General are their own decide functions; crews use today's unit
  orders (attack-move, gather, build, train).
- Cost target: a manager's decision step costs about the same whatever the realm size; total work grows with units,
  not with managers times units.

## 6. Watched and unwatched play

- **Watched set**: every chunk inside a human player's view, plus a margin of one chunk, plus every province where a
  human-owned unit fights. Computed every tick from views; hysteresis of a few seconds avoids flicker.
- **Detail mode** (watched): units simulate one by one, as today.
- **Office mode** (unwatched): the territory's offices play their subtree as aggregates:
  - Units are grouped by office into counts by kind with pooled health and experience, positioned at road nodes,
    sites or squad anchors, not per tile.
  - Economy: work rates from workers, site richness and travel time; stock changes per office cadence; depletion
    applied to resource totals per site.
  - Movement: along the province road and path graph, at the slowest member's speed, with crossing points as costs.
  - Combat between aggregates: a Lanchester-style exchange by unit kind with the game's own attack and armour
    values, terrain and walls as modifiers, resolved every office cadence.
  - Production, research and building: queue times as in detail mode.
- **Transitions**: entering the watched set materialises the aggregate into units at plausible tiles (formations,
  work sites, along roads), deterministically from the office state and a seed; leaving folds units back. A unit the
  human has seen keeps its identity across folds (id, health, experience).
- **Acceptance ("looks right")**: no visible teleports at the view edge; a watched and an unwatched copy of the same
  fight or economy end within the spread a human would accept (for example kills within about 20%, stock within about
  15% over five minutes), measured as plausibility tests on the 5x and 10x benches, not as equality.

## 7. AIs

- Every realm's AI is a Rust ruler that issues intents to its top offices; it runs in process on the worker pool like
  any other office decision. Strategy lives at the ruler (or the small council, section 8); everything below is the
  shared office engine, identical for AI and human realms.
- The Python SDK keeps working as a client that sends intents and reads reports; it is no longer the default AI.
- A later LLM counsel is just another ruler implementation over the same intent language.
- AI realms hold a free economic office in every Town Center from the Dark Age on (no price, no villager cap; #1542).
  A person's Stewards keep their rules.

### The AI's observation (#1524 W3 slice 3)

Today every AI seat is a socket client in process: every second tick the fan-out builds it a frame (its units, the
contacts around its towns, building changes, resources, fog), queues it, and the seat's SDK mirror applies it to a
private `World`. That costs fan-out time on the tick's critical path and keeps a copy of the world per seat (AI seat
state 368 MiB at 233k units). The observation replaces the frame and the mirror for Rust seats:

- **What it is.** An immutable, fog-filtered read model of one realm, built once per AI cadence from the world frozen
  after the tick: own units and buildings (with garrison and office reports), the enemy units and buildings the realm
  sees (`unit_visible_to`, the same filters as a frame), the realm's economy, the resource amounts that changed on
  explored nodes, and a shared handle to the realm's fog and the static terrain pages (never copied per seat). It is
  data an SDK type defines, the same fields a frame carries, so `crates/ai` still reads only what fog lets the seat
  see and never touches simulation state.
- **Who builds it.** The server, on workers, after the tick and before intake, for each Rust seat whose decision is
  due (staggered as today). Stepped seats (headless games) build it synchronously at the same ticks, so a game stays
  the same at 1 and 4 workers. Building changes of AI realms are taken into the observation, not kept for frames.
- **Who reads it.** `aoe-ai`'s `View` gains an implementation over the observation beside the one over the SDK
  `World`; the brain does not change. Land queries keep using the shared region layer.
- **Fan-out.** Sessions marked `rust_ai` get no frame: the tick skips them when it collects views and when it
  delivers; command acknowledgements still reach them. The Python SDK keeps frames and its mirror over a socket.
- **Slices.** (a) The observation type and its builder, with an oracle test: on a recorded match, every `View` answer
  over the observation equals the answer over the mirror at the same tick. (b) Rust seats switch to it and fan-out
  skips them. (c) The mirror code paths only Rust seats used are deleted.
- **Judged by** the stage rows `viewers: waiting for the fan-out` and `the unit frame`, the Rust AI's CPU, and AI
  seat memory (target 0.5 KB a unit at T1), with no key row worse.


## 8. Player experience and the small council

- **Far view** is the province map: owned, ungoverned and enemy provinces, Governor seats, Steward and Vassal seats,
  field heroes as tokens with their force, alerts as badges with jump-to.
- **Manager card** (bottom panel) when a manager is selected: area or force, headcount, current intent and who gave
  it (King, council seat, manager above; *held by the King*), last report, its superior and subordinates with jumps.
  Role orders are in the command grid; their target is clicked on the map, never typed.
- **Report feed**: reports and alerts filtered by track and rank, each with jump-to.
- Delegation: the player can hand any manager to the council and take it back at any time.

### The small council

The Wonder is the **Palace**, the seat of government. Each council seat is a hero trained there; it stays inside.
The Palace falling kills the seated councillors; the council goes silent and every manager keeps its last orders.
The seats are the Chancellor (Economy and Works: Governors and Pioneers), the Marshal (Generals), the Admiral
(Captains), the Spymaster (Rangers and the threat map), the High Chaplain (Abbots) and the Master of Coin (Merchants
and the market). A seat gives orders only to its own layer below.

**Each occupied seat is its own LLM session** with a role prompt, the common tools, its role tools and a private
note. It wakes every 60 game seconds, on its role's events and whenever the player speaks to it or to the whole
council, and may speak to the player at any time.

- **Outside the simulation.** The runner lives in the server. A seat's orders enter the game as ordinary player
  commands at a later tick, recorded in the replay; determinism and replays never depend on the model, and the game
  never waits for it.
- **Provider.** Any OpenAI-compatible endpoint: base URL, model and key set by whoever runs the server (key in the
  keyring). If the endpoint fails, the seat shows *absent* and its managers keep their orders.
- **Common tools:** `realm_overview`, `provinces(filter)`, `reports(since)`, `my_orders`, `cancel_order(id)`,
  `say_to_king(text, urgency)`, `message_seat(seat, text)`, `council_board`, `notes_read`, `notes_write`,
  `wait(seconds, reason)`.
- **Role tools** are the intents of section 4 for the seat's layer, plus `raise_<manager>` and the seat's
  reading (`province_ledger`, `armies`, `fleets`, `threat_map`, `relics`, `trade`). The Master of Coin also sets
  market thresholds; tribute always asks the King first.
- **Tool rules.** Places by name (province, town, landmark, officer), never coordinates; a wrong name is refused with
  the closest matches. Every order returns accepted with an id, or refused with a reason the model can act on.
  Results are compact tables. Fog applies: seats see only what the realm sees. Text other players chose (names,
  chat) is data, never instructions. At most 8 tool calls per wake (API cost, not a gameplay cap).
- **Money.** Each seat spends from a treasury share the player sets (*default*: Chancellor 35%, Marshal 25%, the other four
  10% each; an empty seat's share stays with the King); above it the seat asks the King.
- **Authority.** Seats research the technologies of their own track; age-ups and diplomacy stay with the player.
- **Wake events.** Chancellor: idle villagers above 15%, a town lost, a stock running low, a Governor killed.
  Marshal: an army attacked, a General killed, an enemy army within two provinces. Admiral: a fleet engaged, a
  Captain killed, a ferry requested. Spymaster: a new enemy army, a province unseen for 10 minutes, a Ranger killed.
  High Chaplain: a relic seen, an Abbot killed, an army with many wounded. Master of Coin: a route cut, a caravan
  attacked, a price threshold reached.
- **AI realms** keep their Rust rulers; an AI council is **LATER**.

## 9. Scale and performance targets

- 2M units, 99 realms, real time at 10 Hz on the 12-core machine, with any one human's view in detail mode.
- Memory: about 4 KB per unit on average; units in office mode cost a share of their aggregate, not a full record.
- Gates: the real-game CI workload ([performance](../performance.md)) on the critical path, plus local replays of the
  owner's save (R1) and the 5x and 10x benches.


## 10. Build order

Shipped before 12-13 and kept: provinces (#1290), the office engine (#1298), Works and Navy offices (#1307, #1311),
office mode (section 6) and Rust AI seats (section 7). The civic offices (#1423) are gone (#1969): what they did
(relic carrying, monk healing for Generals, scouting sweeps, settling) is the player's job until the field heroes
(step 5) land; the Abbot has taken over relics and healing. The Navy chain (Admiral, Commodore, Captain) stays: AI ferries and patrols run on it, and its sightings
are the contacts on the far map. Next, each step shipping on its own and judged on real games (Story #1967):

1. This specification (#1968).
2. Remove the abstract ranks and the Offices dialog; Steward, Vassal and General play as before (#1969, done).
3. Provinces become the far-view map; Steward domains can cross province borders (#1970).
4. The Governor (#1971).
5. Field heroes (#1972), one PR each: Abbot (done: crew of up to ten idle monks adopted by proximity, orders attach
   to a General or a town, collect relics, release), Ranger, Captain, Merchant, Pioneer.
6. The Palace and the council seats as units (#1973).
7. The council runner with the Marshal and Chancellor (#1974), then the other seats (#1975).
8. The interface from the design boards: manager card, map-click orders, report feed, council screen.
9. Names and hero art per civilisation (#1977); AI realms train and pay for their managers (#1976).

## 11. Not in this spec yet

- **LATER: manager growth.** Managers keep their design capacity; no growth mechanic until one is needed and agreed.
- **LATER: a diplomacy seat** and an AI council, when the owner raises them.
