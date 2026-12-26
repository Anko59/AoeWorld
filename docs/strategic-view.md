# Strategic play

Below sprite zoom, a General has a selectable army token with its authoritative
soldier count, actual unit mix, stance and current state. An arrow follows its
first reported movement destination. Click selects without changing zoom and
opens the ordinary Captain/Trainer panel. Right-click ground uses the ordinary
orders, including Ctrl for waypoints and Alt to move the General alone. Enemy
armies show as army symbols and never reveal who leads them.
Other actor clusters still zoom into their location. Returning to sprite zoom
hides tokens and restores ordinary selection and rendering.

The on-screen layer buttons also accept one key while the strategic view is
active. Dialogs and editable controls retain their keys.
The developer timing overlay uses F8 here and retains F3 at sprite zoom.

| Key | Layer | Available data |
| --- | --- | --- |
| F1 | Ownership | One filled area per realm in its player colour, building plots, and the selected manager's domain |
| F2 | Armies | Army tokens and unit clusters |
| F3 | Economy | Steward cards and their Town Center domains |
| F4 | Threats | Historical unit sightings, grouped by type, for two minutes |
| F5 | Resources | Discovered deposits, retained across camera subscriptions and terrain eviction |
| F6 | Roads & bridges | Known bridges; road-network data is unavailable |
| F7 | Buildings | Settlements and building plots |
| F9 | Provinces | Borders, names and holders, on explored ground only; your colour, paler and marked "no Governor" while none sits there |

The Threats layer keeps enemies that left sight on the map for two minutes, as
faded armies with a dashed ring where they were last seen. Units last seen in
the viewport are listed by type: the four largest groups and a remaining unit
count. A contact leaves the report when it reappears, is seen dead, or expires.
Only a man who drops out of sight on ground the detailed stream covers is
remembered: one the camera leaves behind is still counted by the minimap report.
With the fog off nothing is a last sighting.

## One grouping rule

Everything drawn on the land follows one rule (`landscape/layout/group.js`):
symbols of one layer and one side that would stand closer on screen than the
layer's reach are one symbol, and it carries the sum of what it stands for.
Reach is a distance in CSS pixels, so zooming out merges and zooming in splits.
Nothing is dropped, capped or hidden to make room. The layers are settlements,
fights, armies, managers, workers and resources; `REACH` holds their distances.
Your own men, allied men, enemies and last seen men never share a symbol.

Groups change at fixed zoom steps (25% apart) and when the data or the 400 px
block under the camera changes, at most four times per second for units. The
crowd is first counted in map cells, so the cost follows the area in view and
not the number of units. All groups are then placed together on the plane of
the map, the most important first (`layout/arrange.js`): a symbol that would
cover another moves beside it, and a line ties it to its ground when it moved
far. Panning only moves the camera over that plane. Menus never move or hide a
symbol; only names are kept out from under the panels that are really there.

A report outside the screen has a marker on the line from the middle of the screen
to its place, as far out as the panels leave room. Markers that would cover each
other are one marker that names all of its reports, and so are pins (`web/navigation/reports/edges.js`).

The far view draws one area per realm (`crates/client/src/strategic/areas.rs`): the
land held by its buildings and, for the viewer, the walking zones of all Stewards
and Vassals together. Gaps up to 32 tiles are joined, enclosed holes that
then measure up to 16,000 tiles are filled, and scraps of a zone under 600 tiles without a building are left
out, so no border separates two managers of one player. The area never covers land
another realm holds. Selecting a Town Center or Castle adds the exact walking zone
its manager works in, in gold. Realms wear the colour of their units.

Steward cards select the same Town Center as near zoom. They show the server's
managed/resident counts and growth wait reason, plus observed food, wood, gold,
stone jobs and idle workers identified by their authoritative manager. Job
counts describe the current authorized unit stream; they are not an invented
global census. A question mark means the report is unavailable. An ungarrisoned
Steward's domain is inactive. Selecting its Town Center opens its resource weights, cap and training controls.

