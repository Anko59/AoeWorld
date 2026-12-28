# Match telemetry stays outside Git. Mount just the chosen input as read-only: one match's
# telemetry.jsonl, or a directory of matches (default: every game the owner's build recorded here).
.PHONY: match-telemetry ai-games ai-games-admitted test-ai-games-world test-ai-games-saves
MATCH_TELEMETRY ?= local-assets/map-packages/matches
MATCH_TELEMETRY_INPUT = $(shell realpath -e -- $(call MOUNT_QUOTE,$(MATCH_TELEMETRY)))
match-telemetry:
	$(if $(strip $(MATCH_TELEMETRY_INPUT)),,$(error no match telemetry at $(MATCH_TELEMETRY): play a game with make dev, or set MATCH_TELEMETRY))
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(MATCH_TELEMETRY_INPUT),/match-telemetry,readonly) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --quiet --locked -p aoe-harness -- match-telemetry /match-telemetry

# Same army builder as perf-groups; instrument movement at tick 201, then whole ticks per stage
# (instructions and cache-simulation LL misses, reports/perf/group-stages.json).
.PHONY: perf-groups-instructions perf-groups-instructions-steps
perf-groups-instructions: resource-bootstrap
	@$(RESOURCE_LONG) perf-groups-instructions -- $(MAKE) --no-print-directory perf-groups-instructions-admitted

.PHONY: perf-groups-instructions-admitted
perf-groups-instructions-admitted: job-bootstrap
	@$(MAKE) --no-print-directory perf-groups-instructions-steps

perf-groups-instructions-steps:
	@$(MAKE) --no-print-directory analysis-tools
	@mkdir -p reports/perf
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) -e CARGO_PROFILE_BENCH_DEBUG=1 $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) cargo bench --locked -p aoe-simulation --features callgrind --bench group_instructions -- --output-format=json --save-summary=json > reports/perf/group-instructions.ndjson
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- perf-stage-counters

GROUP_CALLGRIND ?= target/gungraun/aoe-simulation/group_instructions/simulation/movement/callgrind.movement.out
GROUP_CALLGRIND_REPORT ?= reports/perf/group-callgrind-inclusive.txt
GROUP_CALLGRIND_INCLUSIVE ?= yes
.PHONY: perf-groups-annotate
perf-groups-annotate:
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) callgrind_annotate --show=Ir --inclusive=$(GROUP_CALLGRIND_INCLUSIVE) --threshold=100 --auto=no $(GROUP_CALLGRIND) > $(GROUP_CALLGRIND_REPORT)

# Keep the matched timing and instruction measurements in one admitted slot.
.PHONY: perf-groups-profile perf-groups-profile-steps
perf-groups-profile: resource-bootstrap
	@$(RESOURCE_LONG) perf-groups-profile -- $(MAKE) --no-print-directory perf-groups-profile-admitted

.PHONY: perf-groups-profile-admitted
perf-groups-profile-admitted: job-bootstrap
	@$(MAKE) --no-print-directory perf-groups-profile-steps

perf-groups-profile-steps:
	@$(MAKE) --no-print-directory analysis-tools
	@make --no-print-directory perf-groups-steps
	@make --no-print-directory perf-groups-instructions-steps

# Private economy reports at the 1,000-player target; counts exclude fixture setup.
.PHONY: perf-census-instructions perf-census-instructions-admitted perf-census-instructions-steps
perf-census-instructions: resource-bootstrap
	@$(RESOURCE_LONG) perf-census-instructions -- $(MAKE) --no-print-directory perf-census-instructions-admitted

perf-census-instructions-admitted: job-bootstrap
	@$(MAKE) --no-print-directory perf-census-instructions-steps

perf-census-instructions-steps:
	@$(MAKE) --no-print-directory analysis-tools
	@mkdir -p reports/perf
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) -e CARGO_PROFILE_BENCH_DEBUG=1 $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) cargo bench --locked -p aoe-server --features bench-fixtures --bench census_instructions -- --output-format=json --save-summary=json > reports/perf/census-instructions.ndjson

# Closed-loop in-process late-game match with Rust bots (movement rework phase 0, rung 0):
# ticks/s and phases per scale and worker count, hashes compared across workers.
# MATCH_BENCH_ARGS passes harness flags, e.g. "--seats 1000 --ticks 2000" or "--scale 1,5,10 --callgrind".
.PHONY: match-bench match-bench-admitted match-bench-steps
match-bench: resource-bootstrap
	@$(RESOURCE_LONG) match-bench -- $(MAKE) --no-print-directory match-bench-admitted

