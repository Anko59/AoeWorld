# Reading the server memory report

Take one [authenticated performance sample](../admin.md) after the match has
settled. Record the game tick, population, AI seats, map, camera activity and
runtime alongside it. Compare the same workload and elapsed play time. Loading
a save starts with cold caches and a different allocation history from a match
that grew to the same population over hours.

## Three measurements

All byte fields use bytes. Read the following three views of the same process
separately. Adding them would count the same memory multiple times.

| Under `gameplay_memory` | What it measures |
| --- | --- |
| `process.rss_bytes` | Resident pages of this server, from Linux `/proc/self/status`. The breakdown is `anonymous_bytes`, `file_bytes` and `shared_memory_bytes`. Swap and the process high water mark are separate. |
| `process.mappings` | Resident pages from Linux `/proc/self/smaps`, grouped by main heap, anonymous mappings, stack, navigation, environment pages, other files and special regions. The sum is `mappings.rss_bytes`. |
| `accounted_heap_bytes` | Sum of the storage estimates below. Vector capacity includes unused slots. Maps and sets generally count live payload without tree node slack. Some reserved space may never have been touched. |

An unavailable process or mapping reading is `null`. The two Linux readings
can differ because they are sampled separately. The mapping groups describe
the backing regions. A private copy of a file page still belongs to that
file's mapping. Navigation and environment page groups use the package's
`navigation/` and `pages/` directories. No paths or addresses are published.

Compare the main heap plus anonymous mappings with `accounted_heap_bytes`.
The mappings include reusable allocator space, worker stacks and temporary
objects. The game estimate includes untouched capacity and omits search
frontiers, tree node slack and some AI work. Their difference cannot isolate
allocator slack or establish a percentage of pages held by game objects.

## What the game holds

* `simulation_bytes` separates unit slots, ownership, spatial indexes,
  collisions, changes, routes, combat, formations, ranks, buildings, jobs,
  training, wildlife and its unit cells, office fields, sight and statistics.
  `buildings` includes the shared live records. `remembered_buildings`
  charges the sighting indexes and distinct snapshots that differ from
  live storage, even if several observers still hold the same old record.
  `combat_activity` includes attack orders and held battle members.
  `combat_wakes` includes idle fighters, their watched chunks and units
  resting at castles. The route figures include the boxes and committed
  waypoints. They omit the variable search frontiers inside the boxes.
  `guide_costs` counts the immutable walking grids once per guide until the
  last holder drops it. Uniform unobstructed guides need no grid.
* `delivery` counts session records, resident baselines, shared movement
  queues, pending buffers and the last shared unit frame. Sessions sharing
  resource amounts incur one buffer charge. Rust seats only keep the last
  fog send tick here, leaving the grid with the observation and AI mirror. A busy broadcast
  can leave `shared_frame_bytes` temporarily unavailable. `queued_messages`
  counts occupied channel slots. Their variable payloads are outside the sum.
* `ai_mirror_bytes` samples private mirror storage at the most recent decision
  per seat. `ai_terrain_bytes` counts shared public observations when first
  inserted. Each seat retains its own fog and knowledge of resource amounts.
  `ai_observation_bytes` covers observations still waiting for a worker.
* `resource_journal_bytes` and `history_recent_bytes` cover retained in-memory
  records. Older history on disk contributes no entries to the sum.
* `initial_terrain_bytes` and `terrain_cache_bytes` cover initial chunks and
  the camera cache. The latter also appears at the top level. Eviction uses
  uncompressed capacity so a better compression ratio still reduces memory
  once the cache fills. Walk, portal, resource and route cache charges also
  enter the heap total.
* `tick_history_bytes` counts the complete timing window and timestamps.
  `static_files_bytes` covers the gzip cache, `minimap_cache_bytes` covers
  completed rasters and `environment_pages_bytes` covers the registered
  page indexes and their resident decoded samples.
* `navigation_heap_bytes` measures live snapshots once per allocation across
  the active map and snapshot store. It includes decoded terrain and the
  land and water tables. `snapshot_bytes` and `snapshot_store.live_bytes`
  include file lengths and can overlap. They stay outside the sum.
* `world_references` counts handles to one simulation. Multiple handles
  need only one set of unit and building records.

The sample spans several locks. An AI decision, cache fill or broadcast can
complete between readings. The simulation walk takes a read lock and visits
the retained population. Use the lightweight health endpoint for frequent
polling. For timing comparisons, take the detailed report after the measured
window and compare the completed tick count and phase distributions.