Armies stand at their own ground anywhere on the map, whoever they belong to. The
detailed unit stream covers at most 512 tiles around the camera, so the server's
minimap report also counts every foreign man you can see now, in 256ths of the
map with the commonest unit of each cell. The far view uses it outside the
detailed stream.

## Work bounds

The existing server stream bounds unit and building residency and includes own
economy units outside the camera region. Enemy presentation additionally checks
current fog visibility. New summaries are built at the four-Hz HUD cadence, never
by scanning all players on every animation frame. The client forwards numeric
records; JavaScript aggregates worker jobs and order destinations to conserve
WASM space. Territory geometry and unchanged DOM content are cached.

Presentation reads at most 256 General records, 64 Town Center records and 256
bridge records. Unit sightings use the authorized stream with a two-minute
retention window. The strategic scene retains one terrain raster and fog plane. The cartographic
surface is baked once per map, capped at 1,024² RGBA pixels (4 MiB), from the
server's measured terrain classes (64² first, then up to 512²) and DEM-derived relief shades. The bake interpolates colour and shade together, with replicated
edge samples for the blur.

Closer views add detail over that raster in six steps: squares of 130² samples
from `/maps/{hash}/ground/{level}/{x}/{y}`, sixteen tiles per sample down to one,
then single trees and shores from the same finest squares
(`web/navigation/landscape/ground/`). The server counts the trees, water and
rock of each sample in the prepared map; a map still being prepared answers 503
and the raster stays. Squares of up to four tiles per sample also tell the kind
of open land at every second sample, by the rule and in the classes of the raster:
the same patches of grass, dry grass and bare soil that the detailed view draws. Each step fades in over the one before as the camera comes
closer. After a jump a step four times coarser is loaded first, so the view is never
half blurred. The browser asks for a square once, paints for a few milliseconds per frame and keeps at most
72 MiB of squares. The client tells the far view which trees the viewer knows to
be felled and which the match placed around the starts, as changes only
(`crates/client/src/resource_state/felled.rs`). Placed trees stand like all
others; felled ones show as the brown forest floor of the
detailed view, with some stumps in the closest step. A coarse square with only a
few newly felled trees repaints less often than a close one, since they hardly
show there.

Water and
forests retain those measured classes; fields and grazing retain the generator's
historical land-use classifications. Soil alone never becomes farmland. No
heights, cities, road connections or political boundaries are invented.

At most 2,048 authorized building footprints feed farm plots, owner-coloured plot
borders and 192 retained settlement symbols. Plot paths are batched by owner
colour and rebuilt only when the HUD records change. An explicit owned flag gives your settlement symbols a bright ring and priority;
colour never establishes ownership. Capital/Castle symbols take priority
when icons share a screen cell. Places are the pack's building art, never
invented glyphs: while a sprite bakes the building portrait of the bottom panel stands in. Enemy buildings require explored terrain; the server's authorized
building stream remains the source. The legend gives a scale along a world tile
axis. Empty near-view command/selection compartments make room for land; selecting
an entity still opens its ordinary controls. `data-frame-ms` measures strategic
CPU drawing; `data-terrain-build-ms` measures the one-time cartographic bake.
Driver/compositor memory and time are additional.

Zooming does not
request detailed terrain for the whole map. While it covers the detailed scene,
the retained renderer canvas is transparent but remains the input surface. The
strategic cover is removed only after a complete near frame is presented,
including when terrain or art delays that replacement. While detail is loading,
the terrain and fog stay aligned to the requested camera without strategic
symbols. The preview does not declare the detailed view ready. Loaded terrain
meshes stay drawable across zoom steps and are refined after the wheel settles.
Camera controls stay active during the preview. Picking and placement resume
with the detailed scene, when they can use the ground shown under the pointer.
Within the detailed view, ready ground remains playable while neighboring
chunks stream. A jump with no drawable ground uses the landscape until a
detailed frame can replace it.

