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

The pinned game map is Anatolia. See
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
in the common Git directory), so every worktree and container finds one map. Measured on 2026-11-26 (Apple
silicon, OrbStack): 9 sources, 6.87 GB to download in about 9 minutes, 7.0 GB on
disk, generation about 20 s from a warm cache, package 66 MiB in 1,901 files.
The `61633e71` package that scale docs cite was made by the generator before #1036
(river channel sampling); the same request now gives another hash.

CI cannot generate the map, and it cannot cache 7 GB of sources (the repository's 10 GB cache is
shared with the build caches): `data.hydrosheds.org` (HydroLAKES, HydroRIVERS) answers the GitHub
runner HTTP 403, a Cloudflare challenge (the first warm run on 2026-11-26 fetched the 6.0 GB
overview stack in about 4 minutes and then failed there), and nobody works around that. So CI
plays no map of its own: since #1109 step 6 the pull request games play the stage lists of the
nightly benchmark game, whose summary job stores them in the Actions cache with the map of their
place ([stages](../scale/benchmark-stages.md)). The `game-map` workflow and its restore action are
gone. The private **draft** release `game-map-seed` still holds one archive of the Anatolia package
(hash `2636a423…`, in the old package format; the same request now gives `0464a7e0…`); it is never
published.

**Licence.** One source layer is CC BY-SA 4.0, so a package lives in the Actions cache and in
private drafts, and nowhere else: never a public release asset, never a workflow artifact, never a
published draft ([licences](licences.md)).

## Tests and performance evidence

```sh
make map-test
AOE_MAP_REQUEST=/data/request.json make map-perf
```
