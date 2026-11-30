# Geographic map workflow

The geographic map pipeline produces deterministic `MapPackage` inputs from
versioned, content-locked source data. It always keeps an explicit distinction
between source-backed map preparation and the procedural fallback used for
bounded tests and preview.

## Cache and source acquisition

The map commands run in the pinned Rust tools container. By default, source
data is cached at `.cache/geodata`; set `AOE_GEODATA_CACHE` to use a separate
absolute cache directory. The cache has a 100 GiB quota and each acquisition
job has its own byte budget. Keep source assets out of Git.

Run this on a connected machine before an offline generation job:

```sh
make geodata-bootstrap
```

It acquires the pinned global overview stack, verifies provider and SHA-256
integrity, and records the locks needed by map provenance. The stack currently
covers elevation, coastline, potential vegetation, and HYDE historical land
use. It does not silently substitute a downloaded file when a lock fails.
Before any transfer, bootstrap and source-backed generation report the complete
allowlisted source count plus cached and required download bytes; a batch over
the job or remaining cache budget fails before it begins.

An offline machine can prove that its cache is ready without making network
requests:

```sh
AOE_GEODATA_CACHE=/data/aoeworld-geodata make geodata-verify
```

The command fails with the exact missing or corrupt source identifiers. Copy a
previously verified cache using a normal artifact-transfer process; do not add
the source downloads or generated cache to the repository.

## Request, estimate, generate, and verify

`AOE_MAP_REQUEST` names a JSON `MapRequest`. It contains the geographic
center, requested footprint, resolution and deterministic seed. The request is
normalized before any command uses it, so equivalent requests have a stable
identity.

```sh
AOE_MAP_REQUEST=/data/request.json make map-estimate
AOE_MAP_REQUEST=/data/request.json \
  AOE_MAP_PACKAGE=/data/maps make map-generate
AOE_MAP_PACKAGE=/data/maps/<package-hash>.json make map-verify
```

The estimate command performs no acquisition. Generation requires the pinned
inputs and atomically publishes a bounded `<package-hash>.json` manifest in the
output directory (at most 128 KiB, enough for 96 GLO-90 tile locks). Page files live below `pages/<package-hash>/` with bounded
coordinate names for each layer and pyramid level. The manifest binds the
normalized request, local projection and preprocessing provenance, source
locks, and prepared page roots. `map-verify` streams those pages one at a time
and rejects tampering, missing or malformed expected pages, invalid coordinates,
and source/provenance inconsistencies before it reports the package content hash.

Runtime activation uses the same verified page roots through a bounded provider.
It retains at most a 64 MiB compact page index per package and 128 decoded
environment pages per provider, with deterministic least-recently-used
eviction. The server keeps at most two indexed providers in its registry;
active gameplay retains its provider handle until that world is released.
Indexing and page reads are cancellation-aware and request-local. A missing,
corrupt, or cancelled page request fails the preview or chunk response instead
of returning a procedural substitute or a partial chunk. These are residency
and request bounds, not source-backed RTS performance qualification.

The local tangent-plane projection places the requested map center at `(0, 0)`
meters. Geographic raster and vector work happens in source-native
coordinates, followed by deterministic reprojection and reduction into the
bounded game pages. Terrain then derives water, cliffs and ramps, biome and
resource placement from those package inputs; the deterministic seed changes
detail placement without moving source-backed relief.

## The owner's pinned map (`make game-map`)

Owner, 2026-11-26: "all of it on real maps that are really in the game, no more
synthetic maps that are just used for CI". The map is the owner's Anatolia:
[`qa/anatolia-map.json`](../../qa/anatolia-map.json), centre 39 N 34 E, 960 km a
side, 240:1 (2,000 tiles), year 600, seed 1, `circa600_v1`.

```sh
AOE_GEODATA_CACHE=/abs/geodata AOE_MAP_PACKAGE=/abs/packages make game-map
```

