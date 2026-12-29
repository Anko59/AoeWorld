# Deterministic client frame work

`make client-frame-bench` runs the client's own WASM animation callback against
a frozen, current-recipe map package. It reports integer work per frame, with
terrain, sprite, WebGL submission and upload-pressure rows. Descheduling does
not add work. No wall-clock timing or statistical CPU sampling contributes to
the score. Keep the vector: bytes, triangles and API calls have different units
and must not be added into an invented instruction or millisecond estimate.

For wall-clock frame intervals during a fast pan and a crowded hold on a
restored match, use the [saved-game mode](https://github.com/Anko59/AoeWorld/blob/d360f8325084651748fa3c7d787f5a06ad2b06aa/docs/performance/client-stutter.md).

## Run

Original assets, generated packages, reports, screenshots and videos stay outside
Git and images. The package directory must contain the current manifests and
their environmental pages. Absolute asset symlinks must become relative before
Docker can resolve them. This measurement used the current Mekong recipe 4,
package `4d9cb16c1c286a5b29ba1d94e70371af966ac7a130a1c3c0f6bcbe95f3b5b683`.

```sh
make client-frame-bench CLIENT_FRAME_BENCH_ARGS='--package-directory local-assets/map-packages --content-hash 4d9cb16c1c286a5b29ba1d94e70371af966ac7a130a1c3c0f6bcbe95f3b5b683 --asset-pack local-assets/packs/8f7abe8c330d7fd710daa076c8ef07de65f8973feed59b99f4d01f9cbc9c4530 --compile-load --out .cache/client-frame-bench/dev.json'
```

The target builds and binds a private `frame-bench` client, builds the server,
starts a disposable server on an unused localhost port and runs pinned Chromium
in Docker with WebGL2/SwiftShader. The normal gameplay bundle is not replaced.
The optional `--compile-load` adds three trials during an owned Dockerized Make
compilation after three baseline trials; without it there are three trials.
The compiler builds the server and harness with release fat LTO and one codegen
unit. Each invocation owns a fresh temporary Cargo target and an unused unique
cfg argument, preventing an object-cache hit from replacing the compiler load.
Its log must show compilation starting, and its Make process must remain alive
before and after every loaded trial. The owned process group is terminated at
the end, then its owned target is removed. Other work on this shared host is
not controlled; baseline means no
additional benchmark-owned compiler, not a qualified quiet machine.

Reports retain every frame, run means, `(max - min) / mean * 100` spread and the
worst spread for any corresponding frame/counter. Both must be at most 1%.
Zero-work rows have zero spread only when every observation is zero. Different
frame counts, counter shapes, WASM, bridge or chunk identities fail. Reports
identify the server and client revisions, dirty source diff digests, asset
manifest digest and served artifact/input hashes. Inspect the raw run files
after failures; failed or incomplete captures never earn repeatability credit.

## Fixed workload and boundaries

Browser viewport is 1280 by 720, DPR 1, with the ordinary HUD/canvas layout.
Given map midpoint `(c,c)`, the script holds
eight rendered frames at each of these views:

| Hold | Camera | Zoom |
| --- | --- | ---: |
| 1 | c, c | 1 |
| 2 | c+32, c+16 | 1 |
| 3 | c+32, c+16 | 0.25 |
| 4 | c-32, c-16 | 0.25 |
| 5 | c-32, c-16 | 1 |
| 6 | c, c | 1 |

The fixture disconnects authority and clears gameplay actors, selections and
orders. Map resources and original terrain/native art remain. World dimensions
come from the package, and animation time is fixed at 1000 ms. This is a map
rendering workload, not a saved army, evolving economy or HUD stress test.
Chunks in a bounded halo of the script are fetched in fixed coordinate order
and installed through the existing surface-fixture decoder.

Before each hold, native requests/uploads settle, with five consecutive upload
free callbacks and a successfully rendered scene. The CPU prepared scene is
then discarded, so the first counted frame includes its rebuild and the next
seven exercise reuse. Every counted frame must execute its expected scene
build and submit nonempty draw work. There are exactly six builds and 48 draws.
Native network/decode warmup is outside the metric, like restore/warmup in
[save replay](../scale/save-replay.md). It is not a cold-loading benchmark.

GPU completion is a barrier outside the score: finish, yield through browser
event-loop turns, and poll the real renderer fences until its queue is empty.
WebGL fences do not become observable merely by issuing a synchronous finish.
The barrier prevents queue pressure from skipping frames under different load.
Wait iterations and completion polling are excluded, not converted into work
or latency estimates. GPU execution, fragment cost and driver instructions are
not measured.

After each rendered frame and its completion, a separate upload-pressure probe
writes sixteen identical one-pixel RGBA patches to page 7's final texel using
the native streamer's atlas-batch boundary. It reports checks, calls and bytes
separately from the frame. This controlled probe exercises round one's change
even when all scene textures are resident. It runs only in the private benchmark
artifact and is not a claim about the frequency of uploads in a real match.

| Counter | Meaning |
| --- | --- |
| terrain.demand_tiles | Actual tile-loop visits in native terrain demand, including retries at coarser levels |
| terrain.textured_triangles | Triangles passed through the material-texture assignment loop |
| terrain.cliff_faces | Face inputs examined for cliff demand when native cliff art exists |
| terrain.projected_tiles | Terrain inputs to a new client prepared scene |
| terrain.scene_builds | Client prepared-scene constructions |
| sprites.inputs | Resource and unit inputs to the shared sprite emitter |
| nature.art_entries | Recipes read to find the art of trees, plants, rocks and cliffs, one for each one found |
| webgl.error_checks | getError calls during the counted callback |
| webgl.texture_uploads / texture_bytes | RGBA8 subimage calls and bytes submitted during that callback |
| webgl.buffer_upload_bytes / buffer_allocated_bytes | Actual instance-buffer uploads and bufferData allocation bytes |
| webgl.draw_calls / instances | Actual instanced draws and submitted instance counts, including extra passes |
| upload_probe.* | Separate controlled burst: checks, patch calls and RGBA bytes |

Rust counters and driver exports are compiled only with `frame-bench`; normal
play has no counter storage, increments or benchmark exports. JavaScript API
wrappers exist only in the browser driver. The measured build pays checked
integer increments and JS wrapper calls, so its latency is not comparable with
an ordinary gameplay build. Counters observe selected work, not all allocations,
all client instructions, browser layout, GPU time or finished RTS performance.

## Historical comparisons

Use the same current server/packages for historical clients: the parent of
round one predates the current map recipe. Build only their instrumented client
artifacts in isolated checkouts, with private Cargo targets. The instrumentation
is exactly the benchmark's own client/rendering diff: the commit that added
`frame_bench.rs`, limited to those two crates. It contains no other client
change, so a historical client differs from its revision only by counters and
driver exports. Do not diff against a dev revision: that imports unrelated
later client work.

```sh
C=$(git log --diff-filter=A --format=%H -1 -- crates/client/src/playground_fixture/frame_bench.rs)
git diff "$C^" "$C" --binary -- crates/client crates/rendering > .cache/metric-instrumentation.patch
git worktree add --detach .cache/metric-revisions/parent cca6bbd9da2bafbc467316fe9d386d46f5cbd51b
git worktree add --detach .cache/metric-revisions/round1 3e210b830a572258d660f4fd16152fb0e151881f
git worktree add --detach .cache/metric-revisions/round2 9071ef4b2022358e128c70b4350d224fe5a61f83
for r in parent round1 round2; do
  git -C ".cache/metric-revisions/$r" apply --index "$PWD/.cache/metric-instrumentation.patch"
done
git -C .cache/metric-revisions/parent apply "$PWD/docs/performance/client-frame-bench-parent.patch"
git -C .cache/metric-revisions/parent add crates
```

The patch applies cleanly to all three revisions. The parent additionally needs
the committed [parent delta](client-frame-bench-parent.patch): it replaces the
probe's unavailable `with_game_atlas_updates` wrapper with the same sixteen
direct `update_game_atlas` calls and exposes the existing inline fence-drain
loop as a `poll()` method for the unscored completion barrier, leaving the
original render loop unchanged. This is the pre-batching production boundary.
Staging the paths makes new files appear in the recorded source diff. There are
no revision branches in the committed benchmark. For each checkout (example
uses `round1`):

```sh
make client-frame-bench-client-build CLIENT_FRAME_SOURCE="$PWD/.cache/metric-revisions/round1"
make client-frame-bench CLIENT_FRAME_BENCH_ARGS='--package-directory local-assets/map-packages --content-hash 4d9cb16c1c286a5b29ba1d94e70371af966ac7a130a1c3c0f6bcbe95f3b5b683 --asset-pack local-assets/packs/8f7abe8c330d7fd710daa076c8ef07de65f8973feed59b99f4d01f9cbc9c4530 --client-package-directory .cache/metric-revisions/round1/.cache/client-frame-bench/pkg --out .cache/client-frame-bench/round1.json'
```

Verified 2026-11-13 on branch `perf/client-metric` for `cca6bbd9d` (parent) and
`3e210b830` (round one): the commands above applied cleanly and the counters
match the reported ones: the complete scored counter sets of both fresh runs
equal the retained reports (parent: 32 probe checks, round one: 1, 4678.333333
demand visits per frame, 0% spread). Only the report's source-diff digest differs
from the earlier reports, because the committed driver is rustfmt-formatted;
the code is the same.
