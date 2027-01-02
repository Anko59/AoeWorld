geodata-bootstrap:
	@$(GEODATA_RUN) cargo run --locked -p aoe-geodata --bin aoe-map-worker -- bootstrap

.PHONY: geodata-cities
geodata-cities:
	@$(GEODATA_RUN) cargo run --locked -p aoe-geodata --bin aoe-map-worker -- cities

geodata-verify:
	@$(GEODATA_RUN) cargo run --locked -p aoe-geodata --bin aoe-map-worker -- verify

map-estimate:
	@$(GEODATA_RUN) cargo run --locked -p aoe-geodata --bin aoe-map-worker -- map-estimate

.PHONY: geodata-test

# Resolve the ignored link on the host so local fixtures are visible in Docker.
FIXTURES_REPLAY := $(realpath $(ROOT)/.cache/dev-replay)
.PHONY: fixtures-loader check-fixtures check-fixtures-report
# Resolve the same program, including a cold Cargo fallback, without reading any save.
fixtures-loader: $(LIGHT_PREREQ)
	@export AOE_JUDGE_GAME=1; $(LIGHT_GATE) check-fixtures --help >/dev/null

# check-fixtures fails on a fixture that does not load; the ship's report form only warns.
# The loaders are the game's, so an older judge with the same rules does not do (AOE_JUDGE_GAME).
check-fixtures check-fixtures-report: $(LIGHT_PREREQ)
	@export AOE_JUDGE_GAME=1; $(LIGHT_FIND) $(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) $(if $(FIXTURES_REPLAY),$(call BIND_MOUNT,$(FIXTURES_REPLAY),$(FIXTURES_REPLAY))) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) $(LIGHT_PROGRAM) check-fixtures $(if $(filter check-fixtures-report,$@),--report)

map-generate: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-generate -- make --no-print-directory map-generate-steps

map-generate-steps:
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-geodata --bin aoe-map-worker -- map-generate

map-generate-detailed: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-generate-detailed -- make --no-print-directory map-generate-detailed-steps

map-generate-detailed-steps:
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-geodata --bin aoe-map-worker -- map-generate-detailed

map-verify: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-verify -- make --no-print-directory map-verify-steps

map-verify-steps:
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-geodata --bin aoe-map-worker -- map-verify

map-perf: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-perf -- make --no-print-directory map-perf-steps

map-perf-steps:
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-geodata --bin aoe-map-worker -- map-perf

map-source-qualify: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-source-qualify -- make --no-print-directory map-source-qualify-steps

map-source-qualify-steps:
	@$(SOURCE_QUAL_RUN) cargo run --release --locked -p aoe-harness -- source-qualify --package-directory '$(AOE_SOURCE_QUAL_PACKAGE_DIRECTORY)' --content-hash '$(AOE_SOURCE_QUAL_CONTENT_HASH)' $(SOURCE_QUAL_GEOGRAPHIC_ARGS) $(SOURCE_QUAL_SCALE_ARGS)

map-source-scale-qualify: orchestrator-tools job-bootstrap
	@$(JOB_RUN) map-source-scale-qualify -- make --no-print-directory map-source-scale-qualify-steps

map-source-scale-qualify-steps:
	@$(SOURCE_QUAL_RUN) cargo run --release --locked -p aoe-harness -- source-qualify --scale-only --package-directory '$(AOE_SOURCE_QUAL_PACKAGE_DIRECTORY)' --content-hash '$(AOE_SOURCE_QUAL_CONTENT_HASH)' $(SOURCE_QUAL_SCALE_ARGS)

# The owner's pinned map (qa/anatolia-map.json): reuse the package, or fetch sources and generate it.
# GAME_MAP_ARGS: --no-fetch (never download), --soft (report "map unavailable" with exit 0).
game-map: orchestrator-tools job-bootstrap
	@$(JOB_RUN) game-map -- make --no-print-directory game-map-steps

game-map-steps:
	@$(DOCKER_RUN) cargo build --locked --release -p aoe-geodata --bin aoe-map-worker
	@$(GEODATA_RUN) cargo run --locked -p aoe-harness -- game-map $(GAME_MAP_ARGS)

