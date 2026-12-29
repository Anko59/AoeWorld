# Definitive Edition conversion

Every spawned unit kind, worker role and wildlife pose uses one DAT-driven
importer. The actor table has 734 slots including [regional wildlife](wildlife.md)
and four hand-bound projectiles. `make assets-unit-table-de` regenerates their numeric metadata,
while `make assets-import-de` writes the private pixel pack. Semantic bindings
name unit IDs and actions; image sources, drawable deltas and timings come
from the DAT. See [the unit contract](units.md) for lifecycle selection.

## Source resolution and timing

The installed graphics inventory has x1 hero SLDs only. The x2 inventory is
limited to small-tree variants; there is no higher-resolution version of the
selected hero. Consequently x1 is the highest source resolution available for
this conversion. Preserve every native pixel, crop transparent margins, adjust
the hotspot, and never scale down to make the atlas fit. Source images, derived
packs, previews and source digests stay in ignored local storage.

The importer checks the selected graphic records in `empires2_x2_p1.dat`.
The 16 native headings each contain 45 idle, 30 walking, 45 attack, 45 death and
30 decay cells. All source cells are retained, including each SLD's extra final
cell; runtime timelines address the declared direction blocks. Native durations
are 3.5/45, 1.1/30, 1.6/45, 1.85/45 and 1 second respectively. Rounded catalog
milliseconds remain descriptive; playback uses fractional DE durations.

## Bounded residency

Unit, building, resource and terrain cells use on-demand residency rather than startup placement of every
animation. Each independently compressed cell retains colour, owner weight and
shadow planes in bounded, hashed pack chunks. The browser requests current
visible cells first and two phases of lookahead in the current direction.

A tile allocator admits cells to paired colour/mask pages. Two pixels of
padding on every side are included before rounding up to 16-pixel columns
and eight-pixel rows, with a minimum size of 32 × 32. Current demand and
actual animation substitutes stay pinned for three render turns. The cache
starts with four pairs and grows for visible demand, up to 512 MiB including
startup layers; lookahead cannot trigger growth. Growth preserves installed
pixels and waits for outstanding WebGPU work to retire. At most one old texture
can overlap the new allocation (below 1 GiB of atlas payload, or 896 MiB with
the current eight startup layers). Driver allocations, framebuffers and upload scratch are additional.
The renderer's independent absolute cap remains 64 layers / 1 GiB.

On WebGPU a loop of recently evicted animation cells can trigger either
expansion even when the allocator still has eviction candidates. In a
two-second window, at least 32 visible reloads must total at least 4 MiB of
aligned colour and mask writes. A reload counts only within 12 seconds of
eviction. A 4,096-slot table keeps the most recent ID and time per slot.
Collisions forget an eviction. The first expansion takes the standard
16-layer atlas from 256 to 384 MiB and the second takes it to 512 MiB.
Each expansion clears the table, so the second needs fresh evidence or
exhausted unpinned space. WebGL2 and Canvas keep their existing growth
rule because they retain a CPU copy.

Missing animation phases use a resident cell from the same pose, facing and
DAT part, retaining that cell's geometry. If any visible layer has neither its
current cell nor a valid substitute, presentation keeps the previous complete
frame while input, networking and uploads continue. Residency changes invalidate
the render identity without discarding its displayed positions. Terrain cell
addresses and their shader directory must both be queued before presentation.

In a wide detailed view with a populated frame, the client can also look for
art along the predicted pan. When the camera settles, it samples a band half
a viewport wide on each side for a short time. Only actors the client already
knows about contribute. Missing visible layers come first, followed by up to
64 hints and then improvements to poses with usable substitutes. Offscreen
hints neither add draw or pick targets nor change viewport subscriptions.

