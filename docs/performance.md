# Performance evidence

## Shared formation movement

`make test-formations-perf` uses release optimization to compare 200 individually
ordered militia with the same army ordered as one Line formation on the same
synthetic 4,096-tile map.
Fog is disabled to isolate movement. Both armies remain in transit during the
200 sampled ticks after 800 warm-up ticks; order issuance and initial assembly
are excluded. The output reports route requests, actual fresh route searches
(including scheduler restarts), and movement-phase mean, median and p95.
`make test-formations` additionally covers one-tile obstruction squeeze/re-form,
slowest-member speed, deterministic replay, queued turns and combat modes,
posture changes, fog batching, and 4,096-member local-work bounds.

Members never create route planners. One group leader carries the centroid's
ordinary scheduler state and portal guidance. Local steering shares at most
16,384 cached visibility tile probes per tick across all groups, plus up to
three immediate-step probes per member; cached rays span at most 96 tiles.
Groups rotate their starting member and group each tick to avoid starvation.
Shared breadcrumbs retain at most 128 tile crossings. Nearby AI march groups
also share their public land queries instead of spending one per soldier.

Elapsed times on this shared machine are informational. Lower route-search
counts do not establish a p95 timing improvement, finished RTS performance,
or Firefox/GTX 1660 Ti hardware qualification.

`make perf-smoke` runs the 8-client, 8,000-entity scenario through the
authoritative gameplay WebSocket at `/game/ws`, using the production
`GameWorld`. `make perf-ci` adds the 64-client, 128,000-entity
distributed and hotspot scenarios. `make perf-full` adds a comparable
8k/32k/64k/128k population series with 2,000 units per client and fixed seed
and map dimensions. It also adds two sparse-world scenarios: they contain
identical active entities in 1,024² and 16,384² logical maps. The runner
verifies client and population counts, two deltas per
client, hotspot visibility of at least 10,000 sprites, and equal sparse-query
work. Reports are written to ignored `reports/perf/*.json` and Markdown.
`make perf-soak-10` and `make perf-soak-30` repeatedly start the target
server and connect all 64 protocol clients for fixed 10- and 30-minute runs.
They check every cycle's snapshots and deltas, report cumulative encoded
traffic and retained process RSS, and fail if retained RSS exceeds 1 GiB.
Nightly and weekly workflows dispatch the respective durations after the
workflow reaches the default branch.
`make perf-stress` starts the 256,000-entity, 128-client beyond-target
scenario. It requires 127 subscribed clients to receive snapshots and deltas,
and the 20,000-entity hotspot client to receive an explicit protocol-limit
error. This reports bounded overload behavior; it is not a beyond-target
timing or rendering pass. The weekly workflow runs this scenario after it
reaches the default branch.
`make perf-pressure` schedules 10 subscriptions per client at fixed intervals
for a 64-client hotspot scenario. Camera regions and sizes change at every
offer, independently of response completion. The report records every offer,
snapshot latency, missed offer deadline, maximum response backlog, server tick
deadline misses, four reconnects under load, and a paused slow reader. Hosted
timing samples are informational; missing scheduled work or protocol responses
fail the workload.

`make perf-scale` is the headless 100-player, 100,000-unit tick and server
fan-out measurement; its numbers and hot spots are in
[scale measurements](scale/measurements.md).

`make perf-groups` places about 11,000 militia in 200 armies on open procedural
ground, sends neighbouring armies through each other and reports the movement
phase and the movement span split (`PERF_GROUPS_ARGS` passes flags;
`PERF_GROUPS_ARGS=--attack-move` makes the crossing armies attack-move, so the
run also prices the attack-move look and the fights). It is the
baseline for the [group movement rewrite](movement/group-movement-rewrite.md).

The Playwright hotspot camera test uses a 1920×1080 browser viewport and
collects bounded frame-interval, client decode/update, and CPU render-submit
samples from the Rust/WASM client. It records navigation-relative first-visible
time, WASM memory size, resident and
visible counts, and persistent GPU resources in its JSON attachment. The
synthetic renderer uploads one small mask atlas on initialization and tints it
per player. This test checks that the atlas and other persistent resources are
reused through camera churn and zoom. Browser timings are informational on
shared hosts. The raw samples and browser identity are saved to ignored
`reports/perf/browser.json` and uploaded as CI diagnostics.