Resource discovery retains exact resource IDs in the browser. Known living nodes
under explored ground are counted by kind in map cells of 8 and 32 tiles, so a
forest stands for the same amount at every zoom. Depleted IDs leave the count. A
camera move neither clears known deposits nor reveals unscouted ones. World
replacement clears the cache.

The camera focus can move outside the world, keeping map edges inspectable.
Zoom preserves the ground under the pointer even when that requires an outside
focus. Only the visible tile request is clipped to the map bounds.

## Kingdom cockpit

The far view has an original-art kingdom panel with held resources,
population used/cap, recent credited deliveries, held tile area and map share, and
living owned military/support units by type, including embarked/garrisoned units and
commanders. Villagers, Fishing Ships, trade units, unarmed transports, Stewards and Vassals are excluded from the army.
The General token counts its soldiers; the kingdom total also counts the
General himself. A missing economic report is shown as `?`.

Collection numbers are actual deposits in the simulation's twelve live
five-second buckets (55–60 seconds), without extrapolation. Spending, trade,
refunds and stock edits do not count as collection.

Land held is a deterministic union of integer tile discs around completed,
living buildings: Town Center 12 tiles, Castle 16, Watch Tower 8, Outpost 6,
Farm 2, walls/gates 1, other buildings 4; bridges claim nothing. Discs clip to map
bounds. Overlapping claims go to the nearest source centre; equal distances tie
by player ID, so each tile has one owner. The denominator is the whole map
rectangle, including water tiles within claims. This report does not change work
allocation, pathing or combat rules.

The simulation rebuilds sparse row runs at most once per simulation second,
without scanning units or the whole map; unchanged source lists reuse the
ownership raster. Each player receives their own exact area and millionths of
map area. Boundary runs use last-seen enemy buildings and the viewer's own
current buildings, then intersect that viewer's explored tiles. Hidden
enemy construction, destruction and private administrators never update this
remembered view. Enemy administrator domains are private and are not inferred.
New exploration and lost claims appear by the next report second. At most 8,192
coalesced runs travel in a separate Holdings frame, on change at the one-second
cadence or at subscribe/resync. Stockpile deltas carry only area scalars. Land
that exceeds the bound is sent on the finest power-of-two grid that fits (the
frame's `cell`, tiles per side): each cell goes to the player holding most of
it, and a cockpit note says the boundary is coarse; no rows are left out and
area totals remain exact. Fog-mode changes reclip
immediately.

The cockpit is an icon rail (Build, Train, Research, Trade, Stats) that opens
one iron-framed drawer; collapsing leaves only the rail, and keyboard layer
shortcuts keep working. The three Stats views share the parchment frame.

- **Economy** shows stockpile, credited deliveries per minute, used population
  and cap, villagers, and credited resources per villager-minute. Villager time
  includes sheltered and embarked villagers. A zero denominator gives no rate.
- **Military** shows replacement cost by resource, their unweighted total, and
  living army composition. Unit losses include wildlife and cargo deaths.
  Voluntary removals have their own series. Pick an encountered realm to see
  observed kills and losses by stance at the time of each death.
- **Territory** shows exact held tiles and share of the full map rectangle. The
  ownership rules and denominator above apply to every sample.

Choose the last 2, 5, 10, 20 or 60 simulation minutes, or all recorded time.
Drag across a chart to zoom all charts to that interval. The Zoom in button
zooms around the centre and Reset zoom returns to the selected live window.
Each history bucket contributes its end reading. A weighted average smooths
nearby gauge and rate readings where the history is continuous. Cumulative
counts and the endpoints of each recorded run keep their exact readings.
Rates use actual deliveries and time. Shaded spans indicate missing history.

The server publishes an initial sample, a sample every five simulation seconds
and a final partial interval. Deaths, deposits and villager-count changes
update counters as they occur. A bounded queue feeds the journal writer outside
the tick loop. Saving seals a journal prefix and saves its cursor with the
counters. The save owns its adjacent `.statistics` directory. Restoring an
earlier save starts a new journal and retains its own links to the sealed
files. Deleting a save releases its links. A save moved without its
statistics directory starts reporting at the restored tick.

The drawer requests only the open view and subscribes to its tail while
visible. Each player receives their own realm's data and witnessed encounters.
Enemy stocks, army value and land are private. A concealed attacker or
passenger can affect a realm's own losses without disclosing the hidden
opponent details. The session layout is keyed by a digest of the resume
identity so reconnecting restores the selected drawer.

Research lists every technology that has a building able to teach it and is not
yet researched; Rust reports one availability code and one candidate building per
technology (bounded by the technology table, not the building count) and the
order names that building. Layer toggles and view jumps sit in a right dock as
icon buttons with key caps. Places are the pack's own building sprites (`landscape/sprites.js`
cuts one composite per kind from the atlas, tinted with the owner colour) on a modest owner-coloured
base, at least a fixed on-screen width and true size once zoomed in. One strong symbol stands for
a neighbourhood. Above 5% zoom, a Town Center outranks a Castle and
overlapping buildings fold into a count. At 5% and below, connected settlements
take one symbol each, with 92, 58 and 30 pixel widths for capitals, cities and
towns. Villages become dots, except isolated fortified sites at marker zoom.
Each says how many buildings it stands for. Settlements that meet share a symbol
with the sum of their buildings; its ring is split among the owners.

