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
   7–8 KB per unit; #1075 saved about 240 MB of heap at 5x by boxing the planner. Reprofile total memory on the 5x save.
5. **Players and AI cost.** Python AIs cost about 47 ms CPU per decision (#942); 2M units with 99 AIs or with hundreds of
   players decides whether AI decisions move into Rust.

## Owner playtest 11-30: priorities

Build play26 (dev 9b1102371 + #1248 + #1242 before its art fixes + the multi-region rivers of #1254 and a lake-floor
hotfix), Eurasia map of about 10,000 km, 99 Rust AIs. Owner verdict: "what would have been an excellent playthrough",
spoiled by three regressions. Saves eurasia-1 to eurasia-6, the map package and the server log are in
`/home/anko/Work/evidence/game-2026-11-30-eurasia`. Status words follow the rules above.

### P0: regressions that make the game hard to play

1. **Client crashes every few minutes, silently** IN FLIGHT. No error, no panic banner, no Firefox crash report, on
   WebGPU and on WebGL2 (`#renderer=webgl2`). Firefox logged "RemoteTexture ready timeout" at the WebGPU crashes.
   Reproduce from eurasia-6 in a browser, find the stop, fix it, and make any client stop visible to the player.
2. **Client memory grows while playing** IN FLIGHT. Owner: "ram usage explodes when I play". Measure the page heap
   over a long session from the same save, then fix the leak (the 11-25 Firefox WebGPU leak was about 90 MB/min).
3. **Tick rate back to old levels** IN FLIGHT (branch `ai/land-search-cost`). 9.9 → 4.1 → about 3 ticks/s over
   45 minutes at 11.7k units. A live perf sample put about half the server CPU in Rust AI land searches
   (`World::search_land`, `land_edge`, `passable`, `explored_exactly`). Fix at the cause, then measure the eurasia-6
   save before and after. Target: at least the 11-25 France level (6 ticks/s at 63k units).
4. **Unit-to-unit occlusion regressed** PLANNED. Units clearly behind hide units clearly in front, on flat ground and
   small hills, so fights are unreadable. Owner: small elevation changes are not visible, so the order must "look
   and feel right, not be mathematically perfect". Restore the screen-position order the 11-25 build had for units
   on near-flat ground; keep cliffs and buildings correct. Verify with before/after captures of a fight on a hill.

### P1: features the owner could not see or use

5. **AIs weaker than on 11-25** PLANNED. They react less, have less population and stay smaller. Moving them to Rust
   was meant to help performance and seems to have done the opposite. Compare AI population, reaction and
   decision cost on the eurasia saves against the 11-25 France baseline.
6. **Civilisations invisible** PARTIAL. #1211 and #1234 import civilisation rules and rosters, but the owner saw no
   difference in game. Missing pieces: visible civilisation per player, architecture and unit art (#1242: scale,
   projectiles, architecture and icons fixed), civilisation choice, bonuses (slice 3) and civilisation-aware AI (slice 4).
7. **Diplomacy mostly missing in play** PARTIAL. AIs still show as "Player N" on this map; #1254 fixed AI city names
   for the world projection. Still missing: allies shown, AIs speaking to the player, the DE message set and a real
   scoreboard (today's is a list of players).
8. **Statistics panel** PARTIAL (#1210, #1248). Redesign: the owner sets the window size, zooms the graph, the panel
   is wider, the series are smoothed. "Beginning", "whole match", "previous/next" and the match cursor go.
9. **Steward** PARTIAL. Domains in forests must include small holes instead of excluding each one. Managed villagers
   and fishing ships sit idle more often, and idle managed villagers show as "moving" or "gathering". The Steward must
   build fish traps when fishing ships have depleted the fish.

### P2: interface details

10. Cursors: monk over a relic, relic-carrying monk over a Monastery, garrison mode over a building PLANNED.
11. DE-style flags on buildings for garrisoned units and relics PLANNED.
12. Hide techs the player cannot research yet (missing prerequisite or wrong age), in buildings and in the far view
    PLANNED.
13. Minimap sits a few pixels off its frame, and the buttons around it are out of their round slots PLANNED.
14. Animal carcasses sink into the ground while villagers harvest them PLANNED (reported before).
15. Map-generation estimate said 5 hours; the map was ready within 20 minutes PLANNED.

### Also in flight

- Whole-world maps with rivers from every HydroRIVERS region: DONE (#1254), with the lake-overflow fix.
- Vassal sliders #1190: rebase onto save 40 after #1248. Civilisation art #1242: armed.
- Test sanitation #1231 and #1213.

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
- #1166 (diplomacy slice 1) is in flight: stances, tribute, city-named AIs and the diplomacy panel.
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