match-bench-admitted: job-bootstrap
	@$(MAKE) --no-print-directory match-bench-steps

# Its own target: valgrind-requests builds stubs where Valgrind headers are
# missing, and a release build from the ordinary image would be reused here.
match-bench-steps:
	@$(MAKE) --no-print-directory analysis-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e $(call MOUNT_QUOTE,CARGO_TARGET_DIR=$(ROOT)/.cache/match-bench/target) $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) cargo run --release --locked -p aoe-harness -- match-bench $(MATCH_BENCH_ARGS)

# The game score (docs/scale/game-score.md): real games on a real map, played by the Rust AI in process,
# measured, and replayed at 1 and N workers to check that both play the same game. GAME_SCORE_ARGS passes
# harness flags, e.g. "--scenario late --workers 1,4" or "--package-directory <dir> --map-hash <hash>"; the map
# is in the shared home (aoe-game-score beside aoe-cargo in the common Git directory) unless a flag says otherwise.
.PHONY: game-score game-score-admitted game-score-steps game-score-pr game-score-pr-admitted game-score-pr-steps
game-score: resource-bootstrap
	@$(RESOURCE_LONG) game-score -- $(MAKE) --no-print-directory game-score-admitted

game-score-admitted: job-bootstrap
	@$(MAKE) --no-print-directory game-score-steps

game-score-steps:
	@$(DOCKER_RUN) cargo run --release --locked -p aoe-harness -- game-score $(GAME_SCORE_ARGS)

# What simplified play costs (docs/scale/fidelity.md): moments of real games watched and unwatched. FIDELITY_ARGS passes
# flags, e.g. "--save world.save --scenario f1". PERFMON lets each run count its own instructions.
.PHONY: fidelity fidelity-admitted
fidelity: resource-bootstrap
	@$(RESOURCE_LONG) fidelity -- $(MAKE) --no-print-directory fidelity-admitted

fidelity-admitted: job-bootstrap
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --cap-add PERFMON --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e AOE_GEODATA_CACHE $(ROOT_MOUNTS) $(GEODATA_MOUNTS) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) cargo run --release --locked -j 1 -p aoe-harness --features save-upgrade -- fidelity $(FIDELITY_ARGS)

# Reuse the isolated analysis build with real Valgrind client requests.
AI_COST_RUN = $(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e $(call MOUNT_QUOTE,CARGO_TARGET_DIR=$(ROOT)/.cache/match-bench/target) $(CALLGRIND_ENV) $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) $(JOB_CARGO_ENV)
.PHONY: ai-cost ai-cost-test ai-cost-admitted ai-cost-test-admitted
ai-cost: resource-bootstrap
	@$(RESOURCE_LONG) ai-cost -- $(MAKE) --no-print-directory ai-cost-admitted

ai-cost-test: resource-bootstrap
	@$(RESOURCE_LONG) ai-cost-test -- $(MAKE) --no-print-directory ai-cost-test-admitted

ai-cost-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(AI_COST_RUN) cargo run --release --locked -p aoe-harness -- ai-games --cost $(or $(AI_CANDIDATE),default) $(AI_GAMES_ARGS)

ai-cost-test-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(AI_COST_RUN) cargo test --jobs 1 --config profile.release.package.aoe-harness.opt-level=0 --release --locked -p aoe-harness --bin aoe-harness ai_games::cost::tests::private_work -- --ignored --nocapture

# `make game-score` in the image that has Valgrind, for GAME_SCORE_ARGS with --count-slice (docs/scale/game-score.md).
.PHONY: game-score-counted game-score-counted-admitted
game-score-counted: resource-bootstrap
	@$(RESOURCE_LONG) game-score-counted -- $(MAKE) --no-print-directory game-score-counted-admitted

game-score-counted-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(AI_COST_RUN) cargo run --release --locked -p aoe-harness -- game-score $(GAME_SCORE_ARGS)

