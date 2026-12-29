# Geodata sources, licences and where packages may live

Owner's request (2026-11-26): "all of it on real maps that are really in the game, no more
synthetic maps that are just used for CI". The pinned map is the owner's Anatolia request
([`qa/anatolia-map.json`](../../qa/anatolia-map.json)); `make game-map` makes sure its package
exists and prints its hash and directory ([workflow](workflow.md)).

## Sources of that map

The licence column is the string recorded in the code (`crates/geodata/src/source_catalog`);
nothing here is legal advice. The attribution column says what the named licence asks of anyone
who shares the data or a work made from it. The code records no credit line, so the exact wording
is still to be confirmed by the owner before any package is shared.

| source | recorded licence | attribution the licence asks for |
| --- | --- | --- |
| ETOPO 2022 v1, 60 arc-second surface (NOAA) | NOAA public domain | none required; credit NOAA NCEI as courtesy |
| Natural Earth 5.1.1, 1:10m land | Natural Earth public-domain terms | none required; credit Natural Earth as courtesy |
| Potential biome v0.2, Zenodo record 3526620 (raster and class table) | **CC BY-SA 4.0** | credit the authors, link the licence, state changes; **share-alike**: an adaptation is shared under the same licence |
| HYDE 3.2.1, DANS-25G-GEZ3 (baseline, general supplementary, README) | dataset metadata CC0; release README CC BY 3.0 | credit the HYDE authors and cite the dataset for the README terms |
| HydroLAKES v1.0 | HydroSHEDS license; CC BY 4.0 product attribution | credit the HydroSHEDS / HydroLAKES authors, link the licence |
| HydroRIVERS v1.0 regional archives | HydroSHEDS license for scientific, educational, and commercial use | credit HydroSHEDS as that licence states |

Two more layers exist in the code for small maps only (a footprint of at most 96 one-degree
tiles; Anatolia needs more): Copernicus GLO-90 ("Copernicus DEM public COG licence") and ESA
WorldCover 2021 ("CC BY 4.0; ESA WorldCover attribution required"). The Anatolia package uses
neither. Package manifests list the lock of every source they used (`source_locks`).

## City names

The server fetches the GeoNames cities15000 extract into the local geodata cache through the map worker when a new match starts without it (`make geodata-cities` does the same by hand). Without it the skirmish status carries a `warning` and seats get invented realm names shuffled by map, cut and match seed. The league, nightly games and fidelity runs use the same lookup. A recording with invented names can show real cities on playback using its first save and the cut origin, without rewriting the recording. Each AI takes the most populous available city name within 250 km of its starting Town Center, with distance breaking ties. If that radius has no unused name, the server uses the nearest unused city. The data stays local, and saves preserve the names assigned at match creation. The same fetch caches GeoNames `admin1CodesASCII.txt` and `admin2Codes.txt`: on geographic maps the province view names each province after the first-level region (second level where more than three provinces share one) holding most of the people in the cities inside it, with compass qualifiers or numerals keeping names unique. Procedural maps and caches without those files keep the invented names. City data is provided by GeoNames under CC BY 4.0. [GeoNames extract documentation](https://download.geonames.org/export/dump/readme.txt)

## Where generated packages and sources may be kept

- **Caches and private drafts only.** CI keeps the maps of the benchmark places in the GitHub
  Actions cache, beside the stage lists of the nightly benchmark game. The maps of the place pool
  are assets of the **draft** release `benchmark-pool`, and one archive of the Anatolia package is
  the asset of the **draft** release `game-map-seed`; only people with write access to the
  repository can see a draft ([workflow](workflow.md#the-owners-pinned-map-make-game-map)). It is never a
  published release asset and never a workflow artifact, and the draft is never published; the
  sources are never uploaded anywhere. A package carries data derived from the CC BY-SA 4.0 layer,
  so handing it to anyone (a published release, an artifact that every reader of the repository can
  download) is a redistribution with share-alike and attribution duties.
- League saves include resource changes that identify tiles. Their two-day
  [handoff](../scale/benchmark-stages.md#every-night) contains only ciphertext.
  Keys stay within the same Actions cache scope as the benchmark data. No map
  package, source data or original art enters this handoff.
- **Publishing a package or the sources needs the owner's decision.** No agent, workflow or
  pull request makes it. If the owner decides to publish, this page is where the attribution text
  and the licence of the published package are written first.
- Locally, `.cache/` and `local-assets/` stay out of Git ([workflow](workflow.md)).