The native DAT atlas measurement on 2026-10-20 used trial pack
`0389690a9b3ca887c53aa1afc6ee7f9247f1e63513d07582eaf0d4a56c8fd3a2`.
After applying the client's existing idle/fisherman selections, its 4,859
entries still overflowed the two object pages (7,968,239 object pixels).
Sampling the 60-frame Dock wake at every second frame, with 300ms per retained
frame, preserves its nine-second loop and saves 535,997 pixels. The measured
result is 4,829 entries and 7,432,242 object pixels, packed by
`make building-proof` into the unchanged four 2048-square RGBA8 pages:
67,108,864 bytes (64 MiB). CPU atlas storage and GPU texture payload retain that
same bound; this is not a measurement of driver overhead or dedicated VRAM.
The 5,120-entry limit is unchanged. The strict `make test-assets-pack` full
original-catalog qualification remains unavailable on this trial: its optional
rock 15033 and snow 15026 sheets are absent. Portable complete-catalog tests
and this real available-source measurement are separate evidence.

The [generated late-game workload](scale/late-game.md) adds 100 seats and
14,000 units with gathering/drop-off trips, full production queues, research,
idle and marching armies, and wildlife. It runs in `perf-ci` and `perf-full`, not `perf-smoke`;
`make perf-late-game` isolates its three repetitions. Reports include every
simulation and fan-out phase's raw samples, p50/p95 and median run percentiles.
Its instruction baseline was re-taken on 2026-10-26 at 143,767,781 (from the
pre-optimisation 240,341,066) with `make perf-baseline-propose`, so the threshold
guards the active worksets, route-cache index and walking proposals; viewport
queries were re-taken at 183,030 (from 257,593) for the ordered collection; the late
game's allocation count was re-taken at 5,671 (from 4,733) for the Vassal economy
phase and gatherer reservations bundled with it. On 2026-10-27, rebased onto
#573's unit avoidance, the same workload measured 431,004,141 instructions, 10,168
allocations and 4,751,988 allocated bytes in CI, and these became the baselines:
blocked gatherers re-planned whole approaches under avoidance (8,531 route searches
per 64 ticks against 906). The radius-movement change that follows cut the tick
to about 260M instructions. The −40.2% above therefore holds only for dev before
#573; this batch's net late-game claim is the 431M measured on top of it.
On 2026-11-14 the late game was re-taken at 140,826,786 and target-distributed at 9,780,464, baseline and `instruction_reference` both (from 240,557,748 and 10,330,744; workload hashes unchanged):
a tightening: the old reference sat 71% above the tick, so the +10% creep guard let it grow 88% before firing and only the +3% comparison with dev, which stopped #846's +33.7%, was live. The same day it became the eight ticks from 385, at 1,343,891,456 for both (CI's count): dev's single tick cost 141M against 168M averaged over the eight, since cold portal builds land in some ticks and not others, and #846's +33.7% was +14.6% over the window. On 2026-11-21 (#978 slice 1b) the late-game workload gained a human seat with a 200 by 200 view at unit zoom over seat 0's Town Center, so unseen units take the level of detail that live games use; its hash changed and both rows were re-taken at 1,290,088,816 (total) and 979,759,719 (main), baseline and `instruction_reference`. A second workload, `late_game_x4` (the same 100 seats with four times the villagers and soldiers, 55,900 units, warmed 96 ticks), adds two rows at 6,677,857,977 and 5,753,676,657, so the gate sees cost per unit: four times the units cost 5.9 times the main thread. The other rows kept their baselines and references. On 2026-11-23 (#1011) the late game became the 64 ticks from 385, at 6,189,477,281 (total) and 4,208,907,934 (main), baseline and `instruction_reference` (a local count of dev 0b8a0f12a; local and CI counts of the eight-tick window agreed within 0.3%). Over eight ticks a cold region load of about 430M instructions, from one route's endpoint proof, fell inside the window on #1011 and outside it on dev, so the main row read +99.8%; over 64 ticks the same change is -2.3% (total -1.2%). `late_game_x4` keeps eight ticks (`LATE_GAME_X4_TICKS`): 64 would add about 45G Callgrind instructions to every pull request.