Encoded cache data plus request reservations are capped at 96 MiB, with at most
four concurrent requests and 64 MiB in flight. A render turn decodes/uploads
at most sixteen cells / 8 MiB, allowing one individually bounded larger cell.
Paired uploads reserve two queue slots before either plane is written. When a
chunk leaves demand, spare capacity can keep its encoded bytes for 20 seconds
to cover a pan back. A reply that arrives after demand ends gets no grace
period. Empty demand or leaving detailed view releases the encoded cache.
Requests reclaim out-of-demand chunks first, then the least recently used
chunks still wanted. A working set larger than the budget cannot block them.
Requests are hashed and bounded before decompression; stale completions belong
to their original asset state. WebGPU and WebGL2 receive subrectangle uploads;
Canvas and context restoration retain the same current physical pixels.
Failed or timed-out chunk fetches release their reservations and retry with
250 ms exponential backoff capped at eight seconds, under the same four-request
and byte limits. Successful acceptance clears that chunk's retry state. While
art is unavailable, a valid resident phase or the last complete frame remains.
WebGL context loss defers GPU patches while retaining both planes in the owned
CPU atlas; restoration re-uploads all resident cells. Invalid metadata, hashes
and decoded payloads remain fatal errors rather than publishing corrupt art.

This design bounds the asset working set. Synthetic tests do not establish
finished RTS performance or dedicated hardware qualification.

## Local pressure evidence

The local original-art proof uses 2,000 synthetic unit snapshots of 24 kinds,
66 building records, a 1280×720 viewport and software WebGPU. At zoom 0.35 / 0.25,
reported renderer textures peaked at 260.4 / 260.4 MiB, WASM memory at
120.25 / 127.75 MiB, and summed Chromium RSS at 1547.7 / 1614.4 MiB. RSS counts
shared pages more than once; reported textures exclude driver overhead and
retiring allocations. This particular scene did not require atlas growth.
The over-budget cache regression and backend pixel tests exercise growth.

Median frame intervals were 1277.8 / 989.8 ms, versus 644.3 / 694.3 ms before
repair, when sprites could be missing. These are observations on a contended
software renderer, not a speedup or finished RTS performance claim. Units are
on screen but densely overlap and are occluded by buildings. The proof checks
that frames keep advancing, native streaming stays healthy, WASM stays within
512 MiB, reported textures within 520 MiB, and summed RSS below 4 GiB.
Dedicated hardware and a complete late-game match remain separate qualification.

The camera's actual minimum is 1/4096, where the client intentionally uses
strategic clusters. An additional proof runs the 0.1 sprite cutoff, minimum map
view and a return to 0.25 sprites. Median frame intervals were 401.9 / 16.8 /
922.4 ms; peak summed RSS was 1649.2 MiB. All 2,000 units and 66 buildings
remained in four strategic clusters, native residency stayed fixed in map view,
and native failures remained zero throughout. This four-chunk fixture supplies
no country-wide terrain raster, so it does not qualify geographic map rendering.

## Validation and measurements

Synthetic fixtures cover source topology, all native direction blocks, phases
above 31, fractional animation/death timing, atlas growth, aligned masks and
malformed input. `make test-assets-de` also reads the licensed hero's real DAT
and all five SLDs, requiring distinct animation cells in every direction.
`make test-assets-pack AOE_ASSET_PACK=...` proves complete real metadata placement
against the same runtime packer. Real assets never become portable fixtures.

Per-commit measurements, commands and local video paths are recorded in
`reports/assets/de-full.json`. The General conversion's DE overlay is about
131 MiB, compared with the earlier approximately 103 MiB overlay. This does not
include the trial base pack, which is still required by other art categories.

The first same-backend local comparison connected in 23.28 seconds after
conversion versus 60.78 seconds in the retained before build. Owned GPU texture
payload was 340,152,320 versus 138,825,728 bytes (320 versus 128 MiB of atlas,
plus render targets). Median castle-view frame-callback CPU time was 9.8 versus
14.8 ms; this excludes GPU completion. These single shared-machine software
WebGPU runs are observations, not a controlled benchmark. The retained before
binary's exact source revision is unverified; the local report records that limit.