# What one game of each start costs (#2408): wall, peak memory, Callgrind multiplier, games in parallel.
# One 11g container (the long-job cap is 4g): the late stage alone needs more. Inputs: AI_BUDGETS_ARGS,
# e.g. "--budget-world <hash>.json --budget-stage late.json --packages <late map directory>" (docs/ai-sdk.md).
AI_BUDGETS_RUN = $(subst $(RESOURCE_CAP),--memory=11g --memory-swap=11g --cpu-shares=1024,$(AI_COST_RUN))
.PHONY: ai-budgets ai-budgets-admitted
ai-budgets: resource-bootstrap
	@$(RESOURCE_LONG) ai-budgets -- $(MAKE) --no-print-directory ai-budgets-admitted

ai-budgets-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(AI_BUDGETS_RUN) cargo run --release --locked -p aoe-harness -- ai-games --budgets $(AI_BUDGETS_ARGS)

test-ai-games-world: job-bootstrap
	@$(DOCKER_RUN) cargo nextest run --locked -p aoe-harness --build-jobs 1 --run-ignored only --success-output immediate --no-tests fail real_cuts_repeat_across_workers

# A real save whole and cut to each challenge, twice each (AOE_AI_GAMES_SAVE names the save, #2379).
test-ai-games-saves: job-bootstrap
	@$(DOCKER_RUN) env $(call MOUNT_QUOTE,AOE_AI_GAMES_SAVE=$(AOE_AI_GAMES_SAVE)) cargo nextest run --locked -p aoe-harness --build-jobs 1 --run-ignored only --success-output immediate --no-tests fail real_saved_starts_repeat

# Small headless games played by the Rust AI, one result line per game (#2316). AI_GAMES_ARGS passes flags.
ai-games: resource-bootstrap
	@$(RESOURCE_LONG) ai-games -- $(MAKE) --no-print-directory ai-games-admitted

ai-games-admitted: job-bootstrap
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-harness -- ai-games $(AI_GAMES_ARGS)

# The game score of this branch against its merge base, by hand (CI runs `game-score-ci`): the debug harness
# decides, then release-builds this checkout (and, on a cache miss, the merge base in the shared home) and
# plays. GAME_SCORE_PR_ARGS passes harness flags, e.g. "--description <file>".
game-score-pr: resource-bootstrap
	@$(RESOURCE_LONG) game-score-pr -- $(MAKE) --no-print-directory game-score-pr-admitted

game-score-pr-admitted: job-bootstrap
	@$(MAKE) --no-print-directory game-score-pr-steps

game-score-pr-steps:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- game-score-pr $(GAME_SCORE_PR_ARGS)

# The `game-score` job of CI: this commit against its merge base, written into the performance comment. The
# orchestrator image has `gh` (the reference of `dev`, the comment). The release harness is built first, in a
# container that has no token (a build script of the code under test never sees it), and then plays: the second
# container has the token for the orchestrating process, which takes it out of the environment of every child.
# The workflow's variables reach it by name, as for `perf-comment` and `ci-select`. Both containers build with
# CALLGRIND_ENV: the image has Valgrind, and the counted plays need real client requests (#1109 step 4b).
.PHONY: game-score-ci
game-score-ci: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo build --release --locked -p aoe-harness
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --network host --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) -e GITHUB_TOKEN -e AOE_PR_NUMBER -e AOE_BASE_SHA -e AOE_MAP_EXACT -e AOE_COUNT_STAGES -e GITHUB_EVENT_NAME -e GITHUB_REF_NAME -e GITHUB_REPOSITORY -e GITHUB_RUN_ID -e GITHUB_JOB -e PERF_COMMENT_PRINT -e AOE_COMMENT_SETTLE_MS -e GITHUB_OUTPUT $(GITHUB_OUTPUT_MOUNT) -e GITHUB_STEP_SUMMARY $(GITHUB_SUMMARY_MOUNT) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) target/release/aoe-harness game-score-ci $(GAME_SCORE_CI_ARGS)

# The `game-score` job of CI after its `game-stage` jobs (#1109 step 6): joins their sections into the game
# section of the performance comment. Built without the token first, as above; it plays nothing.
.PHONY: game-score-join
game-score-join: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo build --locked -p aoe-harness
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --network host --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e GITHUB_TOKEN -e AOE_PR_NUMBER -e GITHUB_EVENT_NAME -e GITHUB_REF_NAME -e GITHUB_REPOSITORY -e GITHUB_RUN_ID -e GITHUB_JOB -e PERF_COMMENT_PRINT -e AOE_COMMENT_SETTLE_MS $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) target/debug/aoe-harness game-score-join

