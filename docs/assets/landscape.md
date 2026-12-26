# Reviewed landscape catalog and candidates

Catalog v27 keeps approved art separate from discovery. Required sources are
the five base terrain sheets. Optional full conifer 4654 and palm 4653
prefixes, three water depth sheets, four ground-variety sheets, rock 15033,
soft snow 15026 and ice 15024 bring the [ceiling](../assets.md)
to 1,589 frames (1,474 terrain/115 objects including cliff faces).
The existing runtime cap remains 2048 frames and three 2048² RGBA pages/48 MiB;
terrain occupies pages 0/1 and objects page 2. Counts are not packing proof.
Private original-manifest extents must fit with no overlap, truncation or cap change.
Family 0 and absent-species fallback retain their base semantic selection;
a present species can repack atlas addresses, not change resource authority.

## Actual local evidence

Inspected metadata from private manifest version 1, converter 0.1.0, input hash
`7e6fa0da194d13fcff0cd50e74fe92215fd11b5bcce4556e4dad3d34ff7447ce`.
Every candidate below exists and its source frame numbers are contiguous from
zero. Source identity includes archive plus DRS kind `[32, 112, 108, 115]` plus ID.
No original pixels, generated manifests, or screenshots are public fixtures.

| Candidate | Archive | Frames | Evidence and limits |
| --- | --- | ---: | --- |
| Conifers 4654 | graphics.drs | 9 | All nine originals inspected. Wood family 2 uses only healthy [1,2,3,4,7,8]; bare 0/6 and autumn 5 excluded. Selected-body alpha silhouette, not unqualified 2304. |
| Possible shadows 2304 | graphics.drs | 9 | Frame 3 screenshot shows shadow-shaped art, 80×168, hotspot (66,153). Equal counts do not establish pairing with 4654. |
| Palms 4653 | graphics.drs | 13 | All originals inspected. Wood family 4 uses singles [0,1,2,3,5,6,8,10,11,12], not clumps 4/7/9. Signed/outside hotspots preserved, including frame 0 (20,175) on 88×168. Selected-body alpha silhouette, not 2300 or broadleaf 2296. |
| Grasses 15001/15009/15006 | terrain.drs | 100 each | Promoted in v7. All 97×49, hotspot (0,0). Montages in x-major, reversed-y order tile without seams: 15001 darker grass, 15009 grass with brown patches, 15006 grass and dirt mix. |
| Beach 15017 | terrain.drs | 100 | Promoted in v7 as gravel: 97×49, hotspot (0,0), seamless pebbly montage. Shore compatibility remains unreviewed. |
| Ice detail 15024 | terrain.drs | 64 | 97×49, hotspot (0,0), seamless 8×8 x-major, reversed-y sheet. Blue-white cracked ice for frozen water only; never snow ground. |
| Snow 15026 | terrain.drs | 100 | Conquerors trial; 97×49, hotspot (0,0), soft white ground, seamless 10×10 x-major, reversed-y sheet. |
| Rock 15033 | terrain.drs | 100 | HD native rock, obtained privately as WololoKingdoms `DLC_ROCK.slp`; 97×49, hotspot (0,0), broad warm/cool stone relief, seamless 10×10 x-major, reversed-y sheet. Absent from the trials. |
| Cliff faces 226 | graphics.drs | 25 | Reviewed over a three-by-three tile grid and promoted: slots 1,2,3,4,5,15,16,17,18,19,24 are rock faces falling toward the camera (270–308 × 136–156, hotspot at the footprint centre); the other fourteen slots are 1×1/2×3 placeholders. |
| Cliffs 227–234 | graphics.drs | 25 each | 227 (slots 8,22,23) and 228 (10,11,20,21) are thin rims of cliffs seen from behind; 229–232 hold one corner piece each; 233/234 one small crag each. Mostly placeholders; 227 slot 7 is a 329×718 frame. Unpromoted. |
| Cliff 235 | graphics.drs | 1 | 154×79, hotspot (96,32); metadata only. |

