# CaptureAge and AoeWorld match statistics

Start with the far-view Stats drawer. Keep its existing style and give it
the whole match, from the starting economy through the latest battle. Ship
units killed, army value, land held, units killed per enemy, units lost,
villager count and per-villager productivity together. Add fight and
individual-unit detail after the kingdom totals agree with the simulation.
[interface goal](../planning.md)

## What CaptureAge shows

CA:DE is CaptureAge's external spectator and replay client for Age of Empires
II: Definitive Edition. Its public materials establish what the statistics
surfaces display and the meaning of many measures. Some exact rules remain
unpublished. The AoeWorld definitions below are proposals.
[Product overview](https://captureage.com/cade) ·
[Free and Pro features](https://captureage.com/cade/docs/cade-latest/pro)

| Surface | Display and computation | Fit for AoeWorld |
| --- | --- | --- |
| Scoreboard and sidebars | Population/cap, military value, idle villagers, military and economy headcounts and balance bars. In 1v1, stock sits above assigned worker count under each resource icon. The Age indicator shows requirements or advance progress. Locked teams aggregate and expand member resource rows. FFA adds diplomacy dots and scales each population strip against the largest player. Battle Royale substitutes owned castles, military/economic buildings and army size. [Scoreboard](https://captureage.com/cade/docs/cade-latest/scoreboard) | Own kingdom first. Search and pin authorized realms or sides. A hundred HUD rows would obscure the map. |
| Dashboard | The bottom-right dashboard switches between overview, economy and effective APM. Its 1v1 screenshot pairs kills/deaths and economy kills/deaths beside collected resources, value/gold, relic gold/relics, idle TC time and last-minute worker efficiency. Teams add tribute, trade and individual stocks. FFA uses seat order and offers a floating mini dashboard. Battle Royale has its own page. Recent updates add housed time and a configurable Pro dashboard. [Dashboard](https://captureage.com/cade/docs/cade-latest/dashboard) · [Updates 1.25–1.26](https://captureage.com/cade/updates) | Short current readings next to the charts. Keep time housed and time idle distinct. |
| Match Statistics tables | Score breaks down military, economy, technology and society points. Military compares kills/deaths and conversion/desertion counts and ratios. Economy totals collection, market use, tribute and relic income. Technology reports exploration, research count and age timings. Society counts trained workers and completed castles. APM shows average, current and peak game-effective actions per minute. Exact scoring and action filters are only partly documented. [Match Statistics](https://captureage.com/cade/docs/cade-latest/match-statistics) | Separate views by question. Defer composite scores and APM. Human orders and delegated AI activity have different meanings. |
| Match Statistics timeline | Configurable metric and player toggles, saved per-tab presets, hover values and tech filters. Lines or stacks show actual values, fractions of a maximum, or relative shares at each time. The screenshot starts at 0:00, puts tech icons on a stacked economy/military chart and ends at 20:35. The guide compares productive worker time after muting distracting players. [Graph controls and examples](https://captureage.com/cade/docs/cade-latest/match-statistics) | Use a shared match clock, raw units by default and selectable comparisons. Name the denominator in relative modes. |
| Military value and fight comparison | The live HUD compares military value alongside counts. The dashboard screenshot separates value from gold. Read the aggregate as the resource investment represented by living forces. The split unit panel compares two selected sides and condenses large selections into kind counts and pooled HP. The published metric picker shows population, worker time, gathering, cumulative collections, exploration and eAPM, with no military-value entry visible. Exact cost modifiers, HP weighting and a separately scoped battle-only value formula remain unverified. [Scoreboard](https://captureage.com/cade/docs/cade-latest/scoreboard) · [Split panel, update 1.2](https://captureage.com/cade/updates) | Add a whole-match value series, then a scoped battle comparison. Keep replacement value, remaining HP and losses distinct. |
| Individual kills and combat overlays | Pro shows kills and conversions by selected units and can retain dead units in a selection. World's Edge's historical Classic screenshot shows a Siege Onager with four kills, separate razes, damage to units/buildings, and hits/shots percentages. Current CA:DE's guide confirms kills and conversions and leaves detailed credit rules unspecified. Current release notes document selection tooltips with weapon and aura stats, and range indicators. A dashboard kills/conversions tooltip also gives aggregate damage dealt/taken. [Pro selection](https://captureage.com/cade/docs/cade-latest/pro) · [Historical screenshot](https://www.ageofempires.com/news/we-and-ca-partnership/) · [Updates](https://captureage.com/cade/updates) | Put lifetime credit on selection and sum it for a selected group. Show separate razes and conversions. |
| Composition, production and research | Composition groups fielded and queued entities by kind. Age requirements/progress, research markers and static completed tech icons give timing context. The tech tree gives civ and research details. The end-of-game and Pro most-trained displays count production across the match. [Updates](https://captureage.com/cade/updates) · [Hotkeys](https://captureage.com/cade/docs/cade-latest/hotkeys) | Connect General rosters and Steward output to the census. Add milestone markers and queue detail. |
| Worker and building efficiency | Click the efficiency stat near a selected worker or building's HP for recent one-minute and lifetime pies. Selection can include multiple objects. Slices divide observed time into activities, with striped slices for walking/idle. Idle TC time accumulates time without work. Housed time distinguishes population-cap pressure; researching buildings are excluded from the housed timer. [Efficiency charts](https://captureage.com/cade/docs/cade-latest/pie-chart) · [Updates 1.25–1.26](https://captureage.com/cade/updates) | Start with actual output per villager-minute. Show active, walking, waiting, idle and sheltered time later. |
| Economy flows | Stocks are instantaneous balances. Collection, market, trade, tribute and relic generation describe flows. Update 1.26 says Achievements' gold and total collected include market-sale gold. Definitions can differ across surfaces. [Economy tab](https://captureage.com/cade/docs/cade-latest/match-statistics) · [Update 1.26](https://captureage.com/cade/updates) | Keep AoeWorld's actual deliveries definition and account for other flows separately. |
| Minimap, fog and map presence | Standard, economy and military minimap modes filter entities. Perspective and combined fog change visible information. Attack alerts, contrast, building markers and remaining-resource counts show activity and map presence. Exploration has a Technology statistic. The reviewed documentation leaves a numeric territorial-control series unverified. [Hotkeys](https://captureage.com/cade/docs/cade-latest/hotkeys) · [Updates](https://captureage.com/cade/updates) | Chart existing held tiles and map share. Distinguish control from exploration and remembered contacts. |
| Event, world and casting overlays | The feed includes training, research, conversions, attacks, market, tribute and victory. Nearby-in-time market entries can merge, and some icons jump to a location. The historical partnership shows monk conversion progress. HP and building/aura circles add tactical context. Casting controls set names, flags, sides and series scores manually. [Partnership](https://www.ageofempires.com/news/we-and-ca-partnership/) · [Updates](https://captureage.com/cade/updates) · [Casting settings](https://captureage.com/cade/docs/cade-latest/settings) | Show authorized chart markers linked to known locations. Defer broadcast branding and mechanics-specific overlays. |
| Playback and presentation | Controls by the minimap change speed, and the Pro timeline can seek, reverse, bookmark and follow units within available history. Custom skins can rearrange panels for broadcasts. [Time controls](https://captureage.com/cade/docs/cade-latest/time-controls) · [Product overview](https://captureage.com/cade) | Use a shared chart cursor first. Map rewind depends on replay infrastructure. |

The official screenshots show how the three levels of detail fit together.
The sidebars put worker allocation directly below stock; the dashboard pairs
current numbers in tight columns; the Statistics window gives the timeline
most of the screen with the score table above it. The dashboard demo
animation shows the cursor opening a kills/deaths tooltip over the minimap.
It uses the cost difference between a paladin and a skirmisher to explain
why counts need context. The publisher's launch gallery puts both HUD layers
over the battlefield. In the partnership trailer's storyboard, about 0:10–0:14
shows the whole arena with the minimap and player rows along the bottom. At
about 0:19–0:21, a multicolored line chart overlays the map, then the video
returns to a closer fight with live panels. The frames establish the layout
and transitions. The chart labels are too small to identify the metric.
[CA:DE screenshots](https://captureage.com/cade/docs/cade-latest/match-statistics) ·
[Dashboard demo](https://captureage.com/cade/docs/cade-latest/dashboard) ·
[Launch gallery](https://www.ageofempires.com/news/captureage-now-avialable-122020/) ·
[Partnership trailer](https://www.youtube.com/watch?v=t5A3w6LCO08) ·
[Partnership gallery](https://www.ageofempires.com/news/we-and-ca-partnership/)

## What AoeWorld has today

| Source | Recorded or available | Missing |
| --- | --- | --- |
| Far-view cockpit | Own stockpile, recent collections, army counts by class, population and cap. Land is a latest-value label. Browser memory holds 240 samples taken at most every five wall-clock seconds. Chart positions assume regular spacing even across missing updates. | Authoritative history, real match-time axis, opponent drill-down and backfill on reconnect. [Cockpit](../../web/navigation/cockpit.js) · [Browser history](../../web/navigation/cockpit/history.js) |
| Player report and census | Viewer-specific stockpile, population/cap, age, researched flags, prices, recent deliveries, held tiles/share and counts by kind. The cached census updates at lifecycle changes and includes living garrisoned/transported units. Simulation rules price units. | Army replacement-value and villager-count histories. Research timestamps need a ledger. [Player report](../../crates/server/src/gameplay/economy.rs) · [Census](../../crates/simulation/src/game_world/economy/state/census.rs) · [Costs](../../crates/simulation/src/game_world/combat/cost.rs) |
| Deliveries | Actual credited deposits in twelve five-second simulation buckets. Trade, refunds, spending and stock edits are outside this path. Callers know the source unit. Buckets are indexed by owner and resource. | Lifetime deliveries, villager-only numerator, villager-time integral and historical job/queue durations. [Income](../../crates/simulation/src/game_world/economy/state/income.rs) · [Gathering](../../crates/simulation/src/game_world/economy/gathering.rs) · [Garrison delivery](../../crates/simulation/src/game_world/economy/garrison/mod.rs) |
| Territory | Sparse holdings refresh at most once per simulation second. Cached exact scalars per realm and separate viewer-filtered boundary geometry. The denominator is the full map rectangle including water. Completed buildings and active Steward/Vassal domains contribute. Overlaps have a deterministic winner. | Area history and future province history. Use the scalar so boundary-detail limits do not affect the chart. [Strategic view](../strategic-view.md#kingdom-cockpit) · [Holdings](../../crates/simulation/src/game_world/economy/land/mod.rs) |
| Combat | Rolling simulation minute of hits/deaths and match-local kills/losses per seat. These totals combine units and buildings. Wildlife can add a loss without a player kill. The final-blow path knows the attacker and victim IDs, owners and what died. The opt-in offline damage stream records attacker/target IDs and effective quarter HP removed. Unit state has a latest hit reference and death tick. | Durable classified outcomes, attacker/victim history, per-attacker lifetime counters and fight value. The opt-in stream lacks kind, ownership and outcome and is excluded from snapshots. [Counters](../../crates/simulation/src/game_world/combat/telemetry.rs) · [Damage](../../crates/simulation/src/game_world/combat/damage/mod.rs) · [Offline observations](../../crates/simulation/src/game_world/combat/telemetry/observation.rs) |
| Admin and performance | Admin state builds a current global summary of activities, positions, stocks and combat totals by inspecting entities. Admin /match/stats records tick timings, order and unit counts, and phase times with 120,000 records. Minute JSONL records pacing, phase/AI timing and submitted client performance outside the tick loop. | Viewer-authorized gameplay history. Keep the admin scan out of the tick path. [Admin summary](../../crates/server/src/gameplay_match/admin/summary.rs) · [Tick stats](../../crates/server/src/gameplay_match/stats.rs) · [Minute telemetry](../../crates/server/src/gameplay_match/stats/telemetry.rs) |

## Prioritized slices

### 1. Whole-match far-view statistics

Keep the drawer style and the existing stock, collection, composition and
population charts. Add Economy, Military and Territory views. Start at match
beginning through now with a recent zoom, shared simulation-time cursor,
latest readings, exact units on hover and per-enemy drill-down.

| Measure | Definition and source | Added work |
| --- | --- | --- |
| Units killed and lost | Count each unit's terminal transition once. Credit hostile kills to the source owner at lethal impact and losses to the victim owner at death. Include wildlife and other unattributed deaths in losses. Classify carrier/cargo outcomes separately at the lifecycle boundary. Separate structures, voluntary removals and transfers. | Constant per death with dense seat indexes. |
| Kills per enemy | Group the same kill by victim seat and preserve the relation at event time. The reverse view can show losses inflicted by each opponent. Resolve names from match identity and enforce viewer authorization. | One extra counter update per credited event. Flush only changed pairs each sample. |
| Army value | Live census count by kind times the standard current replacement cost, by resource and as an explicitly unweighted sum. Include military units and support, warships and the General, including sheltered and embarked members once. Separate economic units, unarmed transports, Stewards, Vassals, queue and buildings. Count subordinates under one realm. | Dot product over the cached census per sample. An initial census rebuild on load already has a lifecycle. |
| Land held | Exact tiles and map millionths after the existing holdings refresh. Label the denominator and clarify overlap rules. | One scalar read per seat per sample. |
| Villagers | Census's live villager count including sheltered and embarked. Fishing and trade are separate. | One count read per seat per sample. |
| Per-villager productivity and collection | Credited villager deliveries divided by villager-minutes in the same window. Integrate old villager count times elapsed ticks on count changes. Close the interval at the sample tick. Sum the numerators and denominators when combining intervals, with zero villager-time unavailable. Keep all-source credited deliveries, delivery rates and stock separate. | Constant work per credited delivery/count change and per seat at sampling. |

Write a tick-zero baseline, sample every five simulation seconds and flush
the final partial interval. Store gauges and interval deltas by match and
tick. Keep a bounded recent cache and persist append-only chunks. Keep the collector
observational and independent of decisions and gameplay hashes. Put a bound
on the writer queue and make any overrun visible as a gap. Precompute
coarser summaries with timestamped first/last and min/max for gauges and
summed flows/villager-time. Preserve spikes and serve native-resolution
pages under zoom. Merge archive and current tail by cursor. Request only the
chosen series when the drawer opens and subscribe to their live tail.

Checkpoint counters and journal cursor together. Seal the corresponding
prefix before save completion, outside the tick loop. Resume the prefix
on load, deduplicate retries by match and tick, and truncate or fork when
restoring an earlier point so future points from another branch stay out of
view. Imported saves without history show an unavailable span before the
first verified tick. Version changed formats in place.

Check authorization on archive reads and live messages. A live player has
their own realm data and authorized encounters. Reserve global enemy stocks,
army and domain changes for authorized spectators or post-match views.
Withhold hidden details even when a total or chart delta could reveal them.
Keep unknowns distinct from recorded zeros.

Per tick, event work grows with credited deliveries, deaths and changes in
villager count. At each sample, work grows with seats times unit kinds plus
the changed pairs. At 10 Hz this happens every 50 ticks. Keep formatting,
compression and I/O outside the tick lock. Maintain the census dot products
incrementally if sampling spikes. Budget 192 raw bytes per seat per sample
for planning. Four 64-bit resource values each for deliveries, villager
deliveries and army cost use 96 bytes. Stocks, population/cap, villager count
and five composition classes use 48 bytes at 32 bits each. Two outcome
counters, held tiles, villager-ticks and timestamp use another 40 bytes at
64 bits, leaving 8 bytes for coverage flags and padding. At 720 samples
per hour, this is 13.824 MB/hour for 100 seats or 138.24 MB/hour for 1,000
before compression, framing or pair history. A 1,200-point page at this
width is 230.4 kB per realm. Pair cardinality can be
quadratic in seats. Measure all-pairs combat and archive its sparse deltas
separately.

### 2. In-fight unit value

Extend battle alerts and the General/selection panel with a split view of
committed value, remaining HP fraction and replacement value lost. Define
battle membership by hostile impacts and nearby reportable participants in
an active region. Expire the battle after a defined quiet interval. At far
zoom attach the summary to the battle or General. Show visible enemy value
as a lower bound and withhold losses outside the viewer's observation.
[Strategic views and battle alerts](../strategic-view.md#saved-views-and-jumps)

Use impact positions, stable entity IDs, allegiance, General membership and
relevant HP/kind/death changes. Aggregate by indexed spatial buckets and
publish at HUD cadence. Target constant work per relevant impact or changed
participant and work proportional to dirty participants/groups when
publishing. Measure bursts and many concurrent fights.

### 3. Individual unit records

Reuse the canonical resolved death event. Store sparse lifetime counters by
stable attacker ID and show them on selection, with sums by kind for groups.
Give town defenses separate raze credit. Preserve projectile credit after a
shooter dies, including delayed impact. Retire counters after entity death and the last pending attack reference.
Keep a short-lived record for dead shooters with impacts in flight so the
final count can reach an authorized death summary.

Inputs are attacker/victim IDs and owners, resolved cause and victim kind.
Use the existing deterministic resolution order for simultaneous/splash hits.
Target constant work per credited death, zero idle-tick work, and memory
proportional to credited entities. Publish selected authorized deltas. This
can use a side table without enlarging every stored or replicated unit.

### 4. Economy efficiency, queues and milestones

Show Steward-managed output and villager-minutes by resource with unmanaged
work separate. Add time by job, TC production/idle/housed time, training and
research completions, age markers and a source ledger for market, tribute
and other non-worker income where modeled. Vassals can drill into defensive
investment and raids near their claimed area. Record manager ownership at
the event so reassignment preserves earlier attribution.

Inputs are deposit and market events, management changes, worker states,
queue transitions, research/age completion and building lifecycles. Use
transition ticks to integrate elapsed states. Target constant work per event
and sample cost proportional to dirty offices. Verify coverage of sleeping
jobs before exposing efficiency percentages.

### 5. Realm comparison, region history and replay navigation

Allow authorized viewers to pin realms, aggregate a side and drill into
regions and leaders, using the ownership, armies and economy layers as
context. Sum additive measures and recompute rates from combined totals.
Name the denominator for relative comparisons. Add replay jumps when a
recorder can supply the matching authoritative frame and its visibility.

Use participation, diplomacy at event time, region ownership changes and
authorized history. Comparisons reuse slice 1 series with no extra tick work.
Indexed region totals add work per changed region and publish only dirty
regions. Replay cost depends on the recorder. At hierarchy scale carry
aggregate balances between detailed and office simulation and report data
coverage. An office estimate cannot establish individual outcomes.
[Hierarchy specification](../hierarchy/spec.md)

## Acceptance and measurement

- Pin unit-only outcomes and their reconciliation with opponent rows. Cover
  cargo, garrison, towers, wildlife, splash, transfers, diplomacy changes and
  dead shooters. Check worker-count determinism and checkpoint round trips.
- Reconcile collection with actual credits across capped stock, deaths and
  transfers. Test zero villager-time, bucket sums and weighted rates, and
  prove that timestamped extrema survive multi-hour compaction.
- In browser tests, open Stats after minute 20, zoom to the start, switch
  series, select an opponent and reconnect. Check timestamped gaps, pauses
  and that hidden enemy data is absent from the response as well as the UI.
- Compare instructions/tick and p95/p99 tick time on the owner's save and
  the scale ladder, from 100 seats/100k units through 1,000 seats/10M units.
  Include idle, combat, delivery bursts, sample ticks and cold/on-demand
  history. Measure bytes/hour, queue pressure and browser frame time with
  the drawer open and closed. The planning sizes above require runtime
  measurement before they can serve as budgets.