An army bubble grows with its men, 24 + 2.2 sqrt(men) pixels across up to 100
men (46), then 14 more per doubling. It wears a ring in its owners' colours, one
portrait, the unit its largest owner has most of, and the total below. Workers
and trade are small dashed medallions on the Economy layer; they never enter
battle counts. A foreign army of 200 men names its realm where there is room. A
hostile group inside the circle around one of your settlements gets a red glow
and dashed ring. Contact between two realms is a fight at any size when they are
of different alliance networks (the scoreboard's team; allies never fight) and a
soldier is hitting a foe within 12 tiles (the actor tag's blows bit); the fight
gathers the men within 24 tiles: crossed swords with both alliance sides' counts, a small disc under 15 men and the
larger badge above.

Governors, Stewards, Vassals and your Generals are one layer. A manager alone
wears a card: the Governor's Stewards and the province's income of the last
minute, the Steward's workers and jobs, the Vassal's current work, the General's
men and order. Managers that stand close share one card with a portrait, a count
per role and the summed workers, idle and jobs of its Stewards; clicking it goes
there, where they split, or selects the building they all sit in.

Wood, gold, stone, food and fish each group on their own, with the resource
icon of the top bar and the number of nodes.

A realm name appears once, at
its visible capital or strongest visible city or town. Other settlements
have no names in the site data. Provinces use their own names. At continent
zoom or when no settlement label fits, the land layer names realms in order
of scoreboard points wherever the visible area can hold the name. Stronger
realms get larger type and the top three get a star. The HUD refreshes
groups on actor changes at most four times per second. Camera animation
reprojects cached groups. The ownership layer retains a viewport with a
64-pixel margin and a quarter-resolution glow mask. Panning past the margin,
zooming, resizing or changing holdings rebuilds the layer.
Owned General tokens use their dominant kind when the
authorized stream contains their complete reported army, and other General
tokens show the General's own portrait.

## Market from the far view

Trade lists wood, food and stone with their current prices. Quantities are typed
or taken from chips (1k, 10k, 100k, quarter, half, all of the stock or of the
gold that can be spent). A bulk order is exactly the same lots as pressing the
single trade button repeatedly: lots of 100 units, each lot priced at the price
the previous lot left (buying costs price +30 %, selling pays price -30 %, 15 %
each with Guilds, every lot moves the price 3 gold, clamped to 20..9999), stopping at the first lot the
stockpile cannot pay for. One order carries up to 20,000 lots (2,000,000 units).
A large sale therefore walks the price down to its floor: the panel quotes lots,
average gold per lot and the final price before sending, using the same rules.

## Saved views and jumps

At far zoom, Ctrl+F1–F4 save the camera position and zoom for this world;
Shift+F1–F4 recall them. On-screen slot buttons recall a saved view (an empty slot saves).
Plain F1–F6 still control layers. H uses the existing main-base command.
End jumps to the largest reported owned General army (soldier count, then
lowest General ID). Space jumps to the newest alert, at any zoom: the first blow
of the latest battle that the minimap marked with a star
([village interface](village-interface.md)). Further blows of a battle are no new
alert. Space also works under the whole map, but does not jump while a button has
the focus: it presses that button. These jumps preserve zoom; a saved view restores zoom.
Missing targets stay disabled. Bookmarks and alerts clear when the world resets
and when the client connects again.
Typing in a form or opening a dialog suppresses these shortcuts.

The alert and the selected unit or General show the active fight. A reported
hostile impact starts a fight and subsequent impacts within 24 tiles of its
first blow keep it active. It expires after 30 quiet simulation seconds.
The split includes military units nearby and civilians that took or dealt
hits and are still nearby. It uses living units' current replacement value plus observed
losses, and current HP over the combined maximum HP of the living and lost
participants. Value is the unweighted sum of resources. Enemy numbers cover
visible units and observed losses. Enemy costs use standard prices independent of research.

## Units here

In the far-view training form a player raises an army. He writes any number of
men, clicks the units it is made of and gives each its parts of the whole: 3, 2
and 1 are half, a third and a sixth. The browser keeps the number and the mix for the
next time. The form shows the men of each kind, the price, the food they
eat a minute and how long the food in stock lasts once the army is paid and
stands, everybody else's food included and income left out. "Set the place" and a
click on the ground choose where the army gathers; Esc, right-click, leaving far
zoom or losing focus cancels that click.

The rules are the server's (`economy/training/army.rs`). An order keeps up to
five men in the queue of each producer, the nearest to the place first, and is
filled again every second, always with the kind that is furthest behind its share. Men
are paid for as they are queued. An order larger than the queues, the
stock or the houses waits, says for what, and goes on by itself until it is
complete or cancelled. Cancelling pays back what stands in the queues and keeps
the trained men; a man taken out of a queue by hand is wanted no more, and men
lost with a building are ordered again elsewhere.

Only the men of the order go to its place. The producers' rally points and the
entries others put in their queues stay as they were. Free Generals, the nearest
first, lead the men and gather there with them; without one the men stand around
the place. Orders are kept with the match and its saves. The form lists every
open order with its progress, and a flag on the far view shows it at the place.

The authoritative census is initialized on demand and then maintained by unit
births, deaths, upgrades and garrison transfers. Reports reuse it across ticks;
with fog enabled, only connected viewers receive their own player report.
`make perf-census-instructions` counts the serial report kernel over 20 calls
with 100,000 units, 1,000 economy players and zero, one or 1,000 viewers. Setup,
the initial census, simulation advancement and transport are outside the count.

## Building from the cockpit

At far zoom, choose a building in the kingdom panel, press Build here and
choose its site. The ordinary footprint, exploration, terrain, age, resource
and prerequisite checks apply, including wall and bridge spans. Only chunks
under the proposed site load at far zoom. Red footprints explain a blocked or
unavailable site; green is a local preview, not server acceptance.

Placing a site queues the foundation on the shared server construction queue,
the same one Vassal foundations use; no client picks villagers. The server
recruits builders within the site's reach: free idle workers first, then
Steward-managed gatherers, then the player's own nearby gatherers (within 64
tiles). At most half of the player's villagers build at once and at most a
quarter are borrowed from gathering; a borrowed worker returns to its resource
when the foundation is done. Workers already building, fighting or hunting are
excluded. Ties use entity ID. No selection or zoom change is needed.
Feedback says Submitting until the ordinary server acknowledgement arrives.
Several builds can be pending at once (a shift-placed row sends one order per
site); each acknowledgement clears its own entry. A connection reset clears the
pending set and reports that the previous order was not confirmed; inspect the
sites before retrying. The Build here icon retains its DOM node across HUD
updates so a held pointer can complete its click. The client no longer keeps a
far-build budget of its own: the server admits human orders at 256 per second
with a burst of 1,024 (2,048 pending per connection, 16,384 server-wide), so a
placed row of 100 buildings is never refused.
Esc, right-click, focus loss and returning to near zoom cancel placement.

## First map arrival

The client first requests `/maps/{hash}/minimap/coarse`, a complete raster of
up to 64 samples per axis, then refines it through the ordinary minimap endpoint
at up to 512 samples. Both use the same composed surface, land-use and river
queries. They omit final resource and decorative objects, and loose rocks,
which change passability only, while preserving the shared exclusions that
determine canopy.
Native workers fill square blocks of at most 64 samples per side, each with its
own query memos and recent source pages, preserving row-major output. Fine
rasters share four threads and start in turn; a later one never pauses one that
has started. A coarse raster has one thread of its own, so fine rasters that
still compute in the background do not delay it.
Each raster retains its 30-second limit and shares the eight-entry cache (coarse and fine count separately).
A failed refinement keeps the coarse terrain visible and retries the fine map.
World replacement cancels both stages and clears their images and timing data.
`data-coarse-ms` and `data-fine-ms` record arrival/draw time for the current load.

## First far view

The first zoom-out in each match pulls back from the village for 3.2 seconds,
reveals the wider land, then brings in the cockpit at 4.4 seconds. It completes
at 5.8 seconds. The already-presented village scales and fades over the strategic
plane; the detailed renderer remains retained without rebuilding a moving terrain view.
The transition never subscribes to detailed terrain across the whole map.
Skip or Esc completes the moment immediately. Pointer, wheel, keyboard input or
focus loss ends it and returns control at once. Direct far-view links and
reduced-motion preferences preserve the requested camera and show a brief title.
The simulation keeps running throughout. A session-stored digest of
the match resume identity prevents replay on reload or reconnect; a new match
can present again.

## Local verification

`tests/rendering/strategic/overlays.spec.ts` exercises identity, private-report
filtering, job aggregation, non-overlapping labels, resource pixels,
historical contacts, reset and layer controls.
`tests/rendering/strategic.play.spec.ts` checks General selection, marching
and the return to sprite zoom on the renderer projects.

`tests/rendering/strategic-capture.play.spec.ts` is an opt-in original-art proof
for this checkout's dev server on port 8153. The ignored file
`.cache/showcase/zoom.json` supplies `{"url":"http://127.0.0.1:8153/","mode":"general"}`;
`steward` captures the economy demo and `large` uses the locally prepared
8,000-tile Paris package named in `tests/proofs/strategic/large.ts`, with 99 real
AI opponents. Packages must be installed before starting the dev server. The
large proof stops its AI hosts in its cleanup path. Videos and source-backed
game assets remain outside Git. See the [local evidence record](scale/far-zoom-evidence.md) for actual
captures, measurements and limits.

The cockpit3 source-backed take uses `.cache/showcase/cockpit3.json` with
`{"url":"http://127.0.0.1:8155/","phase":"after"}` (or `before`). It records
original art on the 8,000 × 8,000 Paris package without socket, map, actor or art
mocks. Fog is explicitly disabled for this landscape inspection. Its moving
camera stays within the land during frame sampling. This new-game scene has
four real starting units and one Town Center, not a crowded RTS qualification.