The remaining 10 discovery entries live in `catalog::candidates::UNAPPROVED_SOURCES`;
conifer/palm prefixes and the four ground sheets have moved to the reviewed optional load list. Their
resource variants are constrained to the subsets above. Names or equal frame
counts never establish roles or shadow pairing. Viewer screenshots are inspection
evidence, not backend/packing qualification. An explicit native private-manifest
test separately feeds all 1,589 actual extents through the runtime packer; the
ordinary portable suite's ignored private test is not a successful proof. Explicit
invocation requires `AOE_REVIEWED_PACK_MANIFEST` and fails if input is absent.
An explicit browser proof requires `AOE_TREE_ART_PROOF=1` and an output directory:
it uses original pack art with synthetic flat terrain/resources, asserts all three
backends and visible pixel removal, not generated ecosystem/source fidelity. Loader
absence uses the existing healthy broadleaf fallback; present incomplete,
duplicate or corrupt sources fail rather than masquerading as absence.

## Water depth sheets

Inspected in the local pack as 7×7-tile periodic patches; all four are 100
frames of 97×49 in the same x-major, reversed-y layout as the land sheets.

| Sheet | Look | Scene material | Used for |
| --- | --- | --- | --- |
| Water 15002 (required) | Light turquoise | 10 | Shallow rim of lakes and seas, river margins and shallow source water |
| Water 15016 (optional) | Medium blue | 5 | Water five to seven tiles from land at most; midstream river water |
| Water 15015 (optional) | Dark blue | 11 | Open water beyond the medium reach |
| Shallows 15014 (optional) | Green marsh with lilies | 12 | Walkable Ford crossings; AoK DAT terrain 4 (`g_sha`) |

Generated river fords use the DE Shallows sheet (DAT terrain 4, `g_sha.dds`) where local
slopes permit crossing; its marsh detail distinguishes it from blocking water. A ford
draws that sheet at 85% coverage (shore share 150/255, capped in the shared mix
assignment, thin-stream raises included) over dirt, the bank ground: an all-ford
interior quad uses the same dirt substrate as the boundary quads, so there is no
substrate or coverage seam. Ford faces never use the junction (four-material)
path, whose observations cannot be capped; their extra land materials fold into
the nearest of the two retained ones. It reads as lighter wadeable water, not as
the shoreline shallows.
Ordinary shallow water and river margins stay impassable.

A water tile that belongs to no 2x2 block of water is thin. Every displayed
vertex of a thin tile has its overlay share raised to 160/255 (full coverage;
ford vertices stay at the 85% ford cap), decided from the source tiles and not
the displayed vertices. A one- or two-tile stream stays a continuous solid band
along its line, about a sixth of a tile wider on each bank, instead of faded
necks between full pools. Land observations are never converted, so a land tile
beside a bend cannot become a pure water quad. At a thin vertex, a thin
medium-water tile starts from the shallow sheet, so it cannot draw as an isolated
medium-blue triangle inside a ford.

Faces between two classes blend their sheets through the same per-vertex
splat as land materials; water never blends with land across the shore. No
water or shore face uses a procedural flat tint. Gravel 15017 is approved only for land:
the shore band uses reviewed sand 15010. Animation is not implemented.
## Cliff pieces

Cliff records mark three-by-three impassable cells along steep contours,
with the same open passes. All nine tiles share the uppermost crossed contour
level. Neighboring cells along that contour cannot create internal box steps.
The current surface tag distinguishes these ledges from continuous steep
ground, which keeps its shared sloping corners at every mesh LOD.
The snowy or grassy top meets a closed mesh face at the same world vertices;
per-vertex depth replaces the constant-depth cliff billboard.

East and south walls sample ten reviewed opaque rock interiors from the original
cliff source. A world-coordinate hash chooses compatible lighting groups, and
one formation spans three tiles rather than repeating a stripe on every tile.
The selected rectangles retain native strata, highlights and dark crevices while
excluding transparent silhouette holes. Source lighting and the runtime atlas
palette correction remain intact. Without complete face art, walls retain their
procedural rock fallback.

Shared presentation vertices bevel outer and inner corners, roughen the rim,
and carry the same irregular outline to the foot. Both ground sheets and the upright
faces use the same lateral deformation, after integer material ownership is assigned.
Height-dependent offsets are avoided so crossed sheets keep their intersections.
An edge whose height difference changes sign closes with two triangles meeting
at the true crossing; uphill ground seams keep their ground appearance.
Coarse art-patch vertices interpolate the coarse edge deformation, keeping the
wall closed at minimum zoom inside the existing triangle bound. Missing halos
retain exact planes until the support is loaded. Isolated contour cells are
omitted at placement; joined pairs and ridge ends remain deterministic.
Picking uses presented depth but returns the corresponding source ground
coordinates. Source span and triangulation occupy unused bits of the private
order byte; ordinary draw order and the triangle/GPU packet sizes stay unchanged.

