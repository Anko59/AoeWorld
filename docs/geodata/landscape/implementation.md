# Landscape reference

## Objective and delivery boundaries

The map-quality design reaches players through the ordinary creator, immutable
package, shared scene and WebGPU/WebGL2/Canvas paths. This is not a competitive
symmetric generator. No economy, settlements, seasons or bridge building.
Source evidence describes circa-600 reconstruction limitations honestly; modern
natural-water geometry is evidence for a gameplay model, not ancient certainty.
France visual and movement qualification is still outstanding, and France
activation is a separate workstream.

## Versions before v1.0

There is no backward compatibility before v1.0. Each format has exactly one
current version, changed in place; other versions are rejected, not migrated.
After a format or generation change, regenerate local map packages and discard
client chunk caches.

| Contract | Current version | Any other value |
| --- | --- | --- |
| Map package schema (`MAP_SCHEMA_VERSION`) | 2 | Rejected by the strict reader |
| Generation recipe (`GENERATION_RECIPE_VERSION`) | 5 | Rejected; regenerate the package |
| Hydrology water model (`HYDROLOGY_WATER_MODEL_VERSION`) | 1 | Rejected |
| Compact chunk (`CHUNK_FORMAT_VERSION`) | 5 | Leading byte rejected |
| Gameplay and top-level protocol `VERSION` | 1 | No negotiation |
| Map job journal schema | 1 | Startup fails |

The strict package reader denies unknown fields and is the only reader. Every
environment field declares its own axis in its first pyramid level, and every
pyramid must end at one sample. Determinism properties (independently built
generators emit identical chunks, distinct seeds differ, forest routes reach
every node) guard the current output without pinning literal digests.

Compact terrain properties use five material bits followed by the biome and
physical flags, still inside the existing 32-bit word. This accommodates all
seventeen current materials, including water depth, Ford and ground variety.

## Composed landscape

One composition is the only generation path, for source-backed packages and for
no-source fallback maps alike; fallback relief, water and biome noise is only
the base input to the same composition. Authoritative typed, scalar, chunk,
resource and blocking queries share that composer.

- Shared reservations: a starting glade, which always clears every appearance
  channel and procedural resources, and one connector from it to the trail
  node of its cell, which is a corridor cleared only inside a large forest.
  Neither changes water or cliffs.
