# Match telemetry stays outside Git. Mount just the chosen input as read-only: one match's
# telemetry.jsonl, or a directory of matches (default: every game the owner's build recorded here).
.PHONY: match-telemetry ai-games ai-games-admitted test-ai-games-world
MATCH_TELEMETRY ?= local-assets/map-packages/matches
MATCH_TELEMETRY_INPUT = $(shell realpath -e -- $(call MOUNT_QUOTE,$(MATCH_TELEMETRY)))
match-telemetry:
	$(if $(strip $(MATCH_TELEMETRY_INPUT)),,$(error no match telemetry at $(MATCH_TELEMETRY): play a game with make dev, or set MATCH_TELEMETRY))
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(MATCH_TELEMETRY_INPUT),/match-telemetry,readonly) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --quiet --locked -p aoe-harness -- match-telemetry /match-telemetry

# The game score (docs/scale/game-score.md): real games on a real map, played by the Rust AI in process,
# measured, and replayed at 1 and N workers to check that both play the same game. GAME_SCORE_ARGS passes
# harness flags, e.g. "--scenario late --workers 1,4" or "--package-directory <dir> --map-hash <hash>"; the map
# is in the shared home (aoe-game-score beside aoe-cargo in the common Git directory) unless a flag says otherwise.
.PHONY: game-score game-score-admitted game-score-steps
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
GAME_SCORE_RUN = $(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e $(call MOUNT_QUOTE,CARGO_TARGET_DIR=$(ROOT)/.cache/match-bench/target) $(CALLGRIND_ENV) $(ROOT_MOUNTS) -w $(ROOT) $(ANALYSIS_IMAGE) $(RESOURCE_OBSERVER) $(JOB_CARGO_ENV)
# `make game-score` in the image that has Valgrind, for GAME_SCORE_ARGS with --count-slice (docs/scale/game-score.md).
.PHONY: game-score-counted game-score-counted-admitted
game-score-counted: resource-bootstrap
	@$(RESOURCE_LONG) game-score-counted -- $(MAKE) --no-print-directory game-score-counted-admitted

game-score-counted-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(GAME_SCORE_RUN) cargo run --release --locked -p aoe-harness --jobs 1 -- game-score $(GAME_SCORE_ARGS)

test-ai-games-world: job-bootstrap
	@$(DOCKER_RUN) cargo nextest run --locked -p aoe-harness --build-jobs 1 --run-ignored only --success-output immediate --no-tests fail real_cuts_repeat_across_workers

# Small headless games played by the Rust AI, one result line per game (#2316). AI_GAMES_ARGS passes flags.
ai-games: resource-bootstrap
	@$(RESOURCE_LONG) ai-games -- $(MAKE) --no-print-directory ai-games-admitted

ai-games-admitted: job-bootstrap
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-harness -- ai-games $(AI_GAMES_ARGS)

# The `game-score` job of CI: this commit against its merge base, written into the dev run summary. The
# orchestrator image has `gh` (the reference of `dev`). The release harness is built first, in a
# container that has no token (a build script of the code under test never sees it), and then plays: the second
# container has the token for the orchestrating process, which takes it out of the environment of every child.
# The workflow's variables reach it by name. Both containers build with
# CALLGRIND_ENV, one crate at a time (two release crates together pass the 4 GiB limit): the image has Valgrind, and the counted plays need real client requests (#1109 step 4b).
.PHONY: game-score-ci
game-score-ci: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo build --release --locked -p aoe-harness --jobs 1
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --network host --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(CALLGRIND_ENV) -e GITHUB_TOKEN -e AOE_BASE_SHA -e AOE_MAP_EXACT -e AOE_COUNT_STAGES -e GITHUB_EVENT_NAME -e GITHUB_REF_NAME -e GITHUB_REPOSITORY -e GITHUB_RUN_ID -e GITHUB_JOB -e GITHUB_OUTPUT $(GITHUB_OUTPUT_MOUNT) -e GITHUB_STEP_SUMMARY $(GITHUB_SUMMARY_MOUNT) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) target/release/aoe-harness game-score-ci $(GAME_SCORE_CI_ARGS)

# Only read local stage outcomes. No network token is needed.
.PHONY: game-score-join
game-score-join: orchestrator-tools job-bootstrap
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) $(JOB_PROGRAM) game-score-join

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
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --cap-add PERFMON --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) cargo test --jobs 1 --locked -p aoe-server hardware_counter_is_user_only_thread_local_and_fully_scheduled -- --ignored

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

# A mind is somebody else's code: the build may use the network. The play has none, and may
# write nothing but its results.
CAPTAINS_OUT = $(foreach dir,captains captains-ledger,$(call BIND_MOUNT,$(ROOT)/.cache/$(dir),$(ROOT)/.cache/$(dir)))
CAPTAINS_MOUNTS = $(call BIND_MOUNT,$(ROOT),$(ROOT),readonly) $(CAPTAINS_OUT)
CAPTAINS_PLAY = mkdir -p .cache/captains .cache/captains-ledger && $(subst docker run,docker run --network none,$(subst $(ROOT_MOUNTS),$(CAPTAINS_MOUNTS),$(GAME_SCORE_RUN))) .cache/match-bench/target/release/aoe-contest
.PHONY: captains-bench captains-bench-admitted
captains-bench: resource-bootstrap
	@$(RESOURCE_LONG) captains-bench -- $(MAKE) --no-print-directory captains-bench-admitted

captains-bench-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(GAME_SCORE_RUN) cargo build --release --locked -j 1 -p aoe-contest
	@$(CAPTAINS_PLAY) $(CAPTAINS_ARGS)

# Line directives name whose instructions they are, in far less memory than line tables:
# with those the simulation does not compile within 4 GiB.
.PHONY: captains-cost captains-cost-admitted
captains-cost: resource-bootstrap
	@$(RESOURCE_LONG) captains-cost -- $(MAKE) --no-print-directory captains-cost-admitted

captains-cost-admitted: job-bootstrap
	@$(MAKE) --no-print-directory analysis-tools
	@$(GAME_SCORE_RUN) env CARGO_PROFILE_RELEASE_DEBUG=line-directives-only cargo build --release --locked -j 1 -p aoe-contest
	@$(CAPTAINS_PLAY) --cost $(CAPTAINS_ARGS)