prints `hash=`, `request=`, `directory=`, `manifest=` and `source=` (`existing` or
`generated`). A package already published for the request is reused as it is.
Otherwise the target runs the worker's `bootstrap` (3 tries, 30 s apart), then
`map-generate` and `map-verify`. `GAME_MAP_ARGS` takes `--no-fetch` (never
download: the package, or the cached sources, or "map unavailable") and `--soft`
(print "map unavailable: <reason>" and write `UNAVAILABLE` beside the packages,
exit 0, so a cold cache does not fail a pull request). Without the two variables
the sources go to `.cache/geodata` and the package to `packages` of the game score's
[shared home](../scale/game-score.md#the-shared-home) (`aoe-game-score` beside `aoe-cargo`
in the common Git directory), so every worktree and container finds one map; in CI the
package stays in `.cache/game-map/packages`, where the workflow caches it. Measured on 2026-11-26 (Apple
silicon, OrbStack): 9 sources, 6.87 GB to download in about 9 minutes, 7.0 GB on
disk, generation about 20 s from a warm cache, package 66 MiB in 1,901 files.
The `61633e71` package that scale docs cite was made by the generator before #1036
(river channel sampling); the same request now gives another hash.

CI cannot generate the map, and it cannot cache 7 GB of sources (the repository's 10 GB cache is
shared with the build caches): `data.hydrosheds.org` (HydroLAKES, HydroRIVERS) answers the GitHub
runner HTTP 403, a Cloudflare challenge (the first warm run on 2026-11-26 fetched the 6.0 GB
overview stack in about 4 minutes and then failed there), and nobody works around that. So the
package is seeded. A machine that can fetch the sources makes it with `make game-map`, and one
archive of it is the asset `game-map-package.tar.gz` of the private **draft** release `game-map-seed`
of the repository (the package of hash `2636a423…`, generation recipe 5, 66 MiB, 1,901 files, 4 MiB compressed). A draft
is visible only to people with write access. The `game-map` workflow, started by hand, downloads
that asset with its own token and saves the package into the Actions cache under a key made of the
request file and a hash of the generator's code. The `game-score` job of CI restores it with
`./.github/actions/game-map-restore` and reads the package from `.cache/game-map/packages`: without
it the job says "map unavailable" and passes. A pull request that changes the page-writing code
finds no exact key and gets the package of `dev`'s generator (`exact` is `false`: the section says
so next to its numbers).

**Licence.** One source layer is CC BY-SA 4.0, so the package lives in the Actions cache and in
that draft, and nowhere else: never a public release asset, never a workflow artifact, never a
published draft ([licences](licences.md)). The workflow refuses a seed whose release is not a draft.

**Re-seeding**, when the map generator changes (the package gets another hash, and the
scenarios staged on a map name its hash) or when the cache entry is gone (an entry unread for
seven days is evicted, and every run of the game score reads it):

```sh
make game-map                    # on a machine that can fetch the sources: prints hash= and directory=
tar -czf game-map-package.tar.gz -C <directory> <hash>.json pages
gh release upload game-map-seed game-map-package.tar.gz --clobber    # the draft: never `gh release edit --draft=false`
gh workflow run game-map.yml --ref dev                               # its log prints the hash, the files, the size, the cache key
```

When the key did not change but the package did, delete the entry first (`gh cache delete <key>`).
The sources and the package are never workflow artifacts or published release assets: see [licences](licences.md).

A new map hash also means new states: the games the nightly `game-states` workflow saved were played on the old map, and
the `game-score` job reads only the sets of the map it restores (`game-states-<first 8 digits of the hash>-…`). Start
`gh workflow run game-states.yml --ref dev` once the new package is in the cache ([game states](../scale/game-states.md)).

## Terrain, history, and compatibility limits

The current overview pipeline uses ETOPO elevation, Natural Earth coastline,
potential-biome data, and HYDE historical land-use inputs. It has versioned
locks and reproducible reductions, but it is an overview-quality stack.
Coastline rasterization projects only Natural Earth land polygons whose
bounds meet a degree-margined window around the footprint. A polygon holding
the map's antipode (Peru for a Mekong map) turns inside out in the azimuthal
projection and once made the whole map land, with no sea.