The same radius movement made the small workloads' ticks slower: smoke +63%
instructions (4.93M to 8.03M for the four ticks `perf-smoke` times) and
target-distributed +22%. Deterministic profiles traced it to lazy-evaluable
melee candidate checks in `attack_search`, a second full swept-collision and
terrain pass in `apply_step`, a `BTreeMap` probe per nearby tile in
`destination_point_reserved`, and a 16 MiB zero-fill on the first movement tick
of a 16,384-tile map. `simulation::smoke_ticks` and `simulation::distributed_ticks`
(`make perf-instructions`; `--bench movement_instructions` iterates the same
kernels with late game alone) count those four ticks over the exact
`perf-smoke`/`perf-ci` population and orders, single-worker, and are baselined
in `baselines/perf/micro.json` and shown in the CI performance comment. The
fix leaves smoke at 4.96M, distributed at 10.3M and late game at 236.8M, which
became the baselines.

## Native building atlas

Every building, construction and ambient source packs at full native resolution
(one atlas texel per source pixel); the half-resolution policy is removed. Measured
on 2026-10-21 with `make building-proof` on trial pack
`80d86805bb0ae23d78d26bc64904b068337323d9d18a3d2b1098ecc11dccdc60` merged with its
DE overlay (4,868 selected frames, 1,310 of them terrain). Run it on a pack
directory without symlinked overlay targets (the container does not mount them;
a missing overlay silently drops the `de/` sources and 22 frames).

| Object-domain texels | Frames | Half resolution | Native |
|---|---|---|---|
| Buildings: DAT bodies | 167 | 1,074,659 | 2,556,865 |
| Construction: DAT stages | 15 | 129,827 | 516,263 |
| Construction: fallback foundations | 3 | 32,736 | 130,944 |
| Rubble and Palisade Gate | 19 | 374,896 | 763,216 |
| Feudal supplemental | 1 | 6,888 | 27,552 |
| Dark supplemental and ambient | 77 | 135,687 | 135,687 |
| Fishing | 56 | 79,144 | 79,144 |
| Units | 2,448 | 3,729,060 | 3,729,060 |
| Resources and other objects | 772 | 2,011,223 | 2,011,223 |
| Object total | 3,558 | 7,508,584 | 9,884,418 |

Terrain (its own domain) stays 6,226,430 texels in 1,310 frames. Two object pages
hold 8,388,608 texels, so native resolution overflows them by 1,495,810 texels.
Before the budget moved, the old four pages packed at 82.9, 67.1, 90.7 and 88.3%.

Lossless reclaim was measured first (`make building-proof` prints it): tight
bounding boxes over the colour, player and shadow planes of every selected frame
remove 542,542 texels (17,196 from building bodies, 8,552 from construction
stages), and sharing frames with identical content removes 149,155 more (138,387 in
unit cells, whose team colour the runtime bakes differently per owner). No mirrored
pairs exist. Even with all of it the object domain needs about 9.26M texels, above
the 8.39M of two pages, and a packer that lets objects borrow the terrain pages'
spare rows still overflowed in the browser (the real client selects 9,713,951
object texels). So the budget moved: `PAGE_COUNT` 4 to 5, terrain keeps pages 0-1
and objects take pages 2-4. The packer, the 5,120-entry limit and the 2048 page
side are unchanged. After the change: pages 2-4 pack at 90.6, 92.2 and 52.9%
(9,884,418 of 12,582,912 texels, 2,698,494 free), terrain pages at 82.9 and 67.1%.

Cost of the page: CPU atlas storage and GPU texture payload grow from 67,108,864
to 83,886,080 bytes (+16,777,216 bytes, +25%; a 2048x2048x5 RGBA8 array texture
and one 80 MiB WASM buffer). It is the texel payload only, not a measurement of
driver overhead or dedicated VRAM. The download is unchanged: the source pages
already held full-resolution texels and the old sampling skipped them. Start-up
copies 2.4M more texels (about 9.5 MB); that was not timed separately. The WASM
gzip cap and baseline are unchanged. The two ground sheets this trial lacks (rock
15033, snow 15026, about 950,000 terrain texels) fit the terrain domain's 2,096,642
spare texels by area; no pack with them was available to prove it.

