# Performance evidence

## Large memory pages and heaps

A big match waits for memory more than for arithmetic, so `aoe-server` on Linux
starts itself again with `GLIBC_TUNABLES` asking glibc for 2 MiB pages
(`crates/server/src/main.rs`). It also asks for one heap (glibc: arena) per core
instead of eight, because no heap can use what another keeps free. Measured on a
game of 199 realms with 265,000 units, three minutes after loading: 12 heaps on
12 cores keep 169 MB free instead of 423 MB, the server takes 2,386 MB instead
of 2,626 MB, and a tick takes 164 ms instead of 167 ms (one game each).
For large pages the kernel must offer them:
`cat /sys/kernel/mm/transparent_hugepage/enabled` shows `madvise` or `always`.
A value set by the operator is kept; to compare without large pages, start the
server with `GLIBC_TUNABLES=glibc.malloc.hugetlb=0`.

A running game writes its statistics beside the saves, in `saves/.running-*` of
the map packages (`history/home.rs`), not in the system's temporary folder:
where `/tmp` is a tmpfs, that history is memory. Each server locks its folder.
A starting one removes the folders nobody holds, which a hard stop leaves.

## Live game measurements

The [owner-save client investigation](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/performance/owner-save-client.md) records
hardware WebGL2 samples and the HUD and wall-lookup changes.

Use the authenticated [admin endpoints](admin.md) while a game is running.
`GET /admin/perf` computes nearest-rank `p50_us`, `p95_us`, and `max_us` for
`total`, simulation `advance`, scheduler `late`, `planning`, and every named phase
(`other` sums the tick phases without a listed name). `top_phases` lists the five
with highest p95, in microseconds. Nested spans and `fanout_wait` overlap other
phases: do not add all phases together. The window is the most recent sixty
wall-clock seconds, capped at 1,200 completed ticks (one minute at 20 Hz).
`samples` is its actual size; an idle/stopped server's window eventually empties.
`tick_hz` is the configured rate; `tick_rate` measures completion intervals in
the sampled window (zero with fewer than two samples). `missed_ticks` counts
samples whose total or schedule lateness exceeded the tick period;
`missed_total` is the process timing recorder's cumulative missed count. A
new match's first recorded tick discards the previous match's window.

`GET /admin/perf` adds a [server memory report](performance/server-memory.md)
to the live counters from `/health`. Compare the capacities in
`gameplay_memory` with resident pages under `gameplay_memory.process`.
The detailed walk and allocator sample run on request. The tick records
its existing phase counters and a timestamp.

In the game, append `?perf=1` to the URL or press **F3** to toggle the overlay;
Ctrl+right-click is a queued movement order.
`window.aoePerformance` exposes `enabled`, `frameMs`, `cpuMs` (`decode`, `upload`,
`draw`, `ui`), `gpuMs`, `gpuStatus`, `frames`, `totalsMs`, and `enable(bool)`.
Each frame publishes the preceding frame interval and CPU sections accumulated
since its start. Decode includes wire conversion and applying received state;
draw includes scene preparation and CPU render submission; UI includes HUD
presentation. Upload measures synchronous GPU buffer/texture API calls and is
subtracted from enclosing CPU sections. Totals help inspect sections that run
less often than frames. Browser clock resolution may round short sections to
zero. Disabling the overlay stops its GPU queries; bounded CPU telemetry
continues with the overlay hidden.

Visible game pages collect one report a minute for `/client/perf`. They retry
temporary failures in order and pause collection if eight reports are queued.
`/admin/perf` lists each seat's latest report for two minutes. See [match
telemetry](admin.md#match-telemetry) for admission and journal details.

`window.aoeTelemetry.latest` gives cadence p50/p99/max and separate histograms
for camera motion and holds. The histograms preserve exact counts over 50 ms
and 100 ms. Beyond the 32,768-frame cadence ring, percentiles use the histogram
(1 ms buckets through 100 ms, 25 ms through 1 second, max for overflow).
Stage and draw counts retain p50/p95/max over 2,048 frames. Units come from the
latest rendered view. Background-tab intervals are excluded. `contour` explains a missing unit silhouette: cumulative `effect_frames`/`plain_frames`
since page load (silhouettes need effects on), the last frame's `eligible_instances`,
`occluder_instances` and `depth_span`, and `context_lost`/`context_restored` (WebGL2).

`stages_ms` measures synchronous JS/WASM/browser API wall time: `update` includes
network application and native frame decode/upload; `interpolation` includes
unit presentation; `culling` includes visible native demand and resource
selection; `terrain` includes cached scene preparation and ground layer emission;
`sprites` includes sprite emission and shared depth sorting; `fog` includes
shading and GPU packet assembly; `ui` covers HUD/navigation presentation.
Strategic terrain, symbols and fog use the same stage markers. Stage spans do
not measure asynchronous fetch time or GPU execution and do not sum to frame
cadence. `draw_calls` counts actual GPU draw API calls, or Canvas drawing calls
for the scene and strategic canvas. Browser clock resolution may round short
spans to zero. These observations alone do not establish complete-view latency.

WebGL2 reports asynchronous GPU elapsed time only when
`EXT_disjoint_timer_query_webgl2` is available, keeping at most one pending
query and rejecting disjoint clocks. Canvas and WebGPU without enabled
`timestamp-query` report `gpuMs: null` with the reason in `gpuStatus`; queue
completion is never presented as GPU elapsed time. CPU submission time is not
GPU time. This instrumentation does not qualify Firefox/Linux/GTX 1660 Ti
performance; test the owner's actual match and hardware before claiming FPS.

The bottom-right **Carry indicators** button beside grid, or **L**, toggles
resource-load badges. The preference is stored per browser as
`aoeworld.carryIndicators`; it still works in memory when storage is denied.
Hotkeys ignore text inputs, editable fields and open dialogs.

The batched dev run publishes the optimized WASM size, browser counters and
protocol pressure measurements in `performance-report`. [The site](site.md)
reads them by commit. The [game score](scale/game-score.md#in-ci) compares
each batch against the last successful push and reports drops outside the
measured spread. Browser work on a hosted runner does not qualify hardware.