Landscape overviews refine elevation with Copernicus GLO-90 (3 arc-second,
about 90 m) whenever the footprint needs at most 96 one-degree tiles (a Large
map to about 70 degrees latitude) and does not touch a pole or the antimeridian.
ETOPO's 60 arc-second cells are 1.85 km, so point-sampling it onto a Large
map's 469 m samples gave runs of identical heights over 1 km long; each sample
is now the area mean of the GLO-90 pixels inside its cell (box weights by
overlap, no point read). Where GLO-90 has no tile (open ocean) or no valid
pixel, the uncovered part of the cell takes the ETOPO value at its center, so
bathymetry still comes from ETOPO. Each tile is a package source lock
(`copernicus-glo90-area-mean-gdal-0.19`) and ETOPO is recorded as the fill
(`etopo-overview-gdal-0.19-glo90-fill`). Larger footprints (Giant) keep the
ETOPO-only overview, whose samples are about as coarse as its cells. Tiles use
the cache first and need the network only for a tile that is not cached (and
for the existence check of a tile the provider does not publish); a Large Paris
map reads 48 tiles, 204 MB. The detailed path's 64-tile limit and 4096-sample
cap are unchanged; the overview axis stays 1024 because hydrology, water,
vegetation and history are bound to it. The
explicit [detailed preparation command](detailed-preparation.md) adds regional
Copernicus elevation and samples modern WorldCover, HydroLAKES, and the pinned
regional HydroRIVERS release (Europe/Middle East or Asia) covering the footprint while retaining the overview's coarse
vegetation and historical inputs. Packages persist typed hydrology and modern
land-cover evidence in bounded, independently verified pages. Terrain consumes
those observations through the package provider; the optional water coverage
layer supplies the overview fallback. Source availability, the requested date,
and normalized package provenance remain distinct so a modern source cannot be
mistaken for a historical reconstruction.

HYDE contributes a coarse historical land-use signal. It does not establish
the exact location of medieval forests, farms, settlements, roads, bridges,
or individual resources. Water and terrain rules use prepared pages and fixed
thresholds; resource placement is deterministic and suitability-based rather
than evidence for a particular real-world mine, herd, or stand of trees.

`MapPackage` is the game-facing protocol boundary. Its schema version,
normalized request, projection metadata, source locks, prepared-page roots,
generation recipe version, and content hash are validated before activation.
There is exactly one current schema (`MAP_SCHEMA_VERSION = 1`) and one recipe
(`GENERATION_RECIPE_VERSION = 5`); the strict reader rejects unknown fields and
any other schema or recipe. The server persists prepared pages alongside the
manifest, serves immutable chunk responses keyed by that hash, and rejects
missing or inconsistent roots. Keep package artifacts outside Git. When the
package format or generation changes, regenerate packages from the cached
source inputs; old packages are not read. The default server package directory
is `local-assets/map-packages`.

Hydrology evidence pages require `river_segments`, including an empty array
where there are no rivers. Each record contains ten integers: start x/y,
end x/y, width, start station, end station, original direction x/y and original
station span, in 1/256 tile units. Original metadata makes runtime corner cuts
independent of page clipping and participates in the content hash. Geometry
participates in the page content hash and must fit its page plus the maximum
five-tile river half-width margin. The required geometry field changes the single current hydrology page format.
There is no independently versioned hydrology evidence page format and no
compatibility reader; schema and recipe remain the single current values above.
Regenerate affected local packages from verified source caches.

Generation composes one landscape for source-backed and fallback maps alike;
see [the landscape reference](landscape/implementation.md) and
[river geometry and crossings](rivers.md).

The local asset mapping is equally deliberate: the client maps semantic terrain
to six imported AoE II terrain groups (temperate grass, dry grass, dirt, sand,
rock, water) and four optional resource roles (berry bushes, broadleaf trees,
gold deposits, and stone deposits). Decorative natural features and other
unreviewed object sprites remain absent rather than being represented as
substitute art.

The map creator asks the native worker for a bounded, densified inverse-
projection of the effective square. It draws that boundary on its
equirectangular overview, including a split at the antimeridian. This preview
does not acquire sources or create a package. The same bounded worker request
compares fixed local-grid segments with WGS84 ellipsoidal distances and displays
the minimum and maximum projection scale error in parts per million. This
reports the selected extent's distortion; it does not describe continental
selections as distortion-free.

After a package has been generated, **Preview saved** requests a fixed 16 by 16
read-only terrain sample without activating gameplay. Its elevation, water,
reconstructed-biome, and passable-ground layers are useful technical
diagnostics, including for preview-only all-water or all-ice packages. The
passable-ground layer is not a spawn claim: the authoritative activation search
still decides whether a valid starting position exists.