# How much each judged number moves across seeds on the same code: the reports of `make game-score` at
# seeds 1 to 8 (docs/scale/game-score.md) become scenarios/spread.json, which the verdict reads.
# GAME_SCORE_SPREAD_ARGS: "--reports <directory of seed-<n>.json> --commit <sha> --date <YYYY-MM-DD>".
.PHONY: game-score-spread
game-score-spread:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- game-score-spread $(GAME_SCORE_SPREAD_ARGS)

# Movement apply census: the ignored 100-seat profiling test, under the long-job lock.
.PHONY: movement-apply-census movement-apply-census-admitted movement-apply-census-steps
movement-apply-census: resource-bootstrap
	@$(RESOURCE_LONG) movement-apply-census -- $(MAKE) --no-print-directory movement-apply-census-admitted

movement-apply-census-admitted: job-bootstrap
	@$(MAKE) --no-print-directory movement-apply-census-steps

movement-apply-census-steps:
	@$(DOCKER_RUN) cargo test --jobs 1 --locked -p aoe-harness late_game_apply_census -- --ignored

# Replays local saved-game commands; all work runs in the pinned tool container.
.PHONY: client-frame-bench client-frame-bench-build client-frame-bench-steps
client-frame-bench: resource-bootstrap
	@$(RESOURCE_LONG) client-frame-bench -- $(MAKE) --no-print-directory client-frame-bench-steps

# Private WASM output does not replace the ordinary gameplay artifact.
# Build the release server serially. Concurrent optimized crates exhausted the 4 GiB runner container.
client-frame-bench-build: job-bootstrap
	@$(MAKE) --no-print-directory browser-deps
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets browser-shaders
	@$(DOCKER_RUN) cargo build --locked --profile wasm-release --target wasm32-unknown-unknown -p aoe-client --lib --features frame-bench
	@$(DOCKER_RUN) wasm-bindgen --target web --out-dir .cache/client-frame-bench/pkg --out-name aoe_client target/wasm32-unknown-unknown/wasm-release/aoe_client.wasm
	@$(DOCKER_RUN) cargo build --locked --release --jobs 1 -p aoe-server

# Build only the instrumented historical client, with a private Cargo target.
.PHONY: client-frame-bench-client-build
client-frame-bench-client-build:
	@$(DOCKER_RUN) cargo build --manifest-path '$(CLIENT_FRAME_SOURCE)/Cargo.toml' --locked --profile wasm-release --target wasm32-unknown-unknown -p aoe-client --lib --features frame-bench --target-dir '$(CLIENT_FRAME_SOURCE)/target'
	@$(DOCKER_RUN) wasm-bindgen --target web --out-dir '$(CLIENT_FRAME_SOURCE)/.cache/client-frame-bench/pkg' --out-name aoe_client '$(CLIENT_FRAME_SOURCE)/target/wasm32-unknown-unknown/wasm-release/aoe_client.wasm'

client-frame-bench-steps: client-frame-bench-build
	@'$(JOB_BINARY)' client-frame-bench $(CLIENT_FRAME_BENCH_ARGS)

.PHONY: client-frame-bench-browser-test
client-frame-bench-browser-test: browser-deps
	@$(BROWSER_RUN) node --test bench/counters_tests.mjs bench/stutter_tests.mjs

.PHONY: client-frame-bench-format
client-frame-bench-format: browser-deps
	@$(BROWSER_RUN) npx prettier --write bench

.PHONY: client-frame-bench-check
client-frame-bench-check: job-bootstrap
	@$(DOCKER_RUN) cargo check --locked --target wasm32-unknown-unknown -p aoe-client --lib --features frame-bench

.PHONY: client-frame-bench-compile-load
CLIENT_FRAME_LOAD_TARGET ?= $(ROOT)/.cache/client-frame-bench/load-target
client-frame-bench-compile-load:
	@$(DOCKER_RUN) env $(call MOUNT_QUOTE,CARGO_TARGET_DIR=$(CLIENT_FRAME_LOAD_TARGET)) $(call MOUNT_QUOTE,RUSTFLAGS=$(CLIENT_FRAME_LOAD_RUSTFLAGS)) CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --locked --release -p aoe-server -p aoe-harness