# The benchmark's places (gates/benchmark/locations.json): make each map as game-map does, check
# its start, write gates/benchmark/pool.json. Heavy: run it through the memory broker.
# BENCHMARK_POOL_ARGS: --place <id> (repeatable) to make only some.
benchmark-pool: orchestrator-tools job-bootstrap
	@$(JOB_RUN) benchmark-pool -- make --no-print-directory benchmark-pool-steps

benchmark-pool-steps:
	@$(DOCKER_RUN) cargo build --locked --release -p aoe-geodata --bin aoe-map-worker
	@$(GEODATA_RUN) cargo run --release --locked -p aoe-harness -- benchmark-pool $(BENCHMARK_POOL_ARGS)

# The nightly benchmark game (gates/benchmark/stages.json): plays the place of the day and writes its
# stage lists into .cache/benchmark/stages. BENCHMARK_STAGES_ARGS: --place <id>, --from <checkpoint>,
# --budget-minutes <n>. Heavy: run it through the memory broker.
benchmark-stages: job-bootstrap
	@$(subst $(TOOL_IMAGE),-e AOE_CIVILISATIONS $(TOOL_IMAGE),$(GEODATA_RUN)) cargo run --release --locked -p aoe-harness --jobs 1 -- benchmark-stages $(BENCHMARK_STAGES_ARGS)

# Only the repository harness sees the build network. Compile the public programs
# offline and play in the isolated container, with no credential environment.
.PHONY: benchmark-tournament
benchmark-tournament: job-bootstrap
	@$(DOCKER_RUN) cargo build --release --locked -p aoe-harness --jobs 1
	@$(RESOURCE_RUN) docker run --network none $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT) $(TOOL_IMAGE) $(RESOURCE_OBSERVER) target/release/aoe-harness benchmark-stages $(BENCHMARK_STAGES_ARGS)

# A save of a real game as a stage list (docs/scale/benchmark-stages.md). BENCHMARK_STAGE_FROM_SAVE_ARGS:
# --save <dir>/<id>.save --package-directory <dir> --stage early|middle|late --place <name> [--out <dir>].
.PHONY: benchmark-stage-from-save
benchmark-stage-from-save: job-bootstrap
	@$(DOCKER_RUN) cargo run --release --locked -p aoe-harness -- benchmark-stage-from-save $(BENCHMARK_STAGE_FROM_SAVE_ARGS)

# How far each stage row moves by chance (docs/scale/benchmark-stages.md): every stored list at several seeds,
# written beside the lists as spread.json. BENCHMARK_SPREAD_ARGS: [--stages early,middle,late] [--seeds 6]
# [--stage-directory <dir>] [--package-directory <dir>].
.PHONY: benchmark-spread
benchmark-spread: job-bootstrap
	@$(DOCKER_RUN) cargo run --release --locked -p aoe-harness --jobs 1 -- benchmark-spread $(BENCHMARK_SPREAD_ARGS)

# The nightly workflow's steps around benchmark-stages (.github/workflows/benchmark-nightly.yml): the plan of
# the night, the map of the place from the private draft release (needs GH_TOKEN), the morning summary.
benchmark-nightly-plan: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e GITHUB_OUTPUT $(GITHUB_OUTPUT_MOUNT) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- benchmark-nightly-plan

benchmark-nightly-fetch: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e GH_TOKEN -e GITHUB_REPOSITORY $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- benchmark-nightly-fetch $(BENCHMARK_NIGHTLY_FETCH_ARGS)

benchmark-nightly-summary: orchestrator-tools
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) -e GITHUB_STEP_SUMMARY $(GITHUB_SUMMARY_MOUNT) $(ROOT_MOUNTS) -w $(ROOT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- benchmark-nightly-summary

# Freeze or fetch a private frozen late game, replay it, then report the scheduled result.
# The replay compiles one crate at a time: with line tables, the simulation and the server side by side
# passed the 4 GB of a container (run 52052694723).
.PHONY: benchmark-reference-data benchmark-reference benchmark-reference-post
BENCHMARK_REFERENCE_RUN = $(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) $(ROOT_MOUNTS) -w $(ROOT)

benchmark-reference-data: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) -e GH_TOKEN -e GITHUB_REPOSITORY $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- benchmark-reference-data $(BENCHMARK_REFERENCE_DATA_ARGS)