`AOE_GEODATA_CACHE=/absolute/cache make test-creator-source` runs the ordinary
Paris creator in overview and detailed modes in Chromium, using the same fixed
request from `reference-matrix.json`. It checks the world locator, selected
footprint, mode-specific estimate, measured page progress, source-backed
activation, and layer preview. Both packages use the current recipe; the
detailed package must retain its modeled-water source index. After restarting the
server without a worker and with a freshly emptied source cache, the second
browser session opens both packages and checks that each joins its own world
chunks before requesting a previously unseen chunk from published pages.
Mode-specific evidence is written to `reports/creator/overview.json` and
`reports/creator/detailed.json`, with `source.json` binding both results to the
revision. Browser captures and intermediate evidence remain under ignored
`reports/creator/`.

`AOE_GEODATA_CACHE=/absolute/cache make test-geographic-matrix` prepares the
fixed 600 CE overview requests in `reference-matrix.json` with the ordinary
worker. It verifies each published directory. The
runner records each case and any typed failure in ignored
`reports/geodata/matrix.json`. It does not attempt starting-position activation,
so an uninhabitable selection can still pass generation. Matrix generation alone does not establish activation,
visual fidelity, or memory qualification for all regions.

After matrix generation, `make test-geographic-visuals` requires source-backed
Southern Finland lake, Nile Delta coast, and Central Alps packages. It verifies
nonzero inland/ocean page coverage and at least 1,500 m of Alps relief before
launching the ordinary client on both WebGPU and Canvas. Captures and metadata
are written under ignored `reports/geographic-visuals/`; metadata binds each
image to its package hash, request, generation recipe, source locks, asset
manifest identity, backend, loaded chunks, and camera. The small fixed maps
contain fewer than the 512 chunks needed to exercise eviction. Chromium uses
SwiftShader, so the capture does not qualify dedicated GPU performance. The
runner records each case's page count, page bytes, and chunk-grid upper bound;
it rejects packages above 64 pages, 1 MiB, or 512 chunks. It samples the server's
resident memory across the full browser run and rejects peaks above 1 GiB; that
aggregate does not isolate per-case server memory or the browser container.
`AOE_MAP_PACKAGE_DIRECTORY` can point the server at a verified package
directory without copying packages into the normal creator store.
Historical land-use metadata counts known coverage samples separately from
pages prepared without a coverage grid; omitted values are not treated as land
or zero.

The original `coast_estuary` request was centered on Cairo and produced zero
water coverage, so it was rejected as a coast capture. The corrected request
uses 31.4 N, 31.5 E; `coast-correction.json` records both package hashes,
requests, water-page evidence, and source-lock identities. The corrected package
has nonzero ocean coverage but no inland-water samples, so this capture
qualifies a Nile Delta coast case (renamed `nile_delta_coast`) and does not show
an estuary channel. The `river_lake` case remains the separate inland-water
qualification.

The creation service runs one job at a time and queues at most two more. It
retains at most 128 job records in memory, evicting the oldest terminal record
when new work is accepted; running, cancelling, and queued jobs are preserved.
An evicted job ID is no longer available from job status endpoints. Saved map
packages remain independent of this history. With a package directory, bounded history is atomically checkpointed under
`jobs/history.json` before accepting a request, cancellation, or completion.
A restart restores terminal records and monotonic IDs. Interrupted queued or
running jobs become failed with an explicit retry message; cancellation requests
become cancelled. The creator lists retained requests and can retry failed/cancelled work using
its original coordinates, scale, seed and preparation mode. Accepted job IDs
remain in browser storage across reloads and status/activation network errors;
Resume checks the existing job instead of submitting another preparation.
Running or completed work can also be resumed through the history selector. Completed
history requires the matching stored package; a missing package becomes a
retryable failure. The worker does not automatically resume execution after a
restart, but verified source cache entries are reusable. Without a package
directory history remains memory-only. Malformed or oversized history fails
startup explicitly instead of silently dropping accepted work. Preparation has no time estimate until measured progress is
available; a completed job reports zero remaining seconds.
Completion is published only after the map is registered for package retrieval
and activation. Cancellation received while registration is waiting wins over
success; the cancelled result is not registered by that job. Completion and queue advancement share one history checkpoint before becoming
observable. A failed checkpoint rejects new requests/cancellation without
mutating the manager; failure to record a worker outcome marks it and queued requests failed,
retaining their original requests for retry rather than leaving a stalled queue,
and does not publish its package in the running registry. Complete immutable
package files may already exist; startup discovers these valid saved packages
independently of failed/cancelled history, without activating gameplay. The journal is limited to 2 MiB and 128 jobs;
one fixed staging file bounds crash leftovers. One process owns the directory.
Directory-sync failure after rename reports uncertain crash durability in the
server log while retaining the committed state. Partial geographic preparation
files are not garbage-collected by this journal.