.PHONY: save-replay save-replay-admitted save-replay-steps
save-replay: resource-bootstrap
	@$(RESOURCE_LONG) save-replay -- $(MAKE) --no-print-directory save-replay-admitted
save-replay-admitted: job-bootstrap
	@$(MAKE) --no-print-directory save-replay-steps
save-replay-steps:
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --cap-add PERFMON --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e $(call MOUNT_QUOTE,CARGO_TARGET_DIR=$(ROOT)/.cache/save-replay/target) -e CARGO_PROFILE_RELEASE_LTO=fat -e CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 $(ROOT_MOUNTS) $(if $(AOE_MEASURE_INPUTS),$(call BIND_MOUNT,$(AOE_MEASURE_INPUTS),$(AOE_MEASURE_INPUTS),readonly)) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) cargo run --release --locked -p aoe-harness -- save-replay $(AOE_SAVE_REPLAY_ARGS)

# The save replay at the merge base and the head, posted on issue ISSUE (docs/scale/measure.md).
.PHONY: measure
measure:
	@MEASURE_ISSUE=$(ISSUE) .agents/hooks/harness.sh exec measure

# Explicit PMU access check; ordinary unit tests do not require host counters.
.PHONY: save-replay-counter-check
save-replay-counter-check:
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --cap-add PERFMON --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) cargo test --locked -p aoe-server hardware_counter_is_user_only_thread_local_and_fully_scheduled -- --ignored

# Integer simulation metrics, without browser, PMU access or wall-clock scores.
.PHONY: quality-metrics quality-metrics-steps quality-video
quality-metrics: resource-bootstrap
	@$(RESOURCE_LONG) quality-metrics -- $(MAKE) --no-print-directory quality-metrics-steps
quality-metrics-steps:
	@$(DOCKER_RUN) cargo run --locked --profile test -p aoe-harness -- quality-metrics $(QUALITY_METRICS_ARGS)

# Diagnostic frames and recordings remain outside Git.
QUALITY_VIDEO_FILTER ?= null
quality-video: ship-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) $(ROOT_MOUNTS) -w $(ROOT) $(SHIP_TOOLS_IMAGE) ffmpeg -y -framerate 12 -pattern_type glob -i '.cache/quality-video/*/frame-*.png' -vf $(call MOUNT_QUOTE,$(QUALITY_VIDEO_FILTER)) -c:v libvpx-vp9 -threads 2 -pix_fmt yuv420p .cache/quality-video.webm

# Long natural Rust AI matches, one at a time on a stored map package.
.PHONY: balance-match balance-match-admitted balance-match-steps
balance-match: resource-bootstrap
	@$(RESOURCE_LONG) balance-match -- $(MAKE) --no-print-directory balance-match-admitted

balance-match-admitted: job-bootstrap
	@$(MAKE) --no-print-directory balance-match-steps

balance-match-steps:
	@$(DOCKER_RUN) nice -n 10 cargo run --release --locked -p aoe-harness -- balance-match $(BALANCE_MATCH_ARGS)

.PHONY: waste-bench
waste-bench: resource-bootstrap
	@$(RESOURCE_LONG) waste-bench -- $(MAKE) --no-print-directory analysis-tools
	@$(RESOURCE_LONG) waste-bench -- $(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) -e CARGO_PROFILE_BENCH_DEBUG=1 $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) cargo bench --locked -p aoe-simulation --features callgrind --jobs 1 --bench waste -- --output-format=json --save-summary=json


.PHONY: conquest-bench
conquest-bench:
	@$(DOCKER_RUN) cargo bench --locked --jobs 2 -p aoe-simulation --bench conquest

# Build each revision first. The comparison itself runs just the two binaries.
.PHONY: thread-stage-build thread-stage
thread-stage-build: resource-bootstrap
	@$(DOCKER_RUN) cargo build --release --locked --jobs 1 -p aoe-server --example thread_stage

THREAD_STAGE_TICKS ?= 160
thread-stage: resource-bootstrap
	@$(subst --init,--init --cap-add PERFMON,$(DOCKER_RUN)) timeout 890 target/release/examples/thread_stage $(call MOUNT_QUOTE,$(THREAD_STAGE_TICKS))

.PHONY: ai-pool
ai-pool:
	@$(MAKE) --no-print-directory ai-games AI_GAMES_ARGS=--build-pool
