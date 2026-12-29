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
| F6 | Roads, walls & bridges | Known roads, walls, gates and bridges |
| F7 | Buildings | Settlements and building plots |
| F9 | Provinces | Borders, names and holders, on explored ground only; your colour, paler and marked "no Governor" while none sits there |

The Threats layer keeps enemies that left sight on the map for two minutes, as
faded armies with a dashed ring where they were last seen. Units last seen in
the viewport are listed by type: the four largest groups and a remaining unit
count. A contact leaves the report when it reappears, is seen dead, or expires.
Only a man who drops out of sight on ground the detailed stream covers is
remembered: one the camera leaves behind is still counted by the minimap report.
With the fog off nothing is a last sighting.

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
Plain F1–F7 and F9 still control layers. H uses the existing main-base command.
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
