# Entry sequence

The root page opens the cinematic once per browser session, then the main menu.
`?skipIntro=1` opens the menu immediately; `?play=1` opens the game directly.
The menu's *Watch Game* opens it as a spectator ([watching](../../docs/spectator.md)).
`?menu=1`, which a spectator who quits is sent to, shows the menu once instead of
returning to a running match.
Existing camera fragments also open the game directly, preserving capture links.
When WebGPU fails on a start screen, the restart to WebGL2 adds `restart=menu` or
`restart=setup` beside `renderer=webgl2` in the fragment. The page then returns to
the menu (also from Load Game) or to the setup with its saved choices, without the
cinematic. The mark stays in the address, so a later reload by hand keeps the
start screens too; a running match still resumes first.
`?introStills=1` keeps the cinematic timing but uses its animated poster fallback.
The game renderer starts after the cinematic finishes or is skipped, so GPU
recovery cannot replace the entry document during its playback. Its module
(`/pkg/aoe_client_bg.wasm`) is downloaded and compiled by
`loading/module.js` while the interface modules are still loading. The async
script and `bootstrap.js` import share the same promise. The HTML also preloads
the client glue module without evaluating it. The renderer waits for the
cinematic and resume decision as before. If that early attempt fails, or the
browser has no streaming compilation, the client downloads the module itself
when it starts, and a failure is reported there as before.

The opening preloads four muted, inline, non-looping clips. Each plays at normal
speed. A shot follows its clip's own length: the next shot begins its 0.7 s
crossfade while the previous clip plays its last 0.7 s, so no final frame is
held (`shotSchedule` in `cinematic.js`; clips default to 3 s until their
metadata loads). Posters remain beneath video until playback begins, and handle
rejected playback or media errors. Posters and clips are requested when the
cinematic starts, so a visitor who has already seen it downloads neither.
The castle closes the sequence, with the logo revealed after its motion ends.

Skirmish owns map creation using the current map request schema and retained
job driver in `web/map-jobs.js`. Automatic preparation and rivers are defaults.
There is no in-game creator. Quit to Main Menu returns to the entry menu.
The Resume action adopts a retained accepted job into skirmish loading,
including when the driver is already polling it after a reload. Unaccepted
saved submissions, refused jobs and unknown retained IDs are dropped.
Loading Cancel uses the cancellation API and returns to setup after confirmation.
Loading shows one monotonic bar from submission until the game opens
(`progress-model.js`, drawn by `loading-bar.js`). Stages run in order (job
phases, activation, match build, terrain wait); each has an expected duration
scaled by map size (area) and opponents, and calibrated by the median ratio of
this browser's last six runs (`aoeworld.load-history` in local storage). The bar
uses the timings to weight stages, eases every frame, and never goes
backwards. Only the real finish reaches 100%. The first time label uses
recorded stage timings, scaled to the new request. Province generation during
publication and navigation use in-game tile area. Preparation timings come from
runs that generated the map. As server counts establish
a processing rate, that rate replaces the current stage's estimate. A
completed run of the same request supplies a measured tail when available.
A stalled count increases the time left. A new stage or total uses the
initial estimate until it has its own measurements. The server's text and
counts stay in the status line. `aoeStart.loadingReport()` returns timing and
progress samples.
After activation, loading waits for the
activated map hash, zero pending and failed scene chunks, a new presented frame,
and a connected game. The minimap may still be loading or using its schematic;
its background request and retries continue during play. It centres the Town Center
(or the starting scout when no village exists) before fading, including when the geographic
centre is water. Preparation and activation failures offer a route back to setup.

The eight player colours are saved in session storage and passed to the game
as `#playground data-player-colour` and the `--player-colour` CSS property.
Units, buildings, hidden-unit contours and minimap markers use their owner's
colour on WebGPU, WebGL2 and Canvas. Players 1–8 use blue, red, green, yellow,
cyan, purple, grey and orange. Choosing a banner swaps that palette slot with
the human's slot. Beyond eight, the palette cycles with alternating darker
(9% per step) and lighter (7% per step) shades, repeating after 104 players;
the supported 100-player match has 100 distinct RGB colours. Recolouring uses
the imported player masks, preserving unmasked artwork and shadows.
Selecting a foreign actor shows its player number and hides commands. Hostile
selections have red rings; units grant vision and accept orders only for their
owner.