Streaming (2026-10-22): the client loader no longer builds the 80 MiB atlas in
WASM memory. It fills one 16 MiB page buffer at a time and hands each page to
the renderer: WebGPU writes it straight into the texture and reuses the buffer,
so the CPU atlas never exists; WebGL2 and Canvas gather the pages they must keep
(restoration copy, raster source). A source sheet that feeds several pages is
decoded again for each. On the memory spec's webgpu project WASM linear memory
fell from 115.25 to 51.25 MiB and the largest summed Chromium resident size from
about 834 to about 741 MiB (single local runs, noisy by tens of MiB).

Dedicated machines can submit `reports/perf/hardware-environment.json` and
`reports/perf/hardware-samples.json` to `make perf-hardware-check` (or pass
`--environment`, `--samples`, and `--baseline` paths to the Rust CLI). The
environment manifest has `version: 1` and records CPU/GPU models, GPU driver,
OS/kernel, browser name/version, Rust toolchain, a map of full `sha256:`
container digests, memory and CPU limits, CPU governor, GPU power mode,
concurrent job count, and viewport dimensions. The checker requires one
concurrent job and a 1920×1080 viewport. It rejects missing identifiers and
any difference from a reviewed baseline environment.

The versioned sample input records the exact source revision and target-hotspot
workload hash, 128,000 total/resident entities, at least 10,000 visible
sprites, at least 60 seconds of raw tick and frame interval samples, CPU
submission samples, optional GPU timings, and missed tick/dropped frame counts.
It requires at least 20 tick and 60 frame samples per second. A reviewed
`baselines/perf/hardware.json` must contain three distinct sample hashes with
tick and frame p99 values within 5% across runs before a timing result can
pass. The candidate must satisfy 50 ms tick and 16.667 ms frame p99 limits,
zero missed deadlines/dropped frames, and no more than 5% drift from the
baseline median. Missing hardware baseline yields `UNBASELINED`; incompatible
environment or incomplete samples are rejected. The checker retains raw
samples and environment in versioned JSON plus a Markdown summary. No
dedicated hardware or reviewed timing baseline is available yet, so hardware
qualification remains **not established**.

The browser bundle uses the `wasm-release` Cargo profile: size-oriented
optimization, full link-time optimization, and one code generation unit.
`make build-wasm` produces this profile before binding the browser module;
native server and benchmark builds retain their existing profiles. Browser
E2E checks exercise the resulting shipped bundle. The gameplay bundle is
`web/pkg`; the diagnostics app uses `web/diagnostics-pkg`, including its replay
verification kernel. Both are built by `make build-wasm`, and `make perf-wasm-cap`
requires both optimized gzip artifacts to fit the same unchanged baseline cap.
`make perf-wasm-functions` writes per-function Binaryen metrics to
`reports/perf/wasm-functions.txt`
for diagnosing size growth; it does not change the baseline.

`make build-wasm` also emits the current build-assembled WGSL programs into
ignored `web/pkg/*.wgsl`. WebGPU downloads and validates both before creating
pipelines; download/validation failures follow the normal WebGL2/Canvas recovery
path and its initialization deadline. Native generation and browser unit tests
use the same shader templates. Production WASM contains only the loader.
Recovery URL serialization and startup diagnostics run in JavaScript: formatting
the live camera's floats in Rust would retain its full decimal formatter solely
for a browser navigation. Camera, seat and unknown fragment fields are preserved.

#### Browser size baseline

The block guards against a jump, not an absolute ceiling, but a fixed baseline
makes every feature spend the same allowance. On 2026-11-03 dev went over the
378,521-byte cap, refusing unrelated changes, and #672 left only 2,569 bytes of
room, so the owner approved re-taking
the baseline at 375,952 gzip bytes, measured with `make perf-wasm-size` at
`85ceef00c`; the +25% block is now 469,940 bytes. The perf comment still
shows every change's size difference. Re-take it deliberately when the allowance
is spent, after checking `make perf-wasm-functions` for waste.

