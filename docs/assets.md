# Assets

Original assets and derived packs stay in ignored `local-assets/`, outside Docker
build contexts and public artifacts. Synthetic fixtures remain the default.
The original game data license is separate from AoeWorld's MIT code license.

For the Age of Empires II: The Age of Kings trial, download `AoE2demo.exe` from
the [GameFront trial page](https://www.gamefront.com/games/age-of-empires-ii-the-age-of-kings/file/age-of-empires-ii-the-age-of-kings-trial-version).
The tested installer is 49,083,656 bytes with SHA-256
`0f5df430b54a377a6cfd1e253169de2cf8a60a1751d6e8b72718d297bd45174c`.
An [Internet Archive copy](https://archive.org/download/AgeofEmpiresIITheAgeofKings_1020/AoE2demo.zip)
contains an installer with that same hash. Extract the installer without running
it, for example with `7z x -olocal-assets/trial local-assets/downloads/AoE2demo.exe`.
Installer extraction is a local preparation step, not part of the Rust importer.

`make assets-inspect` inventories the entire `local-assets/trial` directory.
`make assets-import` selects `local-assets/trial/Data` when it exists, so the
game DRS archives and canonical palette are converted together. For other
extracted layouts, it imports `local-assets/trial`; the Rust CLI also accepts an
explicit input directory. The separate campaign media has multiple palettes,
so it is not included in the default game sprite pack. `make assets-verify`
validates every local pack; `AOE_ASSET_PACK=<path>` selects one explicit pack.
`make assets-dat-table` decodes `empires2.dat` into a
local unit and building to sprite table ([game data](assets/game-data.md)). The Rust importer bounds DRS, palette, and SLP
decoding, creates deterministic padded PNG atlas pages with separate player,
shadow, and outline masks, and writes a versioned manifest.
Trial-imported pages use RGBA8 with transparent black, opaque color and
player pixels, and black shadows at alpha 128. DE player pixels retain their
mask intensity as alpha, blending the team shade over the colour plane.
The browser client reconstructs
PNG samples directly, preserving the full RGBA values allowed by manifest
version 1, including arbitrary partial alpha in externally produced packs.

To inspect a pack in the local app, start `make dev` with
`AOE_ASSET_PACK=local-assets/packs/<pack-hash>` to play at `/`. For inspection, open `/asset-viewer.html`. The game requires
five reviewed imported terrain groups: temperate grass 15008,
dry grass 15007, dirt 15000, sand 15010, and water 15002. These groups declare
10×10 periodic topology explicitly, indexed x-major with reversed y so
neighboring source edges meet. Water 15002 is the light shallow sheet; optional
periodic sheets add medium water 15016, deep water 15015 and marsh shallows
15014. Generated river `Ford` crossings use the native Shallows sheet (AoK DAT
terrain 4, `g_sha`, SLP 15014), with bank dirt visible beneath the marsh
(docs/assets/landscape.md). This distinguishes wadeable water from blocking water. Narrow mapped streams up to 1.5 tiles wide are wadeable where the
composed surface is walkable; a wider overlapping channel keeps the water
blocking for land units. Ordinary shallow water remains impassable for land. A pack without an optional sheet draws the
shallow sheet in its place. Catalog v12 selects natural rock ground 15033 and soft snow ground 15026,
with distinct authored sheets and colours. Paved 15018 and gravel 15017 are
not rock substitutes; cracked ice 15024 is used only for frozen water. Frame count alone
is never topology. The map client selects those groups from
semantic terrain chunks. Optional native Forest/g_for terrain 15011 contributes
frames 0–9 as nonperiodic coordinate-stable forest-soil frames. Landscape forest beds
blend this native leaf litter with grass, dry grass or authoritative dirt; only
absent optional forest art retains the prior dirt fallback. These reviewed frames
are not qualified as a seamless periodic sheet. Metadata-free material 6 selection is unchanged.
Four optional ground-variety sheets, each a reviewed 10×10 periodic montage, add
grass and dirt mix 15006, grass with brown patches 15009, darker grass 15001 and
pebbly beach 15017; a pack without one draws dry grass, grass, grass or sand.
The periodic groups retain all 100 frames. The base selects 1,589 frames (including ten gather-point flag cells):
1,474 terrain and 115 objects including cliff faces 226. Units are never in this
list: each is a native DE actor, or a marker without one. The
[unit and wildlife selection](assets/units.md) includes complete native DE
unit animations, workers, wildlife and naval graphics through one DAT-driven path. DAT building recipes
add selected native frames, including animated Mill layers, static House variants
and construction/wall angles. Runtime packing starts with five colour pages and
three aligned owner-mask layers (128 MiB total). Unit cells enter four on-demand colour/mask page pairs with LRU eviction,
for a normal 256 MiB atlas payload. The absolute renderer limit remains
64 physical 2048-square RGBA layers. See [DE conversion](assets/de-full.md)
for addressing, source resolution, timing and measurements.
Repeated masked or terrain source cells share storage while keeping every
semantic entry. Unmasked cells can bake different colors and retain separate
rectangles. Owner-independent bridges can borrow spare terrain space through
the shared domain. A bounded MaxRects retry recovers fragmented space when the
initial shelf layout fails, with the same page and gutter limits. PNG validation
caches bounded metadata keyed by native SHA-256 digests of complete source
bytes; WebGPU fetches each source page's three planes once, composes bounded
scratch and blits cells into the GPU atlas without retaining an entire CPU
atlas. The logical placement tool also supports up to 256 pages
with separate terrain and object budgets; only runtime-selected pages become
resident. Sorting uses at most 128 KiB of heap index scratch. The dense retry
retains its per-page free-region bound and can reject fragmented layouts.
Regenerate local packs after catalog changes:
stale DAT recipes can exhaust the atlas through fallback art selection.
The gather-point flag uses DAT unit 720 / SLP 4480 when present. The trial
archives omit it; the licensed DE overlay supplies `b_misc_waypoint_flag_x1.sld`,
sampled from 90 to ten cells in the same bounded object atlas.
Counts alone do not prove fit. Run `make test-assets-pack AOE_ASSET_PACK=local-assets/packs/<hash>`
for the private full-catalog packing proof, including actor prefixes and DAT buildings.
It requires every reviewed optional source, including the separate rock and snow sheets.
It preserves raw signed frame anchors, player color and imported shadow masks;
broadleaf 4652 uses only its paired shadow-only frames from 2296. Cavalry and non-tree resource
frames without imported shadows use a fixed-direction fallback silhouette
derived from their selected sprite alpha. The renderer culls terrain to the
viewport and subsamples it to a bounded sprite budget.

The [landscape inventory](assets/landscape.md) records reviewed subsets and
unpromoted candidates separately. Species promotion must remain within the bounded runtime atlas.

The Age of Kings trial lacks the new mountain sheets. Snow 15026 is present
in the Conquerors trial; the HD rock sheet is available as `DLC_ROCK.slp` in
WololoKingdoms conversion resources, imported privately as terrain 15033.
Both mountain sheets are optional: packs without them start with the base dirt
detail fallback; packs containing them draw their native ground art.

The current local pack is intentionally a narrow gameplay mapping. Its
versioned catalog renders four visually reviewed resource roles when their
optional sources are present: berry bushes for food, broadleaf trees for wood,
gold deposits, and stone deposits. Wood family 2 selects conifer 4654 healthy
frames [1,2,3,4,7,8]; family 4 selects palm 4653 singles [0,1,2,3,5,6,8,10,11,12].
Oak/pine/palm units 349/350/351 all reference dying graphic 1699
(`TREEA_SN`, SLP 1252), the shipped cut trunk with fallen wood. Their species
`_SN` graphics 2303/2311/2307 (SLP 2299/2307/2303) exist in the DAT but are
absent from the trial archive; these are not substituted by guessed IDs.
The first authoritative wood decrement selects 1252 until amount zero.
Stump unit 415, graphic 1698 (SLP 1035), then remains decorative for three
seconds. Snapshots of already exhausted nodes do not replay this local effect.
Absent chopped art disappears; absent stump art disappears immediately.
Both stages reuse existing catalog groups, with no extra atlas frames,
wire fields or per-unit traversal.

The loader retains full raw prefixes 9/13, but bare/autumn conifers and palm clumps
are not resource presentations. These two species use the selected body alpha
silhouette, never broadleaf 2296 or unqualified 2304/2300 shadows. Missing optional
species keeps the healthy broadleaf fallback; family 0 keeps its base variants.
Culling and drawing share the selected body and its shadow decision. Palm frame 0
anchor (20,175) lies below its 88×168 image and is deliberately preserved, not clamped.
The trial's cavalry (3008/3004), male villager, scrub 4474 and snag 1262 sheets
are not loaded: nothing draws them. The trial arrow 3799 and javelin 3820 still
load, because they fly beside native units.
Stationary Gathering tasks select the resource tool even with a partial load.
Moving villagers use their nonempty authoritative load's native carry art,
including after new move orders; stopped loaded villagers hold its first native
carry cell, preserving the resource without walking in place. Empty loads use
ordinary standing/walking art. Buildings use imported DAT recipes:
stand graphics and ordered deltas, annex tile displacements, shadows,
construction graphics, footprints and foundation terrain. The Town Center's
head is unit 109; unit 618 is its main-building annex, not the whole recipe.
The compiled recipe view stays within 32 KiB: repeated nonempty part lists use
backreferences to earlier lists, preserving native offsets and state ordering.
Import identities include this encoding; regenerate local packs when it changes.
Signed and outside anchors are preserved; player masks use the current blue
ramp. The foundation material is painted into the shared terrain before
tessellation, so ordinary terrain blending owns its edges in every backend.
See [game data](assets/game-data.md) for measured layouts and local proof tools.
These are metadata, not committed pixels. Missing native actors draw simple semantic markers;
a present incomplete group remains a pack error. The native metadata packing
proof covers the full base and actor prefixes plus DAT building and foundation
frames through the same bounded runtime packer.
The startup packer reuses unused row widths beside taller frames before opening
another row. Castle content and complete hero timelines share the selected colour and
aligned mask pages, within the documented frame and residency bounds. Retired-row metadata
is bounded by the 2,048-pixel page height (at most 6 KiB capacity per page).
Unowned resource/neutral art may borrow spare terrain space after terrain and
masked objects have reserved their domains; team-masked art uses object colour pages with their aligned mask layers.
Yellow wildflower 2561 and tan reed 4584 dressing are omitted because their
silhouettes read as gold and deadwood. Footprint wear modulates existing terrain
colors without additional faces. [Unit and wildlife art](assets/units.md) records
combat, hunting and death animations. [Dark Age building art](assets/buildings.md)
describes the optional DE overlay and construction stages. A missing
required terrain group prevents local-pack startup with a clear error, while a
missing optional resource group does not turn unrelated frames into a
substitute. Optional absence is distinct from present incomplete/duplicate frames,
invalid bounds or corrupt PNG: those remain startup errors, not visual fallback. Synthetic diagnostics retain their grass fallback only before map
chunks arrive. The viewer renders imported frames and their masks.
Synthetic diagnostics are at `/diagnostics.html`. Stop an existing
server with `make down` before changing the selected pack. Public builds do not
contain trial files or local packs. Fixture tests run in public CI; actual trial
import and visual inspection are reported separately.

The [original in-game interface](assets/interface.md) documents the local HUD,
icon sheets, DAT icon mapping and browser fallback.

## Definitive Edition buildings

The trial's `graphics.drs` lacks the Farm (SLP 417-419), the Lumber Camp
(3500-3503) and the Mining Camp (3488-3491). `make assets-import-de` fills them,
and every gameplay building age and bridge segment, from an owner-licensed Age of Empires II:
Definitive Edition install (`DE_DIR`, default
`~/.steam/steam/steamapps/common/AoE2DE`, mounted read-only into the container).
It decodes `resources/_common/drs/graphics/<stem>_x1.sld` with the bounded SLD
decoder (`crates/assets/src/sld.rs`: BC1 colour, BC4 shadow and player-mask
layers, skip reuse from the preceding decoded layer, including consecutive
deltas) and writes a separate pack below
`local-assets/packs/`, previews to `local-assets/de-preview/` and the building to
pack-source mapping to `local-assets/de-table.md`. Nothing derived from the
install is committed. The importer scans sources for metadata, then streams building cells while
retaining the previous and current decoded frames; each reread is checked
against the scanned source digest. The 2048-pixel side and three-layer bounds
limit those decoded frames to 96 MiB together. The retained unit compositor
keeps its existing 48 Mi-pixel per-file and 256 MiB aggregate source limits,
beside one 64 MiB atlas page and other import buffers. This bounds source retention, not the gameplay GPU atlas. Building sources are resolved together by `crates/assets/src/de/buildings.rs`
from all gameplay DAT IDs, delta trees and annexes. No per-building image list
is used; see [building art](assets/buildings.md). Frames are cropped to the
drawn layers and anchors move with the crop; the player plane stores a 0-7 ramp
from the colour layer's luma for every nonzero mask, with the mask value as alpha
to weight the blend. The trial's player plane uses the same ramp with alpha 255;
the client and DE previews share the blend calculation.
When a DAT graphic includes a DDS particle layer, the importer blends it over
the SLD colour and player coverage. Translucent dust leaves the walls behind
it visible and keeps the separate shadow plane.
DE terrain, resources and trees now use the generic DAT environment pass. All 85
DDS textures retain their native levels and separate view levels in streamed
cells. Farms use the same terrain directory and bounded residency; the old
1024-square downsample and runtime crop window have been removed.

Without `AOE_ASSET_PACK`, the import also attaches the new overlay to the
only existing pack that has no `buildings` link, so the next game uses the
imported art without a pack switch. Pass `AOE_ASSET_PACK=<base>` to choose the
target explicitly when several packs remain.

Run `make test-assets-de` (or `make test-assets-de DE_DIR=/path/to/AoE2DE`)
for the real-house decoder and player-plane checks. This dedicated target takes
the shared container resource policy, mounts `DE_DIR` read-only at `/de-install`, and sets `AOE_DE_DIR`
inside the test container. It fails if the install is missing or no tests match.
Setting `AOE_DE_DIR` on the host for `make test-unit` does not forward it or mount
the install; ordinary unit tests use synthetic fixtures and skip real-file checks.

The six bridge recipes (605–610) use alternate state 5 for the wooden deck.
The importer pairs each stone segment with its DAT graphic named
`s_bridge_wood_{a,b}_{top,middle,bottom}_x1.sld`. Without a complete set
the preview and finished deck keep their usual stone art. Both materials
use the same foundation stages and strategic crossing lines.

For slanted crossings the importer bakes each straight piece, with posts from
its middle piece, at 65 slopes from -1 to 1 in steps of 1/32. A piece without
its middle art keeps only the straight frame. Import an existing DE pack again
to get the slanted pieces.

The overlay also includes [Feudal building and age-up art](economy/feudal.md).
The Stable uses the measured 14-byte SLD header; other selected SLDs use 16.
`make assets-dat-table-de` surveys licensed DE numeric rules into ignored local
output, separately from the trial sprite table.
`make assets-de-civ-roster` audits civilisation records and effect coverage from
the same install. See the [civilisation import guide](content/de-civ-import.md).

Atlas PNG decoding lives in the [browser runtime decoder](../crates/client/src/png_page/decoder.js).
It keeps the 32 MiB input limit, fixed 2048-square RGBA8 dimensions, chunk CRCs,
contiguous IDAT checks, bounded browser zlib streaming, all five PNG filters and
Adam7 passes. It copies compressed input before yielding, so freeing the source
or growing WASM memory cannot invalidate a pending decode. Exact unpremultiplied
RGBA bytes return to Rust; canvas colour conversion does not enter this path.

## Optional local sound effects

Put only your own short WAV files in `local-assets/sounds/`. Run
`make assets-import-sounds AOE_ASSET_PACK=local-assets/packs/<pack-hash>`
after the art import and reload the game with that pack. The target needs an
existing base interface.json. Like the graphics, audio is available to every
browser with access to that server. Use a private server. Never publish the pack.

Use standard 44-byte WAV headers, signed 16-bit mono PCM, 8–48 kHz, at most
four seconds. Up to 2048 files are accepted. Use an optional dot suffix for
variations, for example `select-Villager.1.wav` and `select-Villager.2.wav`.
The game cycles variants in content hash order. Missing cues are silent.

- Selection and right-click feedback try `select-Villager-Britons`,
  `select-unit-Britons`, `select-Villager`, `select-unit`, then `select`.
  Use the game's case-sensitive actor kind and civilisation name (ASCII
  letters and digits only). Other families are building, manager and animal.
  Replace select with order for orders. This acknowledges input only.
- World cues try the kind suffix first, e.g. `battle-Archer`, then one of
  `battle`, `work`, `build`, `water`, `animal`.
- Use `click` for buttons or override by button ID, for example
  `click-build-bridge`, `click-build-road`, `click-research-spies` and
  `click-diplomacy-toggle`. New herald slips try `alert-KingdomTaken` or
  the corresponding alert kind, then `urgent` for urgent alerts, then `alert`.

- Other names: `click-tab`, `appoint`, `tribute`, `jingle`, `victory`,
  `defeat`, `player-out`, `death`, `collapse` and `taunt-` with its number.
  A button tries its whole ID, then drops the last part until `click` is left.

The first click enables playback and loads the sound list; a clip loads when it is
first needed. Menu → Sound controls five local levels. Import an empty directory to
disable the catalogue. Previous content-addressed `sound-*` and `sounds-*.json` files
remain in the private pack until removed.

## Sounds of the installed DE

`make assets-import-de-sounds AOE_ASSET_PACK=local-assets/packs/<pack-hash>` replaces
the sound list of that pack with the sounds of your own installation. This is for
private play only: the files stay in the ignored pack and are never published.

`local-assets/sound-names.json` says which installed sound each of our cues borrows. It
is private like the pack, and Git ignores it. Without it the import stops and prints its
[form](../crates/assets/src/wwise/names.rs) with an invented example.

The [reader](../crates/assets/src/wwise.rs) follows a unit's sounds in the DAT, or a named
cue, through the sound banks to its recordings. Each clip keeps its original packets inside an Ogg wrapper and carries the
volume of the game's own mix. Voices are listed by civilisation. The Vorbis packets need
[codebooks](../crates/assets/src/wwise/books.hex) of the libvorbis encoder
([licence](../crates/assets/src/wwise/books.LICENSE)); nothing of the game is in them.
Music and landscape ambience are not imported.
