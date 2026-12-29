# Live game administration

Set `AOE_MATCH_TOKEN` when starting the server (including `make dev`). Every
endpoint below requires it on every request: a program sends the header
`x-aoeworld-admin-token`, a browser the cookie of the
[admin panel](#the-admin-panel). An absent, wrong, or unconfigured secret returns
HTTP 403. Player/AI seat tokens do not
permit administration. These endpoints observe or change the currently active
match, including a match started from the skirmish menu. They never return seat
tokens. Use a private local connection when sending the admin secret.

For example, use your own dev port and obtain the secret through the normal
credential setup described in [credentials](credentials.md). In a shell with
`AOE_ADMIN_URL` set to your server and the secret available as `AOE_MATCH_TOKEN`:

```sh
curl -fsS -H "x-aoeworld-admin-token: $AOE_MATCH_TOKEN" "$AOE_ADMIN_URL/admin/match"
curl -fsS -H "x-aoeworld-admin-token: $AOE_MATCH_TOKEN" "$AOE_ADMIN_URL/admin/match/players/1?offset=0&limit=100"
curl -fsS -H "x-aoeworld-admin-token: $AOE_MATCH_TOKEN" "$AOE_ADMIN_URL/admin/perf"
```

## The admin panel

In live games with a human seat, the fog-free map at unit zoom makes the
visible area watched, within the same 512 × 512 tile limit as a player camera.
Units there move and work in full detail. Only the admin sees through fog.
Leaving the area releases it after the usual grace period. In a live AI-only game a spectator's admitted close view also wakes the
units it sees. The overview and a player-specific admin view add no watched
area. A replay uses only its recorded views. The nightly film reopens saves
in a separate arena where the camera can watch the fighting.

*Admin panel* in the game menu or the main menu opens `/admin/` in the same tab,
in place of the game: a second full game page beside the first would hold the
whole match twice. The seat's realm goes on, and *Back to my game* returns to it.
The buttons show only on a server that has a secret.

The panel opens **The Overseer**. Use **World** for the map, **War** for
fighting, **Economy** for production, **Realms** for individual players
and **Machine** for server performance. Pick a moment on the timeline to
compare views at the same time. **Map without fog** opens the spectator
map. Use **Back to my game** to return to your seat.

The page asks for the secret once. `POST /admin/session` with `{"secret": …}`
answers with a cookie that no script can read (`HttpOnly`, `SameSite=Strict`, 90
days); its value is derived from the secret, which cannot be had from it. A new
secret on the server ends every cookie. Nothing slows down
guessing, so take a long random one. `GET /admin/session` says `{"configured", "access", "watch"}`, `DELETE` forgets the
access of this browser. The cookie also opens the map without fog
([watching](spectator.md)), the clock (`/match/pause`, `/match/speed`) and every
endpoint here.

What the panel draws comes from the record of the match. It is saved and loaded
with the game. Times are reference ticks, `hz` of them a second; `from` and
`until` limit every answer; what is counted "since the beginning" stays so.

| Path | Answer |
| --- | --- |
| `/admin/history?fields=a,b&points=120` | Every realm's figures through time, at most 256 `points`; `fields` are `food wood gold stone` (stock), `population population_cap villagers infantry ranged cavalry siege support army_value tiles land_ppm kills losses` (both since the beginning), `villager_minutes` (worked since the point before), and `food_rate wood_rate gold_rate stone_rate`, brought home a minute. |
| `/admin/minutes?points=120` | One record a minute of each realm: age, score, worth lost and destroyed since the record before, kills and losses since the beginning, units and buildings by kind (a number in `unit_kinds`, `building_kinds`), villagers by work (food, wood, gold, stone, building, idle, other), and to whom it surrendered. `fields=work` tells only what is named. |
| `/admin/land` | Each change of a province's holder as `[tick, province, holder or null]`: the realm whose Governor alone sits there, else the one with the most finished buildings. Who held it before `from` is told at `from`. |
| `/admin/encounters` | Who killed whom: `[killer, victim, units, of them aboard]`. With `step=12000` each pair ends with `[[step, units], …]`, the kills of each ten minutes, empty ones left out. |
| `/admin/battles?top=50&least=20` | The costliest fights with place, time and each side's losses, and those `running`. Deaths within the same or a neighbouring square of 48 tiles, with no pause over a minute, are one fight. |
| `/admin/events` | Ages reached, realms that gave up, and between two realms alliance, truce (both hold back) and declared war, to the minute. `before: true` marks what already was so when a game under way was first recorded. |
| `/admin/machine` | The [telemetry](#match-telemetry) rows of server and page. |

A save holds the minutes finished before it; the deaths of the minute in which
it was made are missing from `value_lost`, `value_destroyed` and the fights.

## The match

`GET /admin/match` returns:

- `tick`, `fog_disabled` (the match was created without fog), and `players` sorted by player id.
- Each player's `id`, `kind` (`human` or `ai`, from its seat), `status` and `age`.
  A defeated player is `eliminated` even if troops remain. A realm with a
  living King, other living units or buildings is otherwise `alive`.
- Each player's `crown` gives the King and his capital or the deadline for exile in simulation ticks.
- `conquests` lists [realm events](hierarchy/conquest.md) in settlement order. Divide
  `tick` by `conquest_tick_hz` for elapsed game seconds.
- `population` (living units except the King), counts by kind in `units` (`unit_names` gives the
  name of each that only the seat's civilisation has) and `buildings` (including foundations, excluding corpses), and `resources`
  (`food`, `wood`, `gold`, `stone`).
- For each AI seat, `level` (`light`, `middle`, `heavy`, or `null` when it was
  given none), and `ai` and `ai_name`, the AI that plays it (`default` is today's
  AI; [levels](ai-league.md#levels-on-the-new-game-screen)). A person's seat has none.
- `town_centers`, and `army` with `size` and `centroid` (`null` for no army).
  Army includes scouts and military units; villagers and fishing ships are
  excluded. All positions use game tiles, including fractional coordinates.
- `activity`, the most common living unit activity: `gathering`, `building`,
  `idle`, `attacking`, or `marching`. Gathering includes farming, fishing,
  hunting, shepherding and returning loads. Attack orders include their
  approach march. Other moving/planning units count as marching. Ties follow
  that listed order; an empty player is idle.
- Lifetime combat `kills` and `losses` (units and buildings). Counters survive
  corpse cleanup; wildlife targets and cancellation are excluded. Wildlife
  attacks on player units count as hits/losses without player kill credit. Projectile kills
  remain attributed to the firing player even if the attacker has died.
- `combat_per_minute`: `melee_hits`, `ranged_hits`, `deaths`, counted on actual
  impacts on player units/buildings over the trailing sixty **simulation**
  seconds. Launches, absent targets and damage to wildlife do not count.

Summaries are computed on request with one unit/building scan. Combat adds
small counters only when damage resolves, with bounded recent tick buckets;
there is no per-tick summary scan or retained entity history.

`GET /admin/match/players/{id}` returns `id`, `tick`, `offset`, `limit`, `total`,
`next_offset` (`null` at the end), and an `entities` array. Each record has `id`,
`category` (`unit` or `building`), `kind`, tile `position`, and `task` (unit task
or building construction state). Only living entities are included. Default
limit is 100; valid limits are 1–500, otherwise HTTP 400. Unknown players return
404. The limit applies to both categories together. Ordering is unit storage
order followed by building id order; entity changes can move page boundaries
between requests, so compare `tick` and refresh if you need a coherent snapshot.
Only the requested page's records are serialized.

`GET /admin/perf` summarizes the last sixty wall-clock seconds, at most 1,200
completed ticks. See [performance](performance.md) for units, window semantics,
phase overlap, memory limits and the client overlay. Existing `GET /match/stats`
remains available for raw timing rows using the same secret.

Both show each phase under its name in
`crates/server/src/gameplay_match/stats/phases.rs`. A tick phase whose name is not
in that list is summed into `other`, so its time is not lost; a value above zero
means a name to add. Spans nested in a listed phase are either listed too or left
out, never in `other`. The `rust_ai` section reports completed decisions
and their worker CPU time. Its tick-thread `feed`, `chunk_waits`, `join` and
`settle` report zero because the live tick does none of that work. The
`sessions` phase still measures the shared session intake and view locks.
The `slow gameplay tick` log line shows the same phases, omitting zeros.
Its `land_searched` counts the land regions that tick read to find out whether
places are connected; thousands of them explain a slow `steward_economy`.

A resumed skirmish shows where its restore went, on its `skirmish match created`
log line only. `restore_us` is the whole restore of the save into the built world,
in microseconds; `restore_phases_us` splits it into `resources`, `explored`,
`buildings`, `units`, `fog_and_vision`, `jobs_and_orders` and `rest`, which is what
the six others leave of the whole. Building the map and warming up navigation are
in the line's `seconds`, not in the restore. A new match has neither field.

## Match telemetry

The owner build started by `make dev` appends client and server records to
`local-assets/map-packages/matches/<world_id>/telemetry.jsonl` while playing.
Restarting or resuming a game starts a separate log for the new world.
`GET /admin/match` includes `telemetry.world_id`, the latest completed server
minute (or `null` before the first one), and recent client reports. The
server minute counts completed ticks over wall time, including pauses, and
records the last observed unit count and existing phase-time quantiles.
`memory` is the server process's memory in bytes, what of it is swapped out, and
the machine's free and total memory; `processor` the cores that the process and
the whole machine kept busy in that minute. `rust_ai` records the existing cumulative in-process AI counter summary.
Hardware instruction counts are available there when the live AI counter
is enabled by the host. Detailed simulation instruction counts come from
the saved-replay profiler.

`POST /client/perf` requires a human resume token and caps each report at 4 KiB.
Its `sequence` pairs a monotonic client number with a random page suffix.
The server excludes tokens from logs, returns 409 for a sequence already
recorded for that seat, and allows four attempts per seat in a rolling minute.
Browsers retain the report and retry after a 429 or a temporary delivery failure.

Run the summary from the repository root of the checkout you play from.

```sh
make match-telemetry                     # every game recorded here, newest first
make match-telemetry MATCH_TELEMETRY=local-assets/map-packages/matches/WORLD_ID/telemetry.jsonl
```

Without `MATCH_TELEMETRY` it reads every `telemetry.jsonl` under
`local-assets/map-packages/matches` and prints, for each game, the frames of the
whole match (p99, worst, frames over 50 and 100 ms, still and panning) beside its
windows. These are the frame reports of the owner's own games (#1109 step 8): they
stay on the machine that played them, and CI never reads them.
For one file, the command prints JSON for each ten-minute window on the match clock.
It divides completed ticks by observed server seconds and uses the last
server unit count. It assigns browser reports by server receipt time and
pools their histograms separately for still and panning intervals. Pooled p99
uses the nearest-rank histogram bucket's upper edge, capped by the observed
maximum. Maxima and long-frame counts remain exact. A missing server sample
or empty client group produces null values for its rate or percentiles.

## Browser stop reports

The game page sends a stop report to `POST /client/stop` for traps,
allocation failures, unhandled errors and graphics failures. The report
consists of fixed reason and renderer labels. The server records them
with the current world under `browser game client stopped`. Reports
from pages that fail before joining a match share a separate rate limit.
The controller token authenticates and rate-limits reports from a seat.

The browser watchdog reports if a visible client's frame loop makes no
progress for 15 seconds, with a 60-second allowance for startup. Its
worker receives watchdog timing and report metadata. Gameplay, WASM and
rendering run on the main thread. The worker can report if that thread
blocks, and the compositor can reveal a warning where it continues to
paint. Hidden tabs and page navigation suspend the deadline. The WebGL2
renderer also reports when outstanding draws complete no work for 60
seconds. If the browser terminates the content process, the browser's
crash screen takes over and reporting ends with the page.