The creator defaults to Automatic rivers and a landscape overview: elevation,
history, water and potential vegetation all use 1024 samples. The worker
checks river coverage before acquisition. Covered footprints add vector hydrology;
uncovered ones keep the global overview and record `outside_river_coverage` in
package and job preparation notes, displayed by the creator. Explicit With rivers
rejects uncovered footprints; Without rivers requests the overview directly.
Overview elevation uses area-averaged GLO-90 as described above, so the
creator's `Landscape overview` explanation names it.

Detailed regional elevation is an explicit choice and includes rivers. It
supports squares up to 120 km with centers within 75 degrees latitude and 170
degrees longitude, using a power-of-two grid of 128–4096 samples for approximately
30 m spacing. With rivers plus Automatic detail may also select this regional
path. Detailed requests reject unsupported windows and uncovered river
footprints. Source errors never turn into a fallback. Water, vegetation and
historical land use retain their overview resolution with detailed elevation.

Estimates and active jobs expose the selected preparation mode, sample grid,
spacing, and source limitations. Without a configured worker, Automatic remains
explicitly procedural fallback; an explicit source mode returns an error.
Selecting detailed mode never turns a source failure into procedural terrain.
These grid spacings describe sampling, not a guarantee of source accuracy or
historical precision. Source transfer size and completion time are not yet
estimated; the existing source quotas apply.

## Mutable resource snapshots

`ResourceOverlaySnapshot` schema 1 binds depletion state to the complete map
content hash. Changes are sorted by stable resource ID and contain only amounts
below the generated initial amount. Loading validates the schema, map identity,
IDs, amounts, ordering, revision, and availability for referenced resources
before returning a
replacement overlay. Failure leaves the caller's current overlay untouched.
The revision counts changing depletion calls; zero-removal calls do not advance
it. Restored collision and subsequent depletion use the same authoritative state.

At most 1,048,576 changed resources may be retained or decoded in one overlay.
Adding another changed resource fails explicitly without partial depletion;
already changed resources can still deplete. This is an entry count, not an RSS
claim. The map crate owns the snapshot contract; the server owns persistence and
network publication, and the client keeps mutable amounts outside chunk storage.

## Tests and performance evidence

```sh
make map-test
AOE_MAP_REQUEST=/data/request.json make map-perf
```

Repeated composed-chunk timing is also available through `AOE_MAP_SAMPLES`;
see [ground variety evidence](landscape/ground-variety.md).

`map-test` covers the deterministic map model. Without that variable, `map-perf` samples the bounded
procedural fallback at corners and center and labels its output
`synthetic_fallback_sampling`. It is useful for a quick regression signal but
does not demonstrate a source-backed RTS workload or dedicated-hardware
qualification. The supported evidence is therefore bounded deterministic
generation and synthetic sampling only; use the repository performance gates
plus recorded hardware, source-backed workloads, and a review of frame,
memory, worker, and network budgets before making a production performance
claim.

Resource persistence belongs to the authoritative server process. Activation
loads `resource-overlays/<content-hash>.json` before choosing a start or spawning
units. Files are limited to 4 MiB, and snapshot entry limits still apply.
`GameplayService::deplete_resource_persisted` validates an exclusive candidate,
writes and syncs a temporary file, replaces the snapshot, then commits live
collision state. A rejected write leaves the world unchanged; a failed directory
sync after replacement commits live state and explicitly reports uncertain
crash durability. A stale service revision cannot overwrite newer saved state.
A fixed temporary name limits crash leftovers to one per map and the next
write recovers it under the process lock. One server process must own a package directory; this is not a shared database.
No gather command or economy is introduced.