General footage uses ordinary training and game orders. Performance gates use
their existing synthetic workloads and do not qualify dedicated RTS hardware.
## Siege stones

Mangonel stones now use `p_mangonel_x1.sld`, retaining all 30 native rotation
cells in one direction row. Playback uses elapsed authoritative flight time
and the DAT's fractional 1/60-second cell duration. The scene stops drawing a
shot at its authoritative impact tick. Native source resolution is retained;
the installed higher-resolution variants are small trees, not projectiles.

The DAT has two graphics with this debug filename. Select sprite 4500 explicitly
and reject ambiguous identities, changed timing or topology. The importer
requires the source and all 30 cells; the client also rejects partial or extra
cells. Renderer tests draw the final cell from the single row, while scene tests
visit every phase over two loops before checking impact removal.
`make test-assets-de` includes the real stone source alongside hero and house
checks. The current simulation has a Mangonel, with no Onager or Scorpion unit
kind to qualify. Other unit, projectile and trial dependencies remain active work.

## Buildings in one pass

The same private import resolves all gameplay building ages and bridge pieces
from numeric DAT IDs. Every drawable native cell is chunked; building layers
keep their independent DAT timelines instead of sampling large ambient loops.
Recipes include nested annexes, damage, construction and destruction/corpse
states. See [the building contract](buildings.md) for residency and lifecycle.


## Terrain, resources and trees in one pass

The current DAT terrain directory is a validated chain of 200 records. Its 134
nonempty terrain records reference exactly the 85 installed DDS textures. One
importer decodes BC1, BC3, BC7 or masked 32-bit RGBA, splits the full native level
into 256-square cells and generates separate box-filtered view levels down to
16 pixels. Native texels are retained unchanged. No farm-specific downsampling
or hand-maintained terrain filename list remains. Numeric semantic bindings
select DAT terrain IDs, including natural rock 40 and soft snow 124.

The manifest declares each terrain's source, native dimensions and DAT repeat
period. This is a planar texture, not a classic diamond montage. Canvas, GLSL
and WGSL invert the diamond coordinates into the same planar cell and local
coordinates, including cells crossed within a world tile and negative positions.
The existing two reserved atlas rows hold the active level's frame directory;
residency changes update those rows without replacing the texture array.

Visible terrain cells share the growing native cache with every other sprite.
The client selects a level from projected texel density, then coarsens until the
terrain demand occupies at most 16 MiB of colour tiles, including allocation
padding (32 MiB including their paired masks). The total atlas payload stays
within the 512 MiB native residency cap. This is a residency bound, not a claim that every native texture
can be displayed simultaneously at full resolution. Every source level remains
in the private pack and can be requested when the view permits it.

Resource identities, twenty tree species, fifteen plants, fallen wood, stumps, loose rocks,
cliffs and six fish resource identities use the shared DAT composition resolver.
All native cells, drawable layers, offsets and DAT timing are retained. The DAT
reserves 25 cliff variants while the installed current SLD has 24 drawable
cells; the runtime uses those 24 cells and retains the DAT metadata. Extra
terminal fish cells remain in the pack; they do not lengthen the DAT loop. Resource
bodies and depletion states share visible demand, eviction, fog and geometry
with the other native art. Empty DAT states stay empty. Farm terrain 7 uses the
same planar directory and ordinary foundation blending as other ground.
Completed building and fish categories select their sources exclusively through
DAT recipes; their old supplemental startup selectors and sampled-output
fixtures have been replaced by complete native geometry and inventory tests.

`make test-assets-de` checks all 85 licensed DDS sources and resource graphic
inventories. Synthetic tests cover BC7 channel order, BC3 four-colour endpoint
ordering, pitched RGBA, native texel retention, view budgets, eviction, and
planar pixel selection through Canvas, WebGL2 and WebGPU. Per-commit validation
uses focused tests, `test-wasm`, `lint`, `structure-check` and `perf-ci`; shipping
owns E2E and preflight. These checks do not qualify dedicated hardware.
