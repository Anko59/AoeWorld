# Roadmap

The single status-tracked list of what the owner asked for and what we agreed. Reconciled 2026-11-16 from issue 748
(body and comments to 11-14), issues 745 and 265, the owner-direction notes (playtests 10-26 to 11-15, roadmaps,
night and day briefs) and checked against `origin/dev` at `ec5bf2e15` (#857, 2026-11-14) and the pull request list.
`make roadmap` prints the open items and counts; `make roadmap-check` fails when a DONE row names no merged PR.

## How to read and keep it

- One row per distinct ask. Repeated asks are one row with "xN". Dates are 2026 (MM-DD).
- Status is the first word of the status cell: DONE (merged PR number required), PARTIAL (say what landed and what not),
  IN FLIGHT (named branch), PLANNED (agreed, not started), DROPPED (decision and date quoted), SUPERSEDED, UNVERIFIED
  (claimed done or open, no merge evidence either way).
- Open items are ordered by owner emphasis, most urgent first. Done and dropped items sit in the second table of a file.
- Update this file in the same change as every merge, drop and new owner ask. Never write DONE from a note alone.
- Areas: [gameplay](roadmap/gameplay.md), [movement](roadmap/movement.md), [AI](roadmap/ai.md),
  [scale](roadmap/scale.md), [hierarchy](roadmap/hierarchy.md), [UI](roadmap/ui.md), [map](roadmap/map.md),
  [harness](roadmap/harness.md), [caps to remove](roadmap/caps.md), [standing rules](roadmap/rules.md).

## Decisions blocking the 2M-unit target (owner to decide)

Owner 11-24: "priority goes to any decisions we still have to take that block the 2m units objective". Raised 11-24;
1, 3 and 4 decided 11-25, 2 and 5 still open; details and evidence in [scale](roadmap/scale.md).

1. **Unseen-unit fidelity: decided 11-25.** Unwatched territory is played by its offices as groups ([hierarchy
   spec](hierarchy/spec.md), section 6, office mode). Acceptance is plausibility on the 5x and 10x benches (kills within
   about 20%, stock within about 15% over five minutes), not the 0.10 parity bound. This replaces #978's off-screen
   design (its section 4.3, decision 5 and the parity bound); #978's rules, State comment and steps 6, 8 and 11 stay.
2. **Movement architecture past 500k.** The rewrite core was killed 11-14 (28,500 instructions per mover against a
   2,000 gate); "decided by Q6" was never decided. Without a direction, rungs 2-3 have no plan.
3. **Hierarchy engine: decided 11-25.** Specification agreed with the owner ([spec](hierarchy/spec.md),
   [hierarchy](roadmap/hierarchy.md)); build order in its section 10, provinces first.
4. **Memory per unit: target set 11-25.** 4 KB per unit (2M units in 14 GB with the OS and AIs). An earlier 5x bench measured
   7–8 KB per unit. #1075 saved about 240 MB of heap at 5x by boxing the planner.
   The headless Asia 11 replay at `0f1d08803` reached 16.1 KB of server RSS per unit after seating 99 Rust AIs.
   After 2,018 ticks it held 233,110 units at 17.6 KB RSS and 16.4 KB live heap per unit, measured with jemalloc.
   Packed route search records used 14.4 KB RSS and 13.0 KB live heap per unit at the same 230,212-unit seating checkpoint.
   The packed run used 17.1 KB RSS and 15.5 KB live heap per unit after 2,000 ticks with 232,919 units.
   The separate native-terrain run on the same baseline used 13.4 KB RSS and 12.6 KB live heap per unit at seating.
   After 2,023 ticks it held 233,097 units at 16.2 KB RSS and 14.9 KB live heap per unit. The encoded terrain cache held
   zero bytes throughout the headless run.
5. **Players and AI cost.** Python AIs cost about 47 ms CPU per decision (#942); 2M units with 99 AIs or with hundreds of
   players decides whether AI decisions move into Rust.

## Owner playtest 12-03: priorities

Build play28 (dev 0b58ffc84) continued the 12-02 Asia game from the upgraded asia-2 save (#1322). Saves asia-3 to asia-5
(save 52 / snapshot 58) are in `/home/anko/Work/evidence/game-2026-12-02-asia/saves-52-58`. Owner: "Most if not all of
what I said previous session still holds", so the 12-02 and 11-30 sections below stay open. Owner order: none given.
Items are grouped by area, with occlusion first because the owner wrote the most about it.

### Rendering and view

1. **Occlusion still broken for ground-like sprites** PARTLY DONE (#1343: corpses, rubble, shadows and collapses lie on the ground; forest soil and destroy-animation holes not yet checked in game). Unit-to-unit "looks good". Destroyed buildings, ruins,
   destroy animations, dying and dead units and rubble "often take top of the stack while they are mostly ground
   texture". The building destroy animation "takes top of the pile for no reason", hides things in front of it, "and
   has holes". Forest soil hides units standing on it ("weird z index mixup around tree bottoms"). Follows 11-30 occlusion.
2. **Click target attribution** DONE (#1368). "Trees intercept too many clicks". Without villagers selected, prefer units and
   buildings behind a tree. "Click target attribution is far from perfect in the whole game."
3. **Garrison and relic flags on buildings** DONE (#1369; Castle flag with real occupancy not yet filmed). They were "ugly and poorly placed compared to DE". Each building
   names its flag set in the DAT (the creatable `garrison_graphic`); the importer composes it at the DAT anchors and the world renderer
   draws it above an occupied building. The HTML overlay is gone.
4. **Far view after reload shows sea where there is land** DONE (#1361) (sometimes).
5. **Far-view bridges that are not straight point the wrong way** DONE (#1361).
6. **Wall orientation broken again** DONE (#1361) (regression).
7. **Frame rate, and far/close view transitions** IN FLIGHT (#1399: zoom-in no longer waits for terrain). "Frame rate isn't ideal, transitions far view close view can
   be difficult."

### Interface

8. **Training queue hidden in Town Centers** DONE (#1359). "I think it shows below the menu, I can't
   scroll." The queue gets its own full-height lane. In `asia-5` at 1920×1080, the queue moves up 134 px and all 15
   orders fit as 48 px tiles without scrolling.
9. **Building group training shows only 3 buildings per page** DONE (#1359). Pages use the rows and
   columns the panel can display, and the same mixed selection in `asia-5` shows four eligible queues on one page.
10. **Steward sliders back in the centre** DONE (#1359). "Space usage and bottom menu still doesn't
    look appealing" (12-02 item 6 continues). The controls move between the selection summary and the queue or report.
    The desktop menu uses larger labels and expands active queues to the minimap.

### Movement, combat and economy

11. **Villager pathfinding seems weaker than military** IN FLIGHT (`economy/villager-pathing`). Individual moves share the route planner, and work orders need exact contact.
    Mining, logging and other land-resource jobs survive traffic and expired route waits. Each worker can retry or choose another resource on its own schedule.
    Formation carriers can still renew their route waits.
12. **Offensive movement still routes around enemy buildings** DONE (#1363, #1377). Attack orders should path through them (11-19 ask).
13. **Builders no longer help nearby foundations** DONE (#1362, after #1323's 10-tile reach). "You over corrected too hard" (12-02 item 12): after a
    foundation completes, builders must join foundations close to them.
14. **New units have no formation or stance** DONE (#1362: formation band and stance come from unit stats, no lists). "Maybe that deserves a refactoring? Having to add units to a bunch
    of lists is usually bad practice." Derive both from unit class data so every unit gets them.
15. **Engagement drops in cramped places** IN FLIGHT (`combat/elephant-buildings`). #1415 reverted the building veto from #1392, and #1417 let melee soldiers share a building edge.
    The owner confirmed that direct attacks work. Idle soldiers and troops on attack-move should pick up enemy buildings on their own when they have no better unit target.
16. **Steward domains expand into unexplored land** DONE (#1362); limit them to explored tiles.
17. **Units pushed onto unwalkable tiles get stuck** DONE (#1380). "When walking in formation,
    units push each other a bit and can push to not walkable positions. Where they get stuck." Every displacement
    checks the tile and body footprint; a body already off the ground walks back onto the nearest walkable tile.

18. **Worked forests should clear** IN FLIGHT (`economy/trees-never-clear`). Gathering and deliveries suspend
    recovery across the woodline. Surviving trees seed gradual growth at least ten game minutes after the last felling.
    Fully cleared patches stay gone.

## Owner playtest 12-02: priorities

Build play27 (dev ab7a1af33). Fresh Asia map, 99 Rust AIs, played to tick 50,516 (6,833 units, 3,451 buildings).
Owner verdict: "What a pleasure. The game is really coming together." Saves asia-1 and asia-2 and the map package are
in `/home/anko/Work/evidence/game-2026-12-02-asia`. The owner suspects that the interface is judged from small
screenshots: "On a 1920p one, text is too small, too thin, and there is a lot of empty space". Interface work is
checked at 1920x1080 and 2560x1440. Owner order: none ("in no particular order").

### Save compatibility

1. **Continue the Asia save next session** DONE (#1322); played 12-03 on play28. Owner: "Make sure it stays compatible
   (unless you have a good reason to ask me to restart)". asia-2 is save 47 / snapshot 53. A save upgrader carries it
   to the current dev, keeping entity ids, and the result is played for two game minutes before handoff.

### Interface (IN FLIGHT, `ui/playtest-1202`)

2. **Game setup screen.** "Central container is too small. No reason it shouldn't cover most of the screen". The menu
   is "a bit ugly"; rework it with DE interface art. IN FLIGHT (`ui/playtest-1202-setup`). The atlas, player
   colour and match settings share a larger frame with imported interface art.
3. **Civilisation picker** IN FLIGHT. A searchable grid shows all 62 civilisations with their shields, names and short
   descriptions. Use the same picker for the player and each opponent.
4. **Civilisation emblems** IN FLIGHT. Import the full-colour menu shields and show them in setup, diplomacy, the
   scoreboard and selection.
5. **Setup tech tree** IN FLIGHT. Browse four age columns and building rows with native icons and linked upgrades.
   Unavailable tiles are greyed out for the selected civilisation.
6. **Bottom menu** "still needs work. I want more or less a tile system." Use larger, heavier text at 1920 and no
   empty space. IN FLIGHT. Use square command, selection, and production tiles with heavier desktop labels.

### Gameplay and visuals (IN FLIGHT, `gameplay/playtest-1202`)

7. Building selection ring "much smaller than before. Much smaller than it should be" (#1242 regression).
   `gameplay/playtest-1202` uses the placed footprint for native and stock building rings.
8. Foundations render badly in the middle, "maybe sinking into the ground". `gameplay/playtest-1202` paints
   the placed footprint and clears construction art above its local terrain on slopes.
9. Starting sheep all spawn next to the Town Center. `gameplay/playtest-1202-village` keeps one flock near home
   and puts two pairs farther out in scouting range.
10. Auto-scout biased towards the top left. `gameplay/playtest-1202-village` keeps travel cost first and uses a
    seed-based tie-break across equal-cost directions.
11. Hunters auto-target the next animal of the patch. `gameplay/playtest-1202-village` keeps hunters on the
    same herd through carcass depletion and delivery trips.
12. Builders only follow on to nearby foundations, or to queued ones. `gameplay/playtest-1202-village` limits
    automatic village dispatch and continuation to ten tiles from the placed footprint.
13. Animals and relics disappear again under fog. `gameplay/playtest-1202-visibility` draws their last observed
    positions in explored fog and clears the memory when the tile can be seen again.
14. Relics are too big on the minimap. `gameplay/playtest-1202` reduces the marker radius from 2.1 to 1
    in the 256-unit chart.
15. Every new unit needs its own far-view icon. `gameplay/playtest-1202-visibility` uses the match roster
    for native portraits and checks the stock roster and all 62 civilisation bindings.
16. Placement previews and far-view building thumbnails use the building owner’s architecture and age.
    The far view uses the last observed age for buildings remembered through fog.

### Map and naming (IN FLIGHT, `map/playtest-1202`)

17. **Remove the 10,000 km map size limit** with river density about constant at every map size.
18. **Map-generation estimate regressed.** "Instead I see 'estimating stage time' most of the creation time". Follows
    11-30 item 15 below: give a real estimate from the start.
19. **AI names from real cities.** `map/playtest-1202-cities` fetches GeoNames into the local geodata cache.
    AI seats get distinct, populous city names near their starting Town Centers.

## Owner playtest 11-30: priorities

Build play26 (dev 9b1102371 + #1248 + #1242 before its art fixes + the multi-region rivers of #1254 and a lake-floor
hotfix), Eurasia map of about 10,000 km, 99 Rust AIs. Owner verdict: "what would have been an excellent playthrough",
spoiled by three regressions. Saves eurasia-1 to eurasia-6, the map package and the server log are in
`/home/anko/Work/evidence/game-2026-11-30-eurasia`. Status words follow the rules above.

### P0: regressions that make the game hard to play

1. **Client crashes every few minutes, silently** PARTIAL (#1273). Stops now report to the player and server.
   Retiring the WebGPU surface before resize cut Firefox swapchain configurations from three to one per resize.
   The owner’s freeze on WebGPU and WebGL2 remains unreproduced. The original WebGPU log showed
   "RemoteTexture ready timeout".
2. **Client memory grows while playing** IN FLIGHT (`client/ram-growth`). Owner: "ram usage explodes when I play".
   The 11-25 Firefox WebGPU report was about 90 MB/min. #1273 replayed eurasia-6 without reproducing sustained
   growth. Measure a longer owner-like session and isolate the cause.
3. **Tick rate back to old levels** PARTIAL (#1265, #1284). Live Eurasia had fallen from 9.9 to about 3 ticks/s.
   #1265 reused explored land across decisions and raised throughput from 4.86 to 8.56 ticks/s on seeded Eurasia
   with 99 Rust AIs. #1284 moved live decisions off the tick and measured 7.40 → 9.30 ticks/s in game minutes
   30–58 on a separate seeded Eurasia comparison. Direct AI waits went from 4.844 to 0.000 ms/tick in the first
   12 wall minutes. Recheck the owner save and the 11-25 France comparison point of 6 ticks/s at 63k units.
   The real-time target remains open in [scale](roadmap/scale.md).
4. **Unit-to-unit occlusion regressed** IN FLIGHT (`rendering/unit-occlusion`, #1267). Restore screen-foot ordering
   on flat ground and small hills while preserving terrain and building depth. The PR compares flat and ramp captures.

### P1: features the owner could not see or use

5. **AIs weaker than on 11-25** PARTIAL (#1266, #1294, #1301, #1310). Reachable construction sites, short defensive hops,
   villager shelter and counter-attacks landed. #1266's France comparison raised population from 550 to 623
   and completed buildings from 351 to 407. An 8.1 s scout response came from the AI camera following
   its army away from a town that could already see the scout. Rust seats now keep those visible contacts.
   Through minute 60 on eight-seat France, new defence orders rose from 4 of 15 incursions to 6 of 11,
   with a median of 0.5 s after first sight, down from 2.1 s. The same scout drew an order 0.3 s after sight.
   In the 99-seat Eurasia comparison through minute 33, the median fell from 1.1 s to 0.6 s and new defensive
   orders covered 24 of 54 incursions on dev and 25 of 63 with the patch (28 of 54 and 29 of 63 counting
   existing pursuit). Counter-attacks fell from eight to five. A diagnostic replay found a visible pikeman near
   seat 13's starting Town Center excluded from interception while the AI defended another settlement. Spare
   defenders can now intercept a visible raider at another Town Center during the active raid. Clearance seen
   during the defence hold can support a counter-attack after the camera moves. In a second paired Eurasia run
   with all 99 openings matched through minute 33, dispatches rose from five to 13. New defence orders stayed
   at 25. Counting existing pursuit, both runs fell short of a majority (29 of 63 on dev and 28 of 59 with the
   patch). Median response after sight fell from 0.6 s to 0.5 s, and defender losses rose from 116 to 138 while
   invader losses stayed at 130. The cause of the higher defender losses in that pair remains unverified.
   In the scout follow-up, seat 94's scout received an accepted order to intercept a visible raider from across
   its own town 0.5 s after first sight. The paired 99-seat Eurasia replay through minute 33 matched all starting
   Town Centers. Responses, including existing pursuit, fell from 31 of 67 on dev (`fdaa18da2`) to 23 of 55 with
   the initial fallback. New orders against scouts rose from 6 of 24 to 8 of 26. Counter-attacks fell from 11 to nine.
   Defender losses fell from 131 to 65, and invader losses from 117 to 103. Ten visible scout incursions still
   had no available interceptor in range at first sight. The majority target remains open. The November 25-code
   reconstruction is pending. The original owner archive records combat totals without a dispatch count.
6. **Civilisations invisible** PARTIAL (#1211, #1234, #1242, #1283, #1289, #1296, #1299, #1302, #1306). Setup choices and seeded opponents
   carry through to visible names and emblems in play. Native art covers projectiles, architecture and train icons.
   Rust opponents use their civilisation's roster and supported research. Match-start timing bonuses apply to unit
   and building creation, movement and reload. Native stat research reaches stock and imported units. Team creation
   bonuses speed up eligible training and construction. Production-site work-rate bonuses apply to training and
   research for the provider and their reciprocal allies. Native research and age bonuses can change unit and
   building prices in play. Players and Rust opponents see the updated recipe, and refunds use the amount paid.
   Six more native technologies change projectile blast or melee trample, using radius, damage and accuracy
   from the installed catalogue. Exclusive choices, directed attacks and the remaining native effects stay open.
7. **Diplomacy in play** PARTIAL (#1254, #1282, #1303, #1309). The panel shows both stances and allows tribute from
   a completed Market. The standard fee is 30%, reduced to 20% by Coinage and removed by Banking. Match chat
   supports allied, private and public messages and numeric taunts. Rust AIs can answer resource and alliance
   taunts. Saves retain recent chat for its original recipients. Mutual allies share live sight and can opt into
   shared relic victory. Players can signal allies with a three-second minimap flare. #1178 shipped surrender with
   asset transfer. The live scoreboard sorts military, economy, technology and society scores and groups allies.
8. **Statistics panel** DONE (#1271). Desktop width grew from 356 to 700 px. Live window presets, shared zoom
   and reset replace match-cursor and previous/next navigation. Gauge and rate series are smoothed.
9. **Steward** PARTIAL (#1277). Outlines fill small enclosed forest clearings. Worker labels reflect current
   activity, stalled work can recover, and fishing boats use recurring Fish Trap work. In the seeded coastal
   test, ship idle time fell from 76.62% to 28.11% while villager idle time rose from 16.74% to 17.42%.
   Recheck idle villagers in the owner’s game.

### P2: interface details

Items 10–15 are IN FLIGHT together on `ui/playtest-1130-polish`.

10. Cursors: monk over a relic, relic-carrying monk over a Monastery, garrison mode over a building.
11. DE-style flags on buildings for garrisoned units and relics.
12. Hide techs the player cannot research yet (missing prerequisite or wrong age), in buildings and in the far view.
13. Minimap sits a few pixels off its frame, and the buttons around it are out of their round slots.
14. Animal carcasses sink into the ground while villagers harvest them (reported before).
15. Map-generation estimate said 5 hours; the map was ready within 20 minutes.

### Other playtest work

- Whole-world maps with rivers from every HydroRIVERS region: DONE (#1254), with the lake-overflow fix.
- Vassal sliders DONE (#1190): independent fortification, road density and building speed.
- Test sanitation #1231 and #1213.

## Owner asks and work in flight on 12-01

- **Rust AI work must stay off the live tick** DONE (#1284). The tick no longer joins decision jobs or waits for
  AI terrain warm-ups. Continue measuring whole-game throughput as the shared machine scales.
- **OOM interruptions cost more than 16 hours** PARTIAL. Track prevention and recovery under
  [harness process](roadmap/harness.md).
- **AI and combat** IN FLIGHT. Civilisation-aware AI (`ai/civ-aware`), defence and counter-attacks
  (`ai/defence-reaction`), and units engaging enemies (`combat/units-engage`).
- **Provinces** DONE (#1290). Generated geographic territories and a strategic map layer shipped in step 1.
- **Office engine** DONE (#1298). Step 2 binds the General, Prefect and Castellan
  to province territory and routes the existing panels through their offices. See [hierarchy](roadmap/hierarchy.md).
- **Works** DONE (#1307). Wardens select border crossings to fortify. Castellans
  commission sites within their province and give damaged defences the first available crews. On seeded
  eight-seat France, all seven armies arrived and throughput rose from 212 to 255 ticks/s against #1302.
- **Navy** IN FLIGHT (#1311). Dock-based Admirals direct patrols and army ferries through Commodores and Captains.
  An empty Transport Ship can ferry a nearby General's army. Coastal Stewards manage fishing boats. All six ships
  sailed in the seeded eight-seat France probe. Median throughput was 344.3 ticks/s against 323.0 on `dev`, with
  substantial run-to-run variation.
- **Interface and client** IN FLIGHT. Playtest polish (`ui/playtest-1130-polish`), RAM growth and Firefox freeze
  (`client/ram-growth`), and unit occlusion (`rendering/unit-occlusion`, #1267).

## Merges reconciled on 12-01

- Naval route admission DONE (#1261). Region checks refuse routes across disconnected bodies of water.
- WASM size reference DONE (#1269). CI measured 469,674 optimized gzip bytes on dev; the +25% rule stayed in force.
- Benchmark coverage and reporting: PRs play nightly stages #1260, stage-game chokes #1264, Anatolia removed from CI #1270,
  Chromium rows #1272, owner-match summaries #1274, stable-row limits #1275, nightly Chromium and Firefox frames
  #1276, stage placement #1278, failed-route rows #1279, recorded-game stage lists #1280 and replay without
  hardware counters #1281.

Earlier lists (the 11-26 brief and the 11-28 operator order) are superseded by this section. Their open items live in
the area files.

## Merges since 2026-11-26 17:00

- Client: crash fix #1111, stutter round 1 #1112, map recovery and browser test fixes #1131, #1127 and #1134,
  plus walking-zone outlines #1136.
- Simulation and AI: worker route lookahead #1122, seed 4 AI recovery #1125 and Rust seat timing #1097.
- Smirkey: minimap raster #1081 (19× faster on a 2,000-tile map, identical bytes), bulk housing recount #1095
  and minimap orders #1100.
- CI: selective PR checks #1121, read-only Docker cache on PRs #1126, per-leg Rust caches #1132 and job setup #1133.
  Also map cache recovery #1124, nightly triage #1116, native timing assertions #1119, browser repeat/retry #1113/#1130,
  scheduled dependency audit #1123, Anatolia package command #1118 and dependency updates #1110.
- Harness and docs: real-map game score #1128, CI report #1115 and 11-26 owner feedback #1104.

## Roadmap changes reconciled on 2026-11-28

- #1114 closed the unreachable-work and occupied-foundation items. Attack-move through enemy buildings remains open.
- #1151 increased gold per pile and doubled Outpost sight. #1160 landed resource regrowth and recovery.
  #1161 landed relics. #1165 measured the France pacing baseline for the open balance work.
- Diplomacy slice 1 (#1166) introduced stances, tribute, city-named AIs and the diplomacy panel. See #1282 above for current status.
- #1154 fixed the browser WASM test runner's starved HTTP worker, #1159 cut the gameplay WASM by 12.7 KB without
  visual change, and #1163 made the second-page terrain test wait for a painted view.
- #1135 and #1142 added local ship comparisons and staged ford scenarios to the game score.
- #1025 landed the far-view training workflow, Shift button placement, wide management controls and DE roads.
  #974, #957, #1020, #969 and #961 also have merged UI rows. Styling and reports awaiting play verification
  remain in the open table.

## Source conflicts resolved in this roadmap

- Issue 748 comments of 11-13 and 11-14 list "fights ~60% engage, animations, map-creation ETA, AI tournament, Vassal
  stability" as not started. The owner confirmed them done on 11-11 and the merge log has the PRs (#719, #707, #717,
  #723, #680). Here: DONE where merged; fights stay PARTIAL because the owner saw non-engagement again on 11-15.
- Issue 748 body (11-09) still lists #743, #744, #747, parallel apply, S1 and walking gatherers as pending. All are
  merged, dropped (parallel apply, S1) or landed (#773). The body is a snapshot; this file replaces it.
- Issue 745 comments: item 5 shipped (#767), items 9, 12, 18 and the farm half of 6 fixed (#751, #764), item 1 does not
  reproduce. The 11-13 roadmap comment still called 1, 2 and 5 open.
- The 11-14 comment "a player's attack-move does not fight in melee" was a harness bug and was retracted; only the
  #828 regression was real (fixed in #840).
- Owner 11-12 "judge only by ticks/s on a war state" was replaced the same day by instructions per tick; the second rule stands.
- Owner 11-06 "no redesign of pathfinding" was reversed on 11-07 ("once and for all"); the later plan stands but its core
  (phase 4 cutover, frames) never shipped and is parked.
- Harness movement metrics (single units 100% arrival) disagree with owner play on 11-15 ("long routes dead"). Treat the
  owner report as true and the metric scenarios as too easy until reproduced from the game's own save.
- Owner 11-15 reports gates, new content and HUD broken although #715, #777, #855 and #857 are merged; those PRs prove
  merge, not play. Rows stay open until a played build confirms.