#### Browser size investigation

At `a2f5099d432e`, `make perf-wasm-size` measured 376,727 gameplay gzip bytes
and 90,268 diagnostics gzip bytes. The unchanged 378,521-byte cap left only
1,794 bytes for gameplay growth. `make perf-wasm-functions` (Binaryen 108,
before `-Oz`) identified these uncompressed contributors:

| Contributor | Function bytes |
| --- | ---: |
| B-tree node specializations | 109,039 |
| Serde-related functions | 40,949 |
| Main animation closure | 19,619 |
| Projected surface triangles | 19,154 |
| Prepared-world rendering | 17,528 |
| Native-frame DEFLATE core | 7,377 |

These are diagnostic function totals, not gzip attribution; inlining and shared
callees prevent assigning compressed bytes to individual features. Formatting
the general asset error also retained PNG and JSON error formatters. LLVM's
`opt-level = "s"` was tested and rejected: gameplay grew to 394,773 gzip bytes
(diagnostics shrank to 87,701). Keep `"z"`, fat LTO, one codegen unit and
`wasm-opt -Oz`; neither the baseline nor the cap changes.

Lookup-only native-cell, placement, upload, interpolation and shot-timing maps
use hash tables. Their output order still comes from semantic vectors and
authoritative unit maps, which remain ordered. This measured 372,720 gameplay
gzip bytes (4,007 fewer; 5,801 bytes below the cap); diagnostics stayed at
90,268. Identity tests cover every native pixel input and first-encounter IDs.

Native frame validation returns its own error type, preserving the exact
diagnostics and importer context without retaining PNG/JSON/I/O formatters in
the browser. Gameplay gzip measured 372,720 → 368,482 bytes (4,238 fewer;
10,039 bytes below the cap); diagnostics remained 90,268 bytes.

The comparison logic has explicit `PASS`, `REGRESSION`, `UNBASELINED`, and
`INCONCLUSIVE` verdicts. A missing baseline or sample cannot pass. WASM size is a
trend, not a budget: only a jump of more than 25% (`perf::THRESHOLD_PERCENT`; 5%
until 2026-10-27) is a `REGRESSION`.

### Instruction gate

CI runners are noisy, so performance is gated on Callgrind instruction counts (deterministic), never elapsed time. The
pinned analysis image counts eight kernels (simulation, protocol, palette decoding; `crates/harness/src/perf_micro.rs`)
in ten rows: late_game and late_game_x4 run on 4 workers with `--separate-threads=yes`, and its main thread (`late_game_main`, the
serial path a tick waits on) is gated as below, while its total over all threads fails only above +10% (owner 11-19:
the gates must see parallel work). Each row is compared with its `instructions` baseline in `baselines/perf/micro.json`:

| Row against its baseline | Result |
|---|---|
| above +1% | warning note in `make perf-ci` output and the PR comment |
| above +3% | `REGRESSION`: `make perf-ci` fails |
| below -3% | note asking for a refresh with `make perf-baseline-propose` |
| more than +10% over `instruction_reference` | `REGRESSION` (creep guard), whatever the baseline says |

`instruction_reference` is a fixed anchor per kernel, so many accepted small steps cannot add up. `make
perf-baseline-propose` writes a proposal that keeps the committed reference; only a deliberate, reviewed edit of the
reference (with the reason recorded here) moves it. Baselines are lowered or raised only in a reviewed commit. On pull
requests a row also fails above +3% of the latest passing dev run; a deliberate increase (owner 11-24, cap removals
"would raise cost") raises the row's `instructions` (and `instruction_reference` if needed) and names it in
`accepted_increase` with its reason and the dev count it was raised over: it is then gated against that baseline, not
the dev run, until dev counts more. A refresh drops it. Elapsed-time rows (tick p50/p95, protocol pressure, scale and
multi-thread workloads) stay informational and never gate.

