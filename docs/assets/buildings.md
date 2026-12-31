# DAT building art

`make assets-import-de AOE_ASSET_PACK=local-assets/packs/<base-hash>` imports
all 55 gameplay building records and the six spawned bridge segments in one
pass. The owner-licensed DE installation is mounted read-only; original pixels,
source digests and generated packs stay in ignored local storage. The current
base still supplies interface and remaining effect assets until their category
passes replace the trial import.

## One importer and one runtime recipe

The importer selects numeric gameplay unit IDs, reads their standing, dying,
corpse, construction, damage, snow, researching and research-completed graphics,
and follows every drawable delta and nested annex. The building tail's generic
destruction and rubble graphics are retained alongside architecture-specific
unit lifecycle graphics. Closed/open graphics share the DAT filename family;
there are no individual building image converters or hand-picked image lists.

A DE filename can identify a real SLD even when its classic SLP ID is -1.
Such layers are imported when installed. Explicitly absent negative-ID layers
remain unavailable metadata. Empty civilization slots are distinguished from
missing records; for example, one nested Town Center annex has a zero pointer.
Unknown nonempty references fail import. Legacy terrain-only graphic names
produce no SLD layer: the Farm's terrain textures belong to the terrain pass.
Damage graphics can reference particle emitters without SLD cells. The
importer resolves their native fire atlas cells, animation timing and pixel
offsets from the installed emitters and DAT.

Each drawable SLD retains every native cell and direction, including trailing
source cells. The runtime addresses the DAT's declared timeline and selects
static building variants consistently by entity ID. Delta layers keep independent
fractional frame durations and replay delays. Native anchors, owner weights,
shadows, signed pixel offsets and annex tile displacements are preserved.
The renderer orders layers and annex depth without mirroring building art.
Multi-piece buildings are assembled by one rule. A Town Center's main, back,
centre and front pieces belong to the head's age family and are sliced from one
sprite, so each hotspot is already the building origin: their annex offsets
only order depth, and applying them as pixel displacement splits the wings from
their poles. An annex outside that family (a stone gate's corner towers) is its
own sprite, and its offset places it.
Bridge presentation retains its existing half-size world geometry; its native
pixel cells are unchanged.

Runtime building selection uses these DAT recipes alone. Missing recipe sections
stay absent. The completed-category startup path has retired its supplemental
building filename lists, sampled fish sheets and special farm crop window.

## Residency and lifecycle

The private overlay keeps world art and actor art in separate bounded components;
its required `actors/` link points to the verified actor component. All DAT states
remain in the source pack. The runtime validates all of them and selects complete,
construction, damage, destruction, rubble and gate-opening art for residency;
unimplemented snow/research/debris states do not occupy the live frame table.
Native fire records live in the actor component's recipe budget. At load they
join the world building's matching damage stage while preserving its architecture and SLD layers.

Garrison and relic flags are not a building state. Each creatable building carries a `garrison_graphic`
per civilisation (for example `Castle FRAN Age3 (Garrison)`) whose delta children are the architecture's
`b_*_garrison_flag` sprites at DAT pixel offsets, usually two on a Castle. The civilisation catalogue composes
that graphic like any other animation, thirty cells for the ninety-cell wave, and the world renderer draws it over
the building while it holds units (or, for a Monastery, relics) the viewer may see.

Building timelines share the unit cache, starting at four colour/mask page
pairs and growing for visible demand within 512 MiB including startup layers.
Current and recently presented cells stay pinned for three turns. Missing phases
use resident pixels from the same DAT part and angle; otherwise the previous
complete frame remains displayed until its required layers are available.
Off-screen animations cannot trigger growth. Geometry and visibility remain
available before residency, preserving future demand and picking bounds.
WebGPU, WebGL2 and Canvas share selection and physical mapping. See
[DE conversion](de-full.md) for upload, encoded-cache and transient growth bounds.

Playback uses a millisecond clock and the DAT's fractional durations. Construction
progress selects the native construction angle; wall connectivity selects its
orientation. Damage overlays keep their complete native loops. On removal,
the completed building's age-specific destruction plays once, followed by three
seconds of its DAT corpse/rubble. Exhausted Farms leave no rubble. The scene
record stays 32 bytes; a bounded companion list carries fractional destruction
time from the authoritative presentation clock.

Farm crops remain terrain triangles. The DE terrain directory supplies bare
furrows (`g_fc1`) for placement and construction, then the planted field
(`g_fm1`) on completion. Both sheets use the generic mip importer and
view-dependent residency. Farms and docks keep their land aprons. Other buildings
and construction sites leave the ground and its lighting unchanged. Roads
keep their own surface through towns.

## Validation

`make test-assets-de` validates all selected building SLDs against the licensed
DAT in one inventory test. It checks shared origins for Dark, Feudal and Castle
Age Town Centers and retained displacement for separate gate towers. Portable
tests cover age-family replacement, back-to-front slice order, bounded building tails, nested
references, native layers without classic IDs, full-cell selection, independent
replay timing, recipe overlay index offsets, native geometry before residency,
eviction, and destruction-to-rubble selection. The pressure fixture requires
large complete loops to fit through residency rather than startup atlas sampling.

Per-commit checks follow the owner's redirect: focused tests, `make test-wasm`,
`make lint` and `make structure-check`. Real-pack screenshots and video
qualification remain separate from these checks. Synthetic tests do not establish finished RTS performance
or dedicated hardware qualification.
