# Python bindings of the AI SDK (docs/ai-sdk.md). The bindings live outside the
# Cargo workspace (crates/sdk-python) because they need a Python toolchain; their
# image extends the pinned tools image with pinned maturin and pytest.
.PHONY: sdk-python-tools sdk-python sdk-python-steps sdk-python-test sdk-python-test-steps ai-arena ai-arena-steps
sdk-python-tools: tools
	@$(call IMAGE_BUILD,sdk-python,$(SDK_IMAGE))

SDK_RUN = \
  $(RESOURCE_RUN) docker run --rm --init \
  $(JOB_ENV) \
  $(RESOURCE_CAP) \
  --user $(UID):$(GID) $(SDK_NETWORK) \
  -e HOME=/tmp -e AOE_ASSET_PACK \
  -e $(call MOUNT_QUOTE,CARGO_HOME=$(HARNESS_CARGO_CACHE)) \
  $(ROOT_MOUNTS) \
  -w $(ROOT) \
  $(SDK_IMAGE)

# Builds the aoeworld wheel into target/wheels.
sdk-python: sdk-python-tools job-bootstrap
	@$(JOB_RUN) sdk-python -- make --no-print-directory sdk-python-steps

sdk-python-steps:
	@$(SDK_RUN) cargo run --locked -p aoe-harness -- sdk-python build

# Builds the server and a wheel, then runs pytest for the bindings and the
# example AI against a local server.
sdk-python-test: sdk-python-tools job-bootstrap
	@$(JOB_RUN) sdk-python-test -- make --no-print-directory sdk-python-test-steps

sdk-python-test-steps:
	@$(SDK_RUN) $(RESOURCE_OBSERVER) cargo run --locked -p aoe-harness -- sdk-python test $(SDK_PYTHON_TEST_ARGS)

# The binding tests alone (about 90 s after the build), run on pull requests: on
# 2026-11-13 they failed after merge for seven dev runs before anyone saw it.
.PHONY: sdk-python-bindings
sdk-python-bindings: sdk-python-tools job-bootstrap
	@$(JOB_RUN) sdk-python-bindings -- make --no-print-directory sdk-python-test-steps SDK_PYTHON_TEST_ARGS=--bindings-only

# Fast fake-world regressions; sdk-python-test remains the full integration gate.
.PHONY: sdk-python-logic-test sdk-python-logic-test-steps
sdk-python-logic-test: sdk-python-tools job-bootstrap
	@$(JOB_RUN) sdk-python-logic-test -- make --no-print-directory sdk-python-logic-test-steps

sdk-python-logic-test-steps:
	@$(SDK_RUN) cargo run --locked -p aoe-harness -- sdk-python logic-test

# The AI arena: seeded matches that run as fast as the machine allows (docs/ai-sdk.md).
# ARENA_SIZE tiles per side, ARENA_BOTS players, ARENA_MINUTES game minutes, ARENA_SEEDS one match each.
ARENA_SIZE ?= 300
ARENA_BOTS ?= 2
ARENA_MINUTES ?= 30
ARENA_SEEDS ?= 1,2,3,4,5
ai-arena: sdk-python-tools job-bootstrap
	@$(JOB_RUN) ai-arena -- make --no-print-directory ai-arena-steps ARENA_SIZE=$(ARENA_SIZE) ARENA_BOTS=$(ARENA_BOTS) ARENA_MINUTES=$(ARENA_MINUTES) ARENA_SEEDS=$(ARENA_SEEDS)

ai-arena-steps:
	@$(SDK_RUN) cargo run --locked -p aoe-harness -- sdk-python arena --size $(ARENA_SIZE) --bots $(ARENA_BOTS) --minutes $(ARENA_MINUTES) --seeds $(ARENA_SEEDS)

# Python AI against Rust AI: each seed played once by each on the arena, measured
# from the admin summary, gaps against the tolerance in ai/aoe_ai/compare.py.
COMPARE_SIZE ?= 300
COMPARE_BOTS ?= 2
COMPARE_MINUTES ?= 20
COMPARE_SEEDS ?= 1
.PHONY: ai-compare ai-compare-steps
ai-compare: sdk-python-tools job-bootstrap
	@$(JOB_RUN) ai-compare -- make --no-print-directory ai-compare-steps COMPARE_SIZE=$(COMPARE_SIZE) COMPARE_BOTS=$(COMPARE_BOTS) COMPARE_MINUTES=$(COMPARE_MINUTES) COMPARE_SEEDS=$(COMPARE_SEEDS)

ai-compare-steps:
	@$(SDK_RUN) cargo run --locked -p aoe-harness -- sdk-python compare --size $(COMPARE_SIZE) --bots $(COMPARE_BOTS) --minutes $(COMPARE_MINUTES) --seeds $(COMPARE_SEEDS)

# The real server at its promised scale (docs/scale/match.md): one human, 99 AIs (the server's Rust seats by default), a
# France-sized map, with the server's tick records and, with
# `--browser`, the human's frame rate. SCALE_MATCH_ARGS passes harness flags, for example
# `make scale-match SCALE_MATCH_ARGS="--players 4 --tiles 500 --map flat --minutes 1 --out reports/scale/x.json --no-summary"`.
# The harness runs in the orchestrator image (it starts sibling bot and browser containers);
# the wheel is built by the same target, and `--browser` needs `make build-wasm` first.
.PHONY: scale-match scale-match-steps scale-match-smoke scale-match-smoke-steps
scale-match: resource-bootstrap
	@$(RESOURCE_LONG) scale-match -- $(MAKE) --no-print-directory scale-match-admitted

.PHONY: scale-match-admitted
scale-match-admitted: job-bootstrap
	@$(MAKE) --no-print-directory scale-match-steps

# One slot for the wheel and the run: the wheel is built inside the held slot.
scale-match-steps: sdk-python-steps
	@$(MAKE) --no-print-directory orchestrator-tools sdk-python-tools browser-deps
	@$(DEV_ORCH_RUN) cargo run --release --locked -p aoe-harness -- scale-match $(SCALE_MATCH_ARGS)

# Four players for one minute on a flat 500-tile map: the whole path, none of the scale.
scale-match-smoke: resource-bootstrap
	@$(RESOURCE_LONG) scale-match-smoke -- $(MAKE) --no-print-directory scale-match-smoke-admitted

.PHONY: scale-match-smoke-admitted
scale-match-smoke-admitted: job-bootstrap
	@$(MAKE) --no-print-directory scale-match-smoke-steps

scale-match-smoke-steps: sdk-python-steps
	@$(MAKE) --no-print-directory orchestrator-tools sdk-python-tools
	@$(DEV_ORCH_RUN) cargo run --release --locked -p aoe-harness -- scale-match --players 4 --humans 1 --tiles 500 --map flat --start-villagers 20 --hosts 1 --minutes 1 --label smoke --out reports/scale/match/match-smoke.json --no-summary

# Source-backed 30/60/120-minute AI development (docs/ai-scaling.md).
export AI_BENCHMARK_ARGS
.PHONY: ai-benchmark ai-benchmark-admitted ai-benchmark-steps
ai-benchmark: resource-bootstrap
	@$(RESOURCE_LONG) ai-benchmark -- $(MAKE) --no-print-directory ai-benchmark-admitted

ai-benchmark-admitted: sdk-python-tools job-bootstrap
	@$(MAKE) --no-print-directory ai-benchmark-steps

ai-benchmark-steps: SDK_NETWORK = --network host
ai-benchmark-steps:
	@$(SDK_RUN) cargo run --locked -p aoe-harness -- sdk-python benchmark $(AI_BENCHMARK_ARGS)