**Critical path (informational).** Owner 11-24: instructions must compare to wall time once work runs on workers. For
each kernel run on workers, `make perf-ci` adds a row `<kernel>_critical` (`late_game_critical`,
`late_game_x4_critical`) with no baseline that never fails, and its PR comment note gives the parts. Definition: the main
thread's instructions plus, for each parallel phase, the busiest worker's instructions in that phase. A phase is one
parallel call site: the jobs a worker starts from its idle loop (`wait_until_cold` at recursion level 1, so a nested
job counts once in its parent), labelled by the last `aoe_` path in the job's type name; the work-stealing search and
sleep are not phase work. Per label the maximum is over the whole measured window, so the figure is a lower bound of
the sum of per-call maxima, never below the workers' total divided by their number. The numbers come from Callgrind's
`--separate-threads=yes` files `callgrind.<kernel>.tN.pM.out` under `target/gungraun` (`perf_micro/critical.rs`); a
kernel whose files are gone reports the row unavailable. The row can be gated only after a dev run sets its baseline.
With one worker the helpers run inline on the main thread, so the critical path equals the main thread and the total
(measured 2026-11-25 on `late_game`: 9,673,500,814 for all three). With four workers: main 7,367,750,783, critical path
8,015,510,075 (four phases, 647,759,292), total 9,709,560,236.

Binaryen optimizes the WASM bundle before gzip
size comparison. Reviewed baselines live in `baselines/perf/`;
`make perf-baseline-propose` writes proposed replacements to ignored reports
without changing the baselines. The WASM size baseline is re-taken in a reviewed commit when merged product code
leaves `dev` itself under the allowance (2026-10-10 at 228410 B, 10-11 at 236275 B, 10-12 at 248103 B, 10-14 at
261677 B, 10-17 at 274135 B, 10-20 at 287702 B, each measured on `dev`). The growth that last re-take absorbed, by
pull request branch:

| Pull request | Change | Growth |
|---|---|---|
| #516 | Building menu, placement, construction and building panels | about +5 KB |
| #517 | Militia, villager combat and wildlife animations | about +5 KB |
| #519 | Fog of war: explored, fogged and visible tiles | +2.35% |
| #520 | Fishing: fish, the Dock and Fishing Ships | about +7 KB |

On 2026-10-20, the same source tree measured 287584 B with Rust 1.93.1 and
284927 B with Rust 1.99.1 (-0.924%), so the WASM baseline stays at 287702 B;
only its toolchain identity changes. Diagnostics measured 84358 B and 83308 B,
respectively, and retain the shared gameplay cap.