The gameplay protocol synchronizes sparse resource amounts. Every subscription
receives a complete reset, including an empty reset for an unchanged map. Later
messages name the exact previous overlay revision and contain sorted final
amounts for changed IDs. The server retains 1,024 revision entries, coalesces
repeated IDs, and sends a fresh bounded snapshot when a client has fallen behind
that journal. Each message contains at most 65,536 amounts; larger snapshots
carry explicit `(offset, total)` pages with a shared overlay/subscription revision.
The server reserves the complete page batch before publishing any page. A full
queue defers publication without advancing its delivered revision; a closed
queue disconnects the consumer. Superseded subscriptions cannot change the view.

The client retains at most 1,048,576 changed amounts separately from immutable
chunks. Snapshot pages must arrive in order and assemble atomically; incomplete
or invalid pages cannot replace the previous complete view. The SDK accumulates
pages, clearing its sparse amounts only on the first page. Exhausted resources
are filtered before rendering, so chunk eviction and
reload cannot restore their sprites. Unknown resource state hides sprites until
the initial reset arrives. Welcome and world replacement clear this state;
a malformed or discontinuous update closes the socket and requires reconnect.
Reset/delta validation, persistence-to-wire reconnect, queue overflow, and cache
capacity are covered by native tests; both browser render backends are covered
by the general E2E suite. Those tests do not yet constitute a source-backed
interactive depletion or long-session performance qualification.

Worker lifetime is bounded in the Dockerized Linux server. Preparation has a
two-hour deadline and footprint projection a 30-second deadline. Cancellation,
output overflow, deadline expiry, and normal worker exit terminate the worker's
owned process group, including GDAL descendants, before joining pipe readers.
Requests remain limited to 64 KiB, responses to 512 KiB, and diagnostics to
8 KiB. Oversized output fails explicitly; readers drain without retaining excess
bytes until termination, so a full pipe cannot prevent cancellation. Input is
written separately so a worker that never reads stdin remains cancellable.
The durable job journal described above records interrupted work; process
termination alone does not remove every partially prepared source/cache file.

Server-driven detailed preparation owns a separate directory below
`<cache>/worker-scratch/`. The server and worker hold shared file leases;
startup and the next preparation recover only directories with no live lease.
Normal completion, failure, and cancellation remove the owned scratch after the
worker group has been reaped. This bounds crash leftovers without deleting an
active worker's pages. Cached source objects and resumable downloads remain
shared. This ownership applies to detailed pyramid staging, not to every
provider extraction temporary or incomplete immutable publication file.
Direct CLI preparations retain their existing local staging cleanup behavior.

Preparation status has optional version-1 `progress` evidence. Named phases
cover source acquisition, overview/water sampling, pyramid construction,
publication, and server verification. Downloads report bytes for the current
source only; detailed pyramid construction reports persisted pages against
its exact four-layer total, including partial edge pages and all levels.
Counts are phase-local, never an overall completion percentage or time estimate.
Unknown totals remain absent. Active status exposes these counters only while
running; cancellation and terminal history do not retain stale progress.

The worker atomically replaces a small progress file in its leased scratch,
at most four times per second except phase changes and final counts. The server
polls at most five times per second and accepts only regular files, version 1,
known phases/units, at most 4 KiB, and coherent bounded counts. Malformed or
missing progress retains the last valid observation and cannot publish a map.
Progress is best-effort telemetry: write failures do not change job outcome,
and brief phases may pass between polls. The existing cancellation, process
and output bounds remain authoritative. No overall percentage is supplied until
successful completion; no remaining-time estimate is manufactured.

Creation POST requests may carry `Idempotency-Key`, exactly 32 lowercase hex
characters generated independently of the map seed. While its job remains in
the bounded 128-record history, the same key and normalized request/preference
return the original job, including after restart, without another worker launch.
Changing coordinates, seed, scale or preparation preference with an existing key
returns HTTP 409. Invalid keys return 400. The job journal (schema 1, the only
accepted schema) persists keys; malformed or duplicate saved keys fail startup.
Retiring a terminal history record also retires its key: this is bounded request
recovery, not an indefinite global deduplication service.

The creator stores the key and original request before POST, then replaces them
with the accepted job ID in one localStorage value. After a lost acknowledgement,
`Recover request` resends that exact submission after reconnecting. Transport or
server failures keep the key; explicit 400/409/429 rejections permit a corrected new
request. A returned job ID resumes normal polling and activation. If browser
storage is unavailable, same-page retry still reuses the key; reload recovery
then relies on server history. Deliberately retrying a failed/cancelled job uses
a new key so it can perform new work.
