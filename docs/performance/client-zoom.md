# Zoom between the detailed and strategic views

`make client-zoom-bench` drives a real skirmish on a running server (for example
`make dev-server`, port 8091) with headless Chromium on SwiftShader. It zooms
with wheel events from zoom 1 to 0.04 and back three times, holding three seconds
at each end, and records every animation callback with the client's stage spans.

```sh
make client-zoom-bench CLIENT_ZOOM_ARGS='http://localhost:8091 ../.cache/zoom/report.json 3 <abs path of a frame-bench pkg> [prof]'
```

The report path is relative to `browser/` (the container's working directory).
The package argument serves a `make client-frame-bench-build` client
(`.cache/client-frame-bench/pkg`), which adds the terrain spans and the
terrain/native-art/GPU wait marks; without it the stock bundle is used and only
the ordinary stages exist. `prof` adds a CDP CPU profile with self and inclusive
times by function over the zoom phases.

## What it found (2026-12-04, Finland tiny, dev `7fd6d127d`)

- A zoom step changes the terrain tessellation (`cell_size`), which discarded
  every patch mesh. Until the new meshes existed the scene was unavailable and
  the picture froze: 37 to 51 of about 320 callbacks of each zoom-in.
- Each step then built every visible patch twice, the base mesh and the refined
  mesh (about four times the support area), and the next step threw both away.
  `chunk_surface_triangles` was 40 percent of animation callback time in the
  zoom phases.
- Leaving the strategic view built nothing in advance, so the first callbacks
  after the switch waited for about thirteen patches.

## Changes

- The meshes of an earlier tessellation stay drawable for chunks whose new mesh
  is not built (`PatchCache::previous`), and are dropped once the new ones cover
  the view or the retained bytes exceed their limit.
- Refinement of base-only meshes waits 400 ms after a tessellation change.
- The strategic view prepares the meshes of the detailed view it opens into
  (same place, zoom where sprites begin) at the usual 6 ms per callback.

## Results (three runs each, same server, map and Chromium)

| Zoom in, per run | Before | After |
| --- | --- | --- |
| Callbacks waiting for terrain | 37 / 51 / 39 | 0 / 0 / 0 |
| `update` stage p95 ms | 19.0 / 25.0 / 24.8 | 10.4 / 13.5 / 13.9 |
| `update` stage total ms | 1678 / 1654 / 1629 | 505 / 1115 / 937 |

Zoom out is unchanged within noise (waiting callbacks 3 / 13 / 15 before,
7 / 5 / 9 after; its meshes are new outer chunks, not rebuilds).

Limits: the host was shared and loaded (load 8 to 12); worst frame intervals of
0.1 to 3 s occur in holds and in both builds and are not attributable to the
change. Frame cadence from SwiftShader is not GPU frame rate; the animation
callback interval stays 16.7 ms because rendering is asynchronous, so the stage
spans and waiting counts are the signal. The scene is a small map without a
crowd, not a finished-RTS workload.