On 2026-10-24, PR #567's
[target-performance report](https://github.com/Anko59/AoeWorld/actions/runs/40073429466)
at merge revision `67f1947dabe77cd8d86c544aa776a30564107bef` measured gameplay
WASM at 302106 B: 19 B above the unchanged 302087 B cap (287702 B + 5%).
All twelve instruction/allocation comparisons passed. The corresponding head
`a4920de316ec43e661ffc3e6f8d1bd3e6920e24a` passed local `make perf-ci` at
302032 B, leaving only 55 B; the local/CI size difference was 74 B.
The memory diagnostic serializer constructed a second nineteen-element array
of keys and counter values on each observation. Keeping the keys in static
storage and serializing a compact counter array in place reduced local
`make perf-ci` to 301791 B (-241 B), leaving 296 B under the same cap.
The JSON fields, integer values and renderer pairs are unchanged and covered
by a browser WASM regression test. The diagnostic bundle remains 84994 B.
No baseline or threshold changed; these are bundle sizes, not gameplay timing
or dedicated Firefox/GTX 1660 Ti qualification. `make perf-ci` now prints every
comparison's metric, observed value, baseline, allowance and verdict, and
includes the same rows in its Markdown report.

The instruction baselines below were re-taken for the toolchain change, same tree,
using `make perf-instructions` with Gungraun 0.19.4 and Valgrind 3.19.0:

| Kernel | Rust 1.93.1 instructions | Rust 1.99.1 instructions | Baseline action |
|---|---|---|---|
| Palette decode | 238987 | 243938 | Re-taken (+2.07%) |
| Snapshot encode | 207518 | 206498 | Kept at 207527 (within 1%) |
| Simulation advance | 675830 | 712509 | Re-taken (+5.43%) |
| Viewport query | 269812 | 257593 | Re-taken (-4.53%) |

All four allocation byte/count pairs were unchanged: palette 17152/257,
snapshot 16376/11, advance 0/0, and viewport 54024/84. Workload identities,
tool versions, and the 5% regression threshold stay unchanged. These are
deterministic kernel measurements, not gameplay timing qualification.

The next queued client work, DAT building composition (#518, about +3.1 KB) and the Feudal
economy (about +0.77%), fits under the new cap. A baseline moves only in its own reviewed
change, with the reason recorded here. These measured deterministic comparisons pass
locally. Encoded network bytes and tick durations are informational because
they vary with scheduling. The dedicated hardware environment and
qualification are **not established**; 20 Hz simulation and 60 FPS rendering
have not been qualified for real gameplay. Future pathfinding, combat,
economy, and fog of war require representative workloads before acceptance.

Repeated map chunk timings and deterministic ground-variety work bounds are
recorded in [ground variety evidence](geodata/landscape/ground-variety.md).

`make perf-wasm-cap` measures (`make perf-wasm-size`) and then runs
`aoe-harness perf-wasm-size-check`, the same comparison against
`baselines/perf/wasm.json` that `perf-ci` makes. Size is a trend, not a budget:
every run prints the growth over the baseline, and the check fails only on a jump
of more than 25% (`perf::THRESHOLD_PERCENT`), so ordinary growth never costs a
ship cycle or a baseline re-take. It is a
preflight gate for any change that selects the performance suite (a client,
rendering, web or gameplay change, not a docs one), so `make ship` finds a size
jump before CI does. It measures in its
own gate snapshot, because each gate runs in a separate checkout, and it is
heavy, so its slot and load wait come before its deadline. `make perf-wasm-size`
alone only measures, so `make perf-baseline-propose` still works when the size
grew.

On every pull request, CI posts one informational performance comment and rewrites it in place on later
runs; `make ci-report` charts its numbers over time ([CI report page](ci-report.md)). It starts with the
[game score](scale/game-score.md#in-ci), written by the `game-score` job (`make game-score-ci`): the verdict
("same game", or "different game: N numbers moved, M beyond their usual spread"), the numbers beyond their
spread and the full table folded. The `target-performance` job (`make perf-comment`) writes the rest: the
optimized WASM size as `baseline …, cap …` (the size gate's own comparison threshold applied to
`baselines/perf/wasm.json`) and the pinned kernels' instruction counts as deterministic rows with the gate's
warning, failure or refresh note. Tick and protocol-pressure timings appear only when the PR value falls outside
the band `dev` itself spans across its latest runs whose `target-performance` job passed and which have a
`performance-report` artifact — their `[min, max]` widened by the factor in
`crates/harness/src/perf_comment/noise.json` (25% of the range over up to 5 runs); with fewer than 3 such runs no
timing rows show at all. The search pages through at most 50 recent `dev` push runs of `ci.yml`. Each job writes its
part when it ends and keeps the other's part of the same run, or says why it is missing (a write lost to the other
job's is redone 5 s later). The CI job durations of the run close the performance part. The comment never gates a merge, and it does not measure real frame rate: CI
renders in software and the 1080p check is dedicated-hardware qualification only.

`AOE_MAP_SAMPLES=15 make map-perf` benchmarks a fixed synthetic chunk in release
mode; adding `AOE_MAP_PACKAGE=/path/to/hash.json` selects its prepared center
chunk. Raw samples and provenance go to `reports/perf/map-chunk.json` and `.md`.
Package loading and warmup are excluded; this does not qualify server paging
or dedicated hardware. Without `AOE_MAP_SAMPLES`, the existing five-chunk
fallback sampling remains available.

## Live game measurements

The [owner-save client investigation](performance/owner-save-client.md) records
hardware WebGL2 samples and the HUD and wall-lookup changes.

Use the authenticated [admin endpoints](admin.md) while a game is running.
`GET /admin/perf` computes nearest-rank `p50_us`, `p95_us`, and `max_us` for
`total`, simulation `advance`, scheduler `late`, `planning`, and every named phase
(`other` sums the tick phases without a listed name). `top_phases` lists the five
with highest p95, in microseconds. Nested spans and `fanout_wait` overlap other
phases: do not add all phases together. The window is the most recent sixty
wall-clock seconds, capped at 1,200 completed ticks (one minute at 20 Hz).
`samples` is its actual size; an idle/stopped server's window eventually empties.
`tick_hz` is the configured rate; `tick_rate` measures completion intervals in
the sampled window (zero with fewer than two samples). `missed_ticks` counts
samples whose total or schedule lateness exceeded the tick period;
`missed_total` is the process timing recorder's cumulative missed count. A
new match's first recorded tick discards the previous match's window.

`gameplay_memory`, `terrain_cache` and `snapshot_store` reuse `/health`'s live
structure accounting without initializing the diagnostic world. Retained/cache
bytes describe logical capacities, **not RSS**, allocator slack, stacks or
in-flight allocations. Compare process/container RSS separately. Quantiles and
summaries run on request; the tick records only its existing phase counters
and a timestamp.

In the game, append `?perf=1` to the URL or press **F3** to toggle the overlay;
Ctrl+right-click is a queued movement order.
`window.aoePerformance` exposes `enabled`, `frameMs`, `cpuMs` (`decode`, `upload`,
`draw`, `ui`), `gpuMs`, `gpuStatus`, `frames`, `totalsMs`, and `enable(bool)`.
Each frame publishes the preceding frame interval and CPU sections accumulated
since its start. Decode includes wire conversion and applying received state;
draw includes scene preparation and CPU render submission; UI includes HUD
presentation. Upload measures synchronous GPU buffer/texture API calls and is
subtracted from enclosing CPU sections. Totals help inspect sections that run
less often than frames. Browser clock resolution may round short sections to
zero. Disabling the overlay stops its GPU queries; bounded CPU telemetry
continues with the overlay hidden.

Visible game pages collect one report a minute for `/client/perf`. They retry
temporary failures in order and pause collection if eight reports are queued.
`/admin/perf` lists each seat's latest report for two minutes. See [match
telemetry](admin.md#match-telemetry) for admission and journal details.

`window.aoeTelemetry.latest` gives cadence p50/p99/max and separate histograms
for camera motion and holds. The histograms preserve exact counts over 50 ms
and 100 ms. Beyond the 32,768-frame cadence ring, percentiles use the histogram
(1 ms buckets through 100 ms, 25 ms through 1 second, max for overflow).
Stage and draw counts retain p50/p95/max over 2,048 frames. Units come from the
latest rendered view. Background-tab intervals are excluded. `contour` explains a missing unit silhouette: cumulative `effect_frames`/`plain_frames`
since page load (silhouettes need effects on), the last frame's `eligible_instances`,
`occluder_instances` and `depth_span`, and `context_lost`/`context_restored` (WebGL2).

`stages_ms` measures synchronous JS/WASM/browser API wall time: `update` includes
network application and native frame decode/upload; `interpolation` includes
unit presentation; `culling` includes visible native demand and resource
selection; `terrain` includes cached scene preparation and ground layer emission;
`sprites` includes sprite emission and shared depth sorting; `fog` includes
shading and GPU packet assembly; `ui` covers HUD/navigation presentation.
Strategic terrain, symbols and fog use the same stage markers. Stage spans do
not measure asynchronous fetch time or GPU execution and do not sum to frame
cadence. `draw_calls` counts actual GPU draw API calls, or Canvas drawing calls
for the scene and strategic canvas. Browser clock resolution may round short
spans to zero. These observations alone do not establish complete-view latency.

WebGL2 reports asynchronous GPU elapsed time only when
`EXT_disjoint_timer_query_webgl2` is available, keeping at most one pending
query and rejecting disjoint clocks. Canvas and WebGPU without enabled
`timestamp-query` report `gpuMs: null` with the reason in `gpuStatus`; queue
completion is never presented as GPU elapsed time. CPU submission time is not
GPU time. This instrumentation does not qualify Firefox/Linux/GTX 1660 Ti
performance; test the owner's actual match and hardware before claiming FPS.

The bottom-right **Carry indicators** button beside grid, or **L**, toggles
resource-load badges. The preference is stored per browser as
`aoeworld.carryIndicators`; it still works in memory when storage is denied.
Hotkeys ignore text inputs, editable fields and open dialogs.