Native terrain diamonds have staircase alpha masks. At the continuous mesh
edge only, a transparent nearest texel samples one texel inward toward the
frame centre. This closes snow pinholes without changing object silhouettes,
fully transparent textures, or coverage outside the diamond.

## Loose rocks

`Stone` decorations use DE unit 623 (ROCKX, graphic 3358). Its DAT collision
and clearance half extents are both 0.5 tile. The six native cells of
`n_rock_rock1_x1.sld` have a wider ground rim. Measure opaque main-layer
pixels at and below the hotspot relative to the hotspot. Undo the 96 × 48
native tile projection with `(x + 2y, -x + 2y) / 96` and take the maximum
absolute reach across the six cells, 100 and 86 native pixels along the two
ground axes. The centred envelope overlaps three tiles on each axis, so the
pile blocks all nine. All variants use the same measured envelope.
Packs without the DE composition draw frames 0, 2 and 4 of graphics 1034
(56–67 × 33–37 pixels) at the shared 128/96 object scale and use the same map
walkability. Objects without paired shadow art use a soft shadow.
Crags 233/234, the rock slab 235 and the
boulders painted into the cliff faces are not used as separate objects.

## Regional DE grounds

Four DE terrains replace plain grass or sand by biome class, purely as drawn
variety (the physical ground is its `GroundMaterial::base()`): savannah (DAT 41,
scene 20) on dry savanna and steppe grass, cracked desert (45, scene 21) in
patches of desert sand, jungle grass (60, scene 22) on tropical turf and flower
grass (122, scene 23) in meadow patches of temperate, wooded and boreal land.
Each owns a directory group and terrain slot 12 to 15; a pack without the sheet
draws dry grass, sand, grass and grass. Snow, rock and highland bands never take
them.

## Mountains and the cliffs of the ground

A summit is the highest shaped corner within 22 tiles that rises 400 m, or
2.5 km on the world map, over the lowest one (`terrain/relief/peaks.rs`). On
rock or snow it carries a group: its own mountain on five by five tiles, two
shoulders and a hill on the highest ground around it, which is the ridge, and a
rock pile at the foot that faces the viewer, each on three by three. A piece
stands where all its tiles are dry, open, unreserved ground without a resource
or a wood. Two groups leave at least nine tiles between them, the width of a
line of twenty men. A group gathers the loose rocks within fifteen tiles of its
summit, which keeps the blocked ground about as it was.

A `Mountain` decoration draws one of the eleven DE mountains (units 310, 311,
744, 745 and 1041 to 1047; `n_mountain_01` to `11`) with its foot on its tile;
the orientation holds its size and whether it is mirrored. The snowy ones are
drawn in the blue white of the snow, which hides the dry grass at their rim. The
ground there chooses: full snow (9 to 11), snow-capped rock
(6 to 8), red desert rock (3, 4) or green rock (1, 2, 5). Cliff walls use the
sheet of the ground above them: snow (unit 1858), sand and cracked desert
(1849), otherwise the default cliff (264). The three sheets share their slots
and outlines, so one set of crops serves them all. A rock pile on snow is a
`SnowStone` and draws unit 2734. A pack without these units keeps the default
cliff and draws no mountain.

## Snow ground

Snow (scene material 7) draws optional soft ground 15026 as authored, including
mixed borders. A pack without it uses the base dirt detail fallback. Authored
mountain relief supplies the top shading: coarse ramp and cliff markers cannot
paint grey or dark polygons onto pure rock/snow. Mixed layers cancel that face shade for mountains while grass/dirt retain theirs.
Frozen water (material 8) draws the separate blue ice 15024 sheet.
The native-ice flag avoids per-pixel directory checks. Snow no longer uses an
ice-detail or whitening kernel. Climatic snow and bare rock stay authoritative
over drawn variety, with no forage on either.

Forage bushes are filtered against composed ground after snow-line and shore
selection: none stands on rock, snow or ice. Mineral deposits are retained.

## Natural rock correction

Paved terrain 15018 and pebbly gravel 15017 are not mountain ground. Rock
(scene material 4) draws native 15033 with its authored stone colours and broad
structure. A missing optional rock sheet uses dirt detail, without a grey
kernel. Vertical closures and absent cliff-face art retain their stone tint.
Rock and snow use the same incident-tile coverage, ordered noisy thresholds
and world-tile sampling as grass and dirt on all three backends. Coarse patches
that meet mountain borders subdivide within the fixed triangle budget to keep
the source-tile blend band; pure patches keep ordinary LOD geometry. Pure and
mixed patches use the same displayed-vertex material support.