**Local paintings.** `make assets-series-art` writes JPEG copies of the owner's
24 generated series and `manifest.json` into ignored `local-assets/series-art/`
(never Git); the server publishes them at `/series-art/` when that directory
exists (`art.js`). The main menu shows a random "Kings with globes" painting on
every visit. Each loading screen picks a random series and shows its paintings
one after another, 5 s each with a crossfade and slow drift (`loading-art.js`),
named in a small caption. Without the copies the bundled paintings remain.

Artwork provenance is in `web/art/README.md`. The bundled Cinzel display font and Linux Libertine text font (`web/fonts/`)
are SIL OFL 1.1, under `FONT-LICENSE.txt` and `LIBERTINE-LICENSE.txt`; screens need no external font
request. Reduced-motion preferences disable pans, fades and bar animation.

Browser specs in `browser/tests/start/` cover entry, requests, progress,
errors, reload resume and capture hooks.

The opt-in `skirmish-startup-*` phase of `make ui-proof` measures a real-art
France start with 99 opponents, at 960 km and 240:1 compression. Point
`.cache/ui/proof.json` at an idle, real-pack development server, for example
`{"phase":"skirmish-startup-run","url":"http://127.0.0.1:8109/"}`.
Prepare that source-backed request with `AOE_PRESET_MAPS` before measuring.
Restart the server and use a fresh browser context for each cold minimap run.
Results under `.cache/startup/` separate the playable frame from the optional
raster's completion and retain resource timings, screenshots, the first
estimate's error and the loading phase and estimated time displayed every
30 seconds. Set `startup.map` to the latitude, longitude, side in kilometres
and compression as strings to measure a different request. Set
`startup.requireFreshMap` to require both a first estimate and a measured
water-sampling stage.

**Opponents** sets up to 500 Rust AI players beside you (default 7, saved
in session storage), each with the standard start and uncapped population.
Choose a map with enough land for every village. The server reports the
limit in `GET /skirmish`. With Python hosts the limit is 99, and without
a host in Python mode the game is played alone. With opponents, once the map job has
completed `web/start/skirmish.js` asks the server for the match
(`POST /skirmish`) instead of activating the map, and loading shows the
server's own phases with their counts: opening the prepared map, villages
placed n/N, AI players seated n/M. Only then does the usual terrain wait
start. Cancel and Quit to Main Menu call `POST /skirmish/stop`, which ends
the AI processes; a new game or any other map replaces them too.

**Returning resumes the match.** A tab holding a resume token (local
storage, shared by tabs on this origin) first asks `GET /skirmish` before choosing
the cinematic or the menu. When the server reports phase `ready`, the page skips
both and opens the loading screen ("Returning to your game") on the usual
terrain wait for that `content_hash`, then centres the Town Center. The game's
socket sends the same token, so the server gives the tab its human seat back,
whether or not another page sits in it. An unrelated world's token is replaced
by a fresh one for this world. The AI players keep playing
throughout: the server stops them only after 5 minutes with nobody in the human
seat. If no match is running, the page falls back to the cinematic or menu as usual.

The terrain wait has no wall-clock failure deadline: a ready, connected match
keeps loading under CPU pressure. The scene's pending chunk count is shown as
"Opening terrain · n chunks remaining"; retrying terrain requests have their
own message. Definitive preparation/activation errors still open the
error screen. Both new games and reloads use this wait.

The Country size (960 km at 30:1, 16,000 tiles a side) centred on the
chosen location gives a whole-country map such as the one behind
`make scale-match` (all of mainland France from 46.6 N, 2.5 E). Its map job
reuses the source-backed package when the server holds it and was started
with that request in `AOE_PRESET_MAPS`; otherwise the server prepares it
like any other request.

Click the locator map to place a square, drag its centre to move it, or
pull a corner to resize it. Scroll-wheel zoom and World view change the view
without changing the request. The map size menu still offers the standard
sizes, including the 30 km Tiny size used by geographic regressions.
The readout shows rounded map dimensions, a straight crossing at the base
villager speed, and the mean nearest-enemy distance of the ideal village
positions. Terrain and the match seed can move the actual starts. The solid
projected outline comes from the geographic worker; an approximate outline
remains usable when that worker is unavailable.

On load, a saved submission is resent once after the controller connects, using
its original idempotency key and body. Acceptance is adopted for Start/Resume;
only definitive refusals clear the request. Network failures and server errors
retain it. Recovery has a bounded timeout, so setup can always offer a retry.
The source qualification still checks both preparation profiles through setup
and resumes completed retained jobs after a worker-free server restart.