benchmark-reference: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) $(CALLGRIND_ENV) -e CARGO_BUILD_JOBS=1 -e GITHUB_STEP_SUMMARY $(GITHUB_SUMMARY_MOUNT) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --release --locked -p aoe-harness -- benchmark-reference $(BENCHMARK_REFERENCE_ARGS)

benchmark-reference-post: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) -e GH_TOKEN -e GITHUB_REPOSITORY -e GITHUB_RUN_ID $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- benchmark-reference-post

# The film of the nightly game from the notes it left (docs/scale/nightly-film.md): film.mp4, still.jpg and
# film.json in NIGHT_FILM_OUT. It holds no original art and needs no key. The rate keeps the film under the
# 12 MB the site takes (crates/harness/src/site/night.rs).
.PHONY: nightly-film
NIGHT_NOTES ?= $(ROOT)/.cache/benchmark/stages/notes.jsonl
NIGHT_FILM_OUT ?= $(ROOT)/.cache/nightly-film
nightly-film: browser-deps ship-tools
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)
	@$(BROWSER_RUN) node night/film.mjs $(call MOUNT_QUOTE,$(abspath $(NIGHT_NOTES))) $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) $(ROOT_MOUNTS) -w $(ROOT) $(SHIP_TOOLS_IMAGE) ffmpeg -v error -y -framerate 25 -i $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures/%05d.jpg) -c:v libx264 -vf scale=1280:720 -preset medium -crf 23 -maxrate 1000k -bufsize 2000k -pix_fmt yuv420p -metadata 'comment=Place names by GeoNames (https://www.geonames.org/), CC BY 4.0 https://creativecommons.org/licenses/by/4.0/' -movflags +faststart $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/film.mp4)
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)

# The original art for the close-ups of the nightly film, with the owner's key in NIGHT_ART_TOKEN (night-art.yml).
# night-catalogue downloads only the civilisation catalogue, to NIGHT_CATALOGUE (inside the
# checkout), and keeps it only with the hash in gates/benchmark/civilisations.blake3.
.PHONY: night-art night-art-build night-catalogue
NIGHT_CATALOGUE ?= $(ROOT)/local-assets/civilisations.json
night-catalogue: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) -e NIGHT_ART_TOKEN $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness --features save-upgrade -- night-art --catalogue-only --catalogue $(call MOUNT_QUOTE,$(abspath $(NIGHT_CATALOGUE)))
night-art-build: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo build --locked -p aoe-harness --features save-upgrade
night-art: orchestrator-tools
	@$(BENCHMARK_REFERENCE_RUN) -e NIGHT_ART_TOKEN $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness --features save-upgrade -- night-art

# The film of the game itself (docs/scale/nightly-film.md): every kept moment of the night (`--moments` of
# benchmark-stages) is shown by a server of its own to the real client, with the art `night-art` downloaded, or
# with made-up art when there is none and NIGHT_NEEDS_ART is not set. The pictures stay in NIGHT_FILM_OUT and are removed; only the film holds
# them. Everything is built before the key is there. A server and a browser share one container, so the filming
# gets a hosted runner's larger share.
.PHONY: night-game-film night-game-film-build night-disk
NIGHT_STAGES ?= $(ROOT)/.cache/benchmark/stages
NIGHT_MAPS ?= $(ROOT)/.cache/benchmark/map
night-game-film-build: build-wasm night-art-build browser-deps ship-tools
	@$(DOCKER_RUN) cargo build --locked --release -p aoe-server