## Explicit topology contract

`SpriteSource::terrain_topology` is optional for nonterrain sprites. The reviewed
five periodic sheets use `PeriodicXMajorReversedY { columns: 10, rows: 10 }`.
`supports_frames` rejects zero dimensions and incomplete selected grids.
`periodic_frame` validates that range, wraps signed world coordinates, and uses
`x * rows + (-y mod rows)`; row zero retains the existing authored phase at
world y=0. It returns no index for independent accents.
Forest-floor frames 0–9 use `CoordinateStableAccents`. A 100-frame source may
be accents. The 64-frame ice sheet 15024 is an 8×8 grid by review, not by its
count. Numeric counts never confer seam review.

Before promotion, inspect full candidate masks, hotspots, usable variant subsets,
paired shadow alignment, sheet seams/order and actual WebGPU/Canvas gameplay.
Any promotion changes the catalog version and selection/packing budget tests.
Portable parser/topology fixtures and private pack verification are distinct
from these outstanding visual qualifications.

## Ground dressing

Ground dressing draws graphics.drs prefixes 1035 (three) and 1252 (two). Scrub 4474,
flowers 2561, reeds 4584 and snag 1262 are not loaded. The full current catalog selects
1,474 terrain and 115 object frames. The runtime remains three 2048-square pages,
48 MiB and 2,048 frames. Original contact sheets and gameplay captures stay in
ignored `.cache/showcase/`.

With the trial pack alone, plant records draw nothing: its yellow patches read
as gold and its tan clumps as stumps. No decoration draws stumps 1035 or the
mossy fallen logs 1252 (#2170): they read as unchoppable trees, so only a real
depleted tree's chopped/stump stages draw them. Native signed/outside
hotspots and the shared 128/96 object scale survive packing.

With the DE overlay every plant family draws a native DE scenery unit, imported
through the same DAT environment pass as trees (`ENVIRONMENT_UNIT_IDS`): shrub
1362, grass 1358, dry grass 1359, flowers 1366, weed 1364, bush 1360, heather
2743, fern 1175, jungle plant 1351, rainforest plant 1354, underbrush 1353/1352,
cactus 709, dead plant 1365 and animal bones 1091. The client hands the map
decoration family code to one `PLANT` scene kind; the renderer maps it to the DE
unit. `make test-assets-de` prints a local inventory of every DE scenery unit and
terrain (`real_terrain_directory_scenery_inventory`).

Vegetation lies in jittered circular patches crossing cell and chunk boundaries,
leaving broad gaps. One species fills each six-tile patch cell, picked by biome
after DE's terrain pairings: temperate grass, flowers, weed, bush and shrub;
boreal heather, grass and fern; tundra and alpine heather and dry grass;
Mediterranean woodland shrub, dry grass and flowers; savanna and steppe dry grass,
bush and dead plants; desert dead plants, cactus and dry grass; tropical jungle
and rainforest plants and fern. Dry open ground rarely carries bones. Sparse
canopy carries fallen wood; closed canopy keeps fallen wood and a few understory
plants (fern, underbrush). Dirt and grass/dirt gain a few loose stones.

Trees take one species per modeled 16-tile stand from the PNV class, or from the
coarse biome when it is absent: oak, green oak, autumn oak, birch, pine, spruce,
stone pine, cypress, olive, acacia, baobab, bush, palm, jungle, bamboo, dead and
dragon trees (DE units 349, 2567, 1248, 1717, 350, 2731, 1348, 1347, 1349, 1063,
1052, 1053, 351, 414, 348, 1250, 1051). Above 1,800 m broadleaf stands become
spruce; on snow, pines, spruce and oaks draw their snowy DE art (413, 2732, 1249). Snow, ice, rock, water, cultivated
land, starts, shore bands and resource approaches retain their exclusions.
Reserved start connectors stay bare; natural forest trails can carry dressing.
Client selection retains every generated dressing record.

Whole frames use the existing rock/world-object path shared by WebGPU, WebGL2
and Canvas, including viewport culling, depth against trees and units, shadows
and native anchors. Dressing never enters resource or passability state.
Portable tests cover patch density and adjacency, point/chunk agreement,
physical invariants, complete catalog prefixes, variants, ordering and anchor
pixels on all three backends. Private-pack gameplay and frame cadence remain
separate evidence from those synthetic tests.