- Forest stands: analytic forests and groves whose number and size follow the
  real-world forest signal; see [forest amount](#forest-amount-and-large-forests).
  Sparse savanna is a separate mode whose density follows the same signal.
- Historical parcels: coherent integer parcels classify HYDE crop and grazing
  over source-valid land, without biome, forest or placed-tree input. Combined
  fractions cap at 100, retaining crop first. Parcels keep dressing off farmed
  cells but no longer cut stands: the same fractions already set how forested
  a region is, and parcel-shaped holes were rectangular artifacts in forests.
- Appearance: coherent canopy and forest-floor strengths, ecological palette,
  exposure and height band. Temperate-summer modeling uses source-height bands
  (1000/1800/2500/3500 m) and a 2300 m temperate/boreal/woodland treeline; it
  changes surface appearance, never heights, passability or provenance. Snow
  and rock ground follow the snow line (see [mountains](#mountains)), not the
  bands.
- Ground variety: the way Age of Empires II maps mix related terrains, open
  ground carries irregular patches of a second and third sheet from its own
  family. Temperate grass has worn-grass rings around a grass and dirt mix with
  small bare cores, plus broad darker (lush) patches; lush grass has lighter and
  worn patches; dry grass has the mix, bare cores and greener patches; sand has
  gravel and hardpan; rock has gravel and soil. Crop and grazing parcels are a
  little more worn, and at the subalpine band and above grass breaks to gravel
  instead of soil. Every grass family uses the same high-band threshold. Two integer value-noise fields on rotated lattices (about 11,
  5 and 2 tiles; 23 and 9 tiles; a 70-tile regional drift) decide it from the
  world tile alone, so patches are seamless across chunks and follow no chunk
  or sample grid. Forest floor, mud, snow, ice, shore, water and unwalkable
  tiles and climatic snow/rock cover are never varied. Uncovered ground keeps
  drawn variety. It is decided last and read by nothing: heights,
  water, passability, movement cost, resources and vegetation are unchanged.
- Decorations are non-blocking and never become resources, blockers or
  economy objects. A cliff decoration is only the sprite of terrain that is
  impassable by itself (see [mountains](#mountains)).

Non-tree resources need a free cardinal neighbor satisfying the physical
height/passability rules, and dressing cannot refill crop, grazing, non-land or
reserved cells.

### Mountains

Contour cliffs are part of the physical base terrain and depend on the
relief; the only non-geographic input is the reserved start area. The
starting glade uses geography and the central start position; its connector
also uses the procedural forest seed to reach that forest layout's hub.
Cliff exclusion depends only on whether any tile in the cell is reserved.
Pass noise and sprite variants use the geography key and world cell
coordinates, never the procedural seed. The model is the Age of
Empires II one, because that is the art the pack has: a cliff is a row of
pieces, each a three-by-three tile cell of impassable ground
(`SurfaceKind::CliffLedge`) with a `Cliff` decoration on its centre tile.
The mesh meets the uppermost crossed contour at the ledge.

A cell of the world-anchored three-tile lattice is a cliff piece when all of
these hold, evaluated from the four corner heights of the cell in game
centimetres (source height divided by the compression):

- steep: the rise across the cell is at least 8% (48 cm over 600 cm);
- on a contour: one of the contour levels, every 8 game metres, lies between
  its lowest and highest corner, so consecutive pieces follow the real contour
  with spacing determined by the source slope;
- facing the camera: the downhill direction is south, southwest, west, east
  or southeast on screen. Slopes that fall away to the northwest, north or
  northeast stay open, so a contour closing around a summit or a hollow is
  never walled all the way round;
- not a pass: continuous world-anchored noise (12-tile wavelength) leaves
  cells open when its value is below 116 of 256, in gaps at least one piece wide;
- all nine tiles are dry land outside the starting glade and its connector;
  any river, lake, ocean or shallow water (including a future ford) rejects
  the whole cell. Reserved cells receive no cliff face or additional blocking.

Other slope tiles retain their ordinary physical surface. Elevation steeper
than a 35% source grade is independently impassable `Cliff` terrain and may
carry a sprite when the whole cell meets the contour rules above; the
50% planar-slope test pins these visible faces. Start exclusions do not
make independently impassable source terrain traversable.
Tests bound cliff coverage to 1–12% on the 768-tile alpine fixture (grades
up to 22%). At least 99.9% of passable ground belongs to one four-connected
region reaching all four edges, with remaining pockets at most 36 tiles;
the same connectivity bounds hold around an isolated cone and hollow.

On the whole world, a level at 1,000:1 spans a kilometre and even the
Himalayas can fall below the first contour. The composed surface recovers
fractional height from the four land tiles meeting at each vertex. Three
rotated noise fields fold along their midlines to form ridges and spurs.
Their strength rises between 850 and 2,200 m and fades within six tiles
of water. Water and its first ring of banks keep their source corners.
The lift ranges from zero in valleys to eight levels at peaks. Existing
loose-rock footprints on raised ground carry up to two more levels of
exposed cliff face. The faces use the same vertices where footprints join.

Drawing, picking and province seat selection see the shaped surface. The
geographic sample still drives climate and drainage. Movement and combat
keep the source centre level, and every new ledge is already blocked by
rock. Source-backed worlds include the relief rule in their content hash,
so both navigation and the province atlas are baked with the new surface.

Summits and their mountains are described with [their art](../../assets/landscape.md#mountains-and-the-cliffs-of-the-ground).
On the world map a tile counts higher by 35% of its height over the shaped land
around it (at most 1.5 km) and lower in a valley, so snow follows the ridges; a
fall of 1 km inside a tile is bare rock. Level ground has a snow line up to
1.5 km higher where that line is above the one at 46°: such plateaux are dry.

Snow and bare rock follow an estimated warmest-month temperature, not biome
cells. Packages carry no temperature or precipitation field (a climate source
is proposed in issue #274), so one function, `warmest_month_millicelsius`,
estimates it from latitude and elevation: 22 °C at sea level at 46°, 0.65 °C
colder per degree toward the pole, 6.5 °C colder per kilometre. Latitude comes
from the package's centre and the tile's north-south position; a map without
a geographic request uses 46°, and the whole-world map its own equal-area rows
(`MapRequest::world_latitude`). A real climate field can replace that function.

- Snow lies on walkable ground where the estimate is at most 4 °C: a snow
  line of about 2,770 m at 46°, 100 m lower per degree toward the pole, 5,200 m
  at most, 1,230 m at 61.5° and below sea level from about 74°.
- Bare rock lies where it is at most 7.5 °C (about 540 m below the snow),
  unless the ground carries forest floor; no forest stands on either.
- Tundra vegetation is a second cold signal and lowers both lines by 150 m.
- Each line is moved by its own continuous world-anchored noise (40-, 13- and
  5-tile octaves, at most 384 m), so the edge wanders (over 100 tiles on the
  4% test slope) and follows no chunk, elevation-sample or vegetation-cell
  boundary.

Boreal and tundra lowlands below the line are summer grass and heath, where
they used to be snow in vegetation-cell squares; southern Finland at sea
level is green. Polar ice stays impassable `Ice`.

Loose rocks block every tile under the [measured ground extent](../../assets/landscape.md#loose-rocks)
of the native pile, including tiles in adjacent chunks. They yield no resource.
Chunk composition evaluates each anchor in the chunk and its one-tile border
once, then stamps the footprints into the passability used by walk caches and
packed navigation. The entire footprint must clear starting reservations,
resource approaches, shores and water. An open tile without
canopy or water carries one with a chance of 4.5% on bare rock, 28% within two
tiles downhill of a cliff piece (scree), 0.8% on snow, 1% in steppe, savanna and dry woodland
grass and 0.6% in desert sand, multiplied by a continuous 14-tile cluster
field that is zero over about half the ground and up to two in a cluster.
The alpine fixture keeps scree at least twice as dense as bare rock and
heavier below than above walls, with fewer stones on snow and none in lowland
meadow; steppe has 0.6%, a fifth of its
16-tile blocks bare. Exposed ground carries no other dressing.

### Forest amount and large forests

Forest amount is driven by "wildness", the share of potential forest that
survived in the year 600, in thousandths, evaluated once per 192-tile cell as
the mean of four probes 48 tiles around the cell centre:

- the potential-natural-vegetation biome says whether forest can grow
  (temperate, boreal and tropical 100%, Mediterranean woodland 55%, savanna
  for its scattered trees, steppe 30%, which is groves and no forest, treeless
  biomes 0);
- HYDE crop plus grazing percent, plus a quarter of the population per square
  kilometre, is the cleared share. It maps piecewise-linearly to wildness:
  0 → 1000, 2 → 860, 5 → 680, 8 → 540, 12 → 420, 20 → 300, 35 → 220,
  60 → 160, 100 → 120, 200 and more → 0: farmland keeps copses for its players;
- without a historical observation the biome default applies (temperate 500,
  boreal 750, tropical 850) with a seeded ±300 variation per cell, so maps
  without history still have more and less forested regions.

Modern land cover is not an input. Wildness is a modeling input for stand
number and size, not an observation of where individual stands stood.

Stands are analytic shapes in one continuously warped world coordinate space
(64- and 20-tile lattices, at most 15 tiles per axis), never clipped by a
cell, chunk or source-sample boundary:

| Stand | Lattice | Size | Where |
| --- | --- | --- | --- |
| Grove | 48 tiles, ±18 jitter | Two lobes, radius 5–18 tiles | Presence 0–42% of lattice cells from bilinearly interpolated wildness, scaled 0.5–1.5 by a continuous clumping field |
| Forest | 192 tiles, one per cell | Three lobes, main radius 26–70 tiles | From wildness 350; always present from 750 |
| Large forest | — | Main radius ≥ 48 tiles: about 9,000 tiles, 100 tiles across | Only from about wildness 600 |

Glades and paths exist only in large forests: a hub glade at the cell's trail
node, one to three interior glades linked to the hub, clearings of 14–18 tiles on a
40-tile lattice joined by paths three tiles wide (behind a solid rim of 6
tiles, so the forest keeps its outline), and trails about five
tiles wide from the node to the four neighboring nodes. They are cleared only inside
the large-forest domain (its lobes plus an 8-tile apron), so groves and
smaller forests are solid and every large forest is crossed. Blocking
resources are not placed on glades or trails.

On 768-tile uniform fixtures the tests hold the canopy share of wildness 60
under 3%, 450 within 7–22%, 700 within 18–38% and 1000 within 25–42%. A little
open ground stays sealed in small pockets between overlapping lobes.

A vegetation sample without a usable class (source nodata, typically beside
lakes and coasts) takes the nearest usable class within 32 samples and keeps
fallback provenance. Only when none exists does the seeded no-source biome
noise apply; its 32-tile cells used to appear as chunk-aligned squares of
unrelated biomes inside real forest.

### Shorelines and shore band

Lakes and seas are never read as raw source cells. Rivers use
[persisted source lines and playable fords](../rivers.md). Prepared categorical coverage (1024
samples in overview packages), modeled lake/ocean hydrology and the seeded
no-source lake and river blocks all pass through one deterministic shaping
step (`crates/map/src/terrain/shoreline.rs`). A tile reads the grid at a
mildly warped position, blends the wet/dry state of its four surrounding
source cells bilinearly and compares that wetness with a noisy threshold
around one half, so corners are rounded, staircases become diagonals and
straight runs gain bays and headlands. It is pure integer arithmetic on world
coordinates, keyed by the geography key only: chunks, halos and point queries
agree by construction and the procedural seed never moves water.

These are modelling choices, not observed geography:

| Choice | Value |
| --- | --- |
| Shaped grids | Cells at least three tiles wide; finer grids keep their exact nearest-sample water |
| Protected core | Wetness at or above 0.92 is always water, at or below 0.08 always land (0.83/0.17 for four-tile cells, 0.77/0.23 for three-tile cells) |
| Threshold noise | Bilinear value noise at 2.5 cells (32%), 0.8 cells (30%) and five tiles (38%, at most two tiles), through a monotonic soft gain; never beyond the core |
| Warp | One bilinear octave per axis on a 16-tile lattice, at most 2.5 tiles and 0.65 cells; it gives few-tile cells (30 km maps) a visible bend |
| Shoreline reach | At most `0.42 * cell + 2.5` tiles from the half-wet contour of the source cells: under one cell from five-tile cells up |
| Diagonal cell pairs | Joined by a ridge so rasterised channels are not cut at corners |
| Beach and bank | Passable land has sand within one to three tiles of lake, ocean or shallow water (always one, usually two, three where the band widens); river banks use textured dirt in a noisy one-to-two-tile band; rock, snow and ice shores keep their material |
| Shallow rim | Lake or ocean water within one or two tiles of land takes the `Shore` material while keeping its water kind |
| Medium water | Lake or ocean water whose nearest land is beyond the rim and within five, six or seven tiles (varying along the shore) keeps the `Water` material |
| Deep water | Lake or ocean water with no land within that medium reach takes the `DeepWater` material |
| River depth | River water touching its bank takes the `Shore` material, midstream water `Water`; rivers are never deep |

The warped segments joining four-adjacent wet cell centres lie in the
protected core, wide enough that the nearest tile row is always water, so
source coverage cells stay connected; detached ponds or islets may appear
only inside the shoreline reach. Mapped natural lakes keep their exact sampled
mask, preserving source bays and islands without procedural warp. Modeled water
keeps its surface level, kind and provenance from the wet cell that owns the
tile. With mapped hydrology, only categorical ocean coverage remains as fallback;
coarse HYDE inland coverage cannot fill bays or islands outside the mapped lake.

Shaping is physical: it decides `water`, and therefore passability, edges,
start search and navigation. The shore band is composition: the beach and
bank clear canopy, forest floor, trees and decorations like any other
reservation and change only material. Water depth, including the shallow rim,
changes only material: kind, provenance, heights and passability are preserved.
The land band and generated river fords are walkable; ordinary water,
including `Shore` water, is not. The renderer draws `Shore`, `Water`,
`DeepWater` and `Ford` with their own water sheets
(see [landscape art](../../assets/landscape.md)).

### Tree visual families

Source-backed tree families are part of generation. Raw potential natural
vegetation (PNV) classes map as follows:

| PNV class | Visual family |
| --- | --- |
| 8, 15, 17 | Conifer |
| 13 | Broadleaf |
| 9 | Coherent modeled 16×16-tile stands, 50:50 broadleaf/conifer |
| 14, unknown or missing | Biome fallback |

The biome fallback is Boreal → conifer, Tropical → tropical, Woodland/Savanna →
dry scrub, otherwise broadleaf. Non-tree resources carry the `Generic` family.
Families are semantic intent, not approval of conifer, scrub or tropical art;
the renderer falls back to approved broadleaf frames (see
[the rendering ADR](../../adr/0004-rendering.md)).

#### Real-package observations

Measured 2026-10-14 with generator revision
`853efcb0a9449ccfca11e4c2f44c737a5a1d7816`. Requests were extracted unchanged
from stored France `52f51c96…` and Finland `5a63a78c…` manifests: respectively
46.2° N, 2.2° E, 1,200 km and 61.5° N, 25.5° E, 30 km; both 600 CE,
30:1 compression, seed 1, and the single current `circa600_v1` request profile.
Sequential Dockerized `make map-generate` runs reused the landscape worktree's
geodata cache. A temporary cached-catalog adapter avoided metadata HTTP;
all nine source digests matched the stored manifests, with zero download bytes.
The adapter was removed afterward. Both regenerated packages passed
`make map-verify`:

- France: `52f51c964d807e1aec7f06a725cc3c86aeaaeceae68d4571c70ac56971ac1909`.
- Finland: `9300e457f2719284b664a65f65c989be3ab5290b0e94e9c18524a5330284fa57`.

A temporary measurement helper ran through `make map-test`, using verified
resident pages and ordinary `landscape_chunk_with_cancel` composition, without
activation or depletion overlays. France sampled chunks `(39i,39j)` for
`i,j = 0..16`: 289 chunks, 295,936 tiles. Finland enumerated all chunks
`(i,j)`, `i,j = 0..15`: 256 chunks, 250,000 tiles, including partial edges.
The raw class was read with `source_biome_class_with_cancel` at each emitted
`ObjectKind::Tree` tile; these are tree-conditioned counts, not page histograms.
Every sampled chunk round-tripped the current compact codec, version byte 5.

| Map | Trees | Raw PNV class → tree count | Tree family → count | Biome fallback |
| --- | ---: | --- | --- | --- |
| France sample | 18,286 | 0: 416; 4: 1,931; 9: 5,706; 13: 10,233 | Broadleaf: 13,499; conifer: 2,856; dry scrub: 1,931; tropical: 0 | 2,347 / 18,286 = 12.83496% |
| Finland census | 43,001 | 0: 681; 8: 936; 9: 16; 15: 41,368 | Broadleaf: 23; conifer: 42,978; dry scrub: 0; tropical: 0 | 681 / 43,001 = 1.58368% |

All other raw classes had zero trees in these enumerations. Fallback counts
mean the biome-family branch: classes outside 8/9/13/15/17, including class
0 (nodata), rather than a single fixed broadleaf default. Class 9 yielded
2,850 broadleaf / 2,856 conifer in France and 8 / 8 in Finland, consistent
with modeled equally likely stands, not a required exact botanical proportion.
Class 13 supplied France's 10,233 direct broadleaf trees; Finland's classes
8/15 supplied 42,304 direct conifers. France's 416 nodata trees were broadleaf;
Finland's 681 were 15 broadleaf / 666 conifer through the resolved base biome.

Class 4's legend says “warm-temperate evergreen and mixed forest”, yet its
Woodland fallback produced all 1,931 France dry-scrub trees. This follows the
published mapping; the visual family's ecological plausibility is unqualified.
Finland had no class-13 trees, and tropical trees appeared in neither map.
France's full PNV grid contains four class-8 samples and one class-15 sample,
but neither supplied a tree in the bounded sample; their absence here does
not establish whole-map absence. The helper was removed before the docs-only
commit. These native observations do not qualify rendering backends,
historical botanical accuracy, or finished RTS performance.

## Chunk wire

`/maps/{hash}/chunks/{x}/{y}` always serves one compact format, version byte 5.
`CompactChunk::encode`/`decode` take and return `LandscapeChunk`, with one
`CompactChunkError` type. All fields are little-endian; appearance is mandatory.

| Record | Bytes | Contents |
| --- | ---: | --- |
| Header | 7 | Version u8; tile, resource and decoration counts u16 |
| Tile | 35 | 20 terrain bytes (including 2 observation bytes), world x/y i32, canopy u16, floor u16, palette, exposure, height band |
| Resource | 22 | 21 node bytes plus visual family |
| Decoration | 11 | x, y, family (0 shrub, 1 grass, 2 stone, 3 cliff piece, then plant families), variant, orientation |

At most 1,024 of each record decode to 69,639 bytes, below the 128 KiB limit.
The decoder rejects invalid counts, lengths, enums, strengths and orientations,
duplicate or unsorted cells, and resources or decorations without a present
tile. The client cache holds only composed chunks.

## Starts and navigation

Where the seats of a match start is drawn from how well the land receives
people (`welcome.rs`): 0 on ice, desert, tundra, land above 4,200 m and
rainforest nobody lived in; elsewhere a base by biome (temperate and woodland
800, savanna 500, tropical 350, boreal 300, steppe 250, a fifth of it where
HYDE has no people) plus up to 600 for the population of the year 600, 1000 at
most. Land masses get seats by their summed welcome, from half a seat's worth
up; within one, each seat is the best of 32 samples drawn by welcome, by
distance to the nearest rival times welcome. Maps without a vegetation source
share seats by area. Up to 8 seats on a single land mass stand on a ring
instead, at equal distances from their rivals whatever the land.

`search_start_checked(config, max_chunks, cancelled)` is the only start search.
Every start needs a clear 5×5 footprint, at least 256 reachable tiles, and a
bounded exit certificate (64 tiles, or toward the edge on small maps); see
[render polish](../render-polish.md) for the exact bounds. Exhausted bounds or
cancellation are not proof of absence.

Navigation has one behavior: equal-f ties prefer the greater actual cost
(progress priority). Walkability uses the single composed tile-and-node query.

## Server and creator

The default package directory is `local-assets/map-packages`. Pages are read
only as `{level}-{x}-{y}.json`. Source qualification accepts only the current
recipe. The web creator has no landscape-profile choice.

## Frozen geographic camera targets

These are review targets, not claims that a source feature was retained.
Projected tile centers must be calculated using each package's actual CRS; do
not guess an equirectangular tile coordinate or shift a bookmark to hide defects.
Capture identical viewport, camera direction and normal/distant zoom settings
before/after, and record computed coordinates in private capture metadata. The
France request is `local-assets/requests/france-30to1.json` (centre 46.2 N,
2.2 E; 1,200 km square; 30:1); regenerate its package into
`local-assets/map-packages/`. Neither private pixels nor screenshots belong in Git.

| ID | Latitude N | Longitude E | Intended view |
| --- | ---: | ---: | --- |
| central_lowlands | 47.50 | 1.50 | Meadow/woodland composition |
| heavy_forest | 48.45 | 2.65 | Fontainebleau woodland |
| mediterranean | 43.60 | 5.10 | Dry scrubby grove landscape |
| atlantic_beach | 44.65 | -1.25 | Traversable dry beach and shallows |
| rocky_coast | 48.70 | -3.80 | Brittany rock/coast boundary |
| seine | 49.05 | 1.55 | Seine reach |
| loire | 47.25 | 0.45 | Loire reach |
| garonne | 44.25 | 0.30 | Garonne reach |
| rhone | 44.15 | 4.75 | Rhône reach |
| alps | 45.85 | 6.80 | Treeline, rock, snow and cliff bands |
| pyrenees | 42.80 | 0.15 | Ridge, valley and traversable pass |

Freeze zooms against the supported client range during capture rather than
assuming an unsupported numeric zoom. Missing or unrendered rivers fail the
river view; lakes are not a substitute.

## Budgets and acceptance

Do not relax the 512-chunk/128 MiB cache, 64 requests, 24,576 terrain triangles,
64 MiB instance buffers, backing-store limits or existing performance baselines.
Atlas base pixels: at most three 2048-square RGBA pages (48 MiB), two terrain
and one object/unit, at most 2,048 selected frames; account CPU/restoration copies
(see [atlas design](atlas-design.md)). Feature pages cover 256-square game tiles
and decode to at most 1 MiB. Compact chunks decode to at most 128 KiB. Overflow
and missing required pages fail.

Forest fixtures require 16 seeds, 85–95% core density, no exterior occupancy,
fewer than 1% eight-neighbor singletons, canopy share rising with wildness
within the bounds above, no straight axis-aligned stand edge of a chunk side,
no glade or path outside a large forest, and connected open ground at
wildness 1000. Report actual coverage and connected open space on real
packages; sparse savanna is separate.

Record commands and outcomes for each stage; no synthetic pass qualifies France.
A handoff states the exact revision and tree state, hooks, focused gates,
`make preflight`, assets, map/native/WASM/browser/E2E/performance/fuzz checks,
creator/geographic suites, the activated source URL/hash for memory, reference
packages for movement, and unqualified external checks. No CI claim without
revision-bound CI evidence. Keep screenshots and original art private.

## Source preparation

Overview packages always sample independent field axes
(`OverviewFieldAxes::LANDSCAPE`): elevation, year-600 history, potential vegetation and categorical water, all on
1024-sample grids (469 m per sample on the 480 km Large map; they were 128-sample
grids, 3.75 km per sample, before). The
server creator plan, the `map-generate` CLI and the worker JSON all carry these
four axes; the worker rejects out-of-bound axes and an elevation axis that does
not match `samples_per_axis` before any acquisition, and the server rejects a
worker package whose field axes differ from the request. The 1024 elevation cap
applies only to this field-local preparation; detailed preparation keeps its
coupled 128-sample overview context and its direct 128 cap. Field-local source
locks append `;axes=E/V/W/H` to their preprocessing identity.

The creator and CLI default to Automatic overview hydrology. A single projected
footprint decides coverage before any cache or source acquisition: covered areas
use pinned HydroLAKES/HydroRIVERS, while uncovered areas use the ordinary overview
and record `outside_river_coverage` in the package and job result. The creator
shows that note. Explicit With rivers and detailed preparation reject uncovered
footprints precisely; Without rivers remains available everywhere. The validated
footprint is carried into sampling rather than projected again. The opened river
layer must match the same SHA-pinned extent and query padding.
`AOE_MAP_HYDROLOGY_MODE=vectors` requests rivers explicitly.
`PreparedHydrology::prepare_vectors` uses prepared overview context without
WorldCover catalog or raster work. Typed evidence and modeled water share the
1024 axis, as do categorical ocean and vegetation; coarse inland coverage is cleared,
and modern land cover is class-0 nodata,
not an observation. Axes, mode and lock counts (7 overview, 2 vector) are defined
in `aoe_map` environment/preparation and used by geodata, worker and server.
Cancellation is checked before publishing the manifest; orphan immutable pages
are not a published package.

`make map-country-probe` (`source-country-probe`) reports ordinary start work and
four fixed 256 m local orders on one external 30:1, 1,200 km package. It keeps
limit, unavailable and cancelled outcomes distinct, never relaxes the canonical
50k/1:1 qualification case, and qualifies neither live activation nor hardware.
Its physical-blocker diagnostics, bounded connected-land observation, native
local orders, three-backend `make test-country-source` capture and one live
controller order are recorded in [country qualification](country-qualification.md).

## Open limits

Full-sheet seamlessness, expanded-art and shadow review, decoration drawing,
France capture/movement/memory, source-query cost, CI and dedicated-hardware
qualification remain open. Per-cell/page vector geometry scans have no work
counter; their worst case under current feature caps is unmeasured.