# The packed art and the unpacked one need 12 GB beside each other: a runner's own tools make room for them.
night-disk:
	@if [ "$(GITHUB_ACTIONS)" = true ]; then sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc /opt/hostedtoolcache/CodeQL; fi
	@df -h --output=avail "$(ROOT)"
	@[ "$$(df --output=avail -B1G "$(ROOT)" | tail -1)" -ge 14 ] || { echo 'night-disk: 14 GB are needed for the art and the film'; exit 1; }
night-game-film: browser-deps ship-tools orchestrator-tools
	@if ls local-assets/night/part-* >/dev/null 2>&1; then cat local-assets/night/part-* | zstd -dcq 2>/dev/null | tar -xf - --exclude=local-assets/map-packages --exclude=local-assets/civilisations.json local-assets 2>/dev/null || { echo 'night-game-film: the art could not be unpacked'; exit 1; }; rm -rf local-assets/night; fi
	@if [ -n "$(NIGHT_NEEDS_ART)" ]; then test -n "$$(find local-assets/packs -type f -size +0c -print -quit 2>/dev/null)" || { echo 'night-game-film: missing art'; exit 1; }; echo 'night-game-film: art present'; fi
	@$(BENCHMARK_REFERENCE_RUN) -e AOE_CIVILISATIONS $(ORCH_IMAGE) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness --features save-upgrade -- night-moments --directory $(call MOUNT_QUOTE,$(abspath $(NIGHT_STAGES))) --packages $(call MOUNT_QUOTE,$(abspath $(NIGHT_MAPS)))
	@$(subst $(RESOURCE_CAP),$(HOSTED_CAP) -e AOE_CIVILISATIONS,$(BROWSER_RUN)) node night/game/shoot.mjs $(call MOUNT_QUOTE,$(abspath $(NIGHT_STAGES))) $(call MOUNT_QUOTE,$(abspath $(NIGHT_MAPS))) $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/shots) $(NIGHT_FILM_BEGAN) || [ -s $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/shots/film.json) ]
	@$(MAKE) --no-print-directory nightly-film NIGHT_NOTES=$(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/shots)
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/shots)

# Three pictures of each scene of the Captains' and the Generals' tournament, drawn by the real client
# (docs/scale/captains.md), into CONTEST_PICTURES. Scenes that are as they were keep the pictures they have.
# On GitHub, whose log is public, the reasons and the notes on the art's rules are dropped.
# CONTEST_KINDS names a few scenes; all without it. The art must be there already, as for the film.
.PHONY: contest-pictures contest-pictures-build
CONTEST_MOMENTS ?= $(ROOT)/.cache/contest-moments
CONTEST_PICTURES ?= $(ROOT)/.cache/contest-pictures
CONTEST_MINUTES ?= 90
contest-pictures-build: build-wasm browser-deps
	@$(DOCKER_RUN) cargo build --locked --release -p aoe-server -p aoe-contest
contest-pictures: browser-deps
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(CONTEST_MOMENTS)))
	@$(DOCKER_RUN) target/release/aoe-contest --pictures $(call MOUNT_QUOTE,$(abspath $(CONTEST_MOMENTS))/moments) $(if $(wildcard $(CONTEST_PICTURES)/pictures.json),--pictured $(call MOUNT_QUOTE,$(abspath $(CONTEST_PICTURES))/pictures.json)) $(addprefix --kind ,$(CONTEST_KINDS)) $(if $(GITHUB_ACTIONS),2>/dev/null)
	@$(subst $(RESOURCE_CAP),$(HOSTED_CAP) -e AOE_CIVILISATIONS,$(BROWSER_RUN)) node night/game/scenes.mjs $(call MOUNT_QUOTE,$(abspath $(CONTEST_MOMENTS))) $(call MOUNT_QUOTE,$(abspath $(NIGHT_MAPS))) $(call MOUNT_QUOTE,$(abspath $(CONTEST_PICTURES))) $(CONTEST_MINUTES)
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(CONTEST_MOMENTS)))

# Says whether gates/benchmark/pool.json still matches the map generator; fails nothing.
benchmark-pool-check: job-bootstrap
	@$(DOCKER_RUN) $(JOB_PROGRAM) benchmark-pool-check
