# Tournament and guest kit scripts. Pass only the test process environment.
# The Python image also exports build metadata such as its signing key ID.
.PHONY: test-league
test-league: resource-bootstrap
	@$(call IMAGE_BUILD,league-tests,$(LEAGUE_IMAGE))
	@$(RESOURCE_RUN) docker run --rm --init $(RESOURCE_CAP) --network none \
	  --user $(UID):$(GID) \
	  $(call BIND_MOUNT,$(ROOT),$(ROOT),ro) -w $(call MOUNT_QUOTE,$(ROOT)) \
	  $(LEAGUE_IMAGE) $(RESOURCE_OBSERVER) env -i PATH=/usr/local/bin:/usr/bin:/bin \
	  HOME=/tmp $(call MOUNT_QUOTE,PYTHONPATH=$(ROOT)/ai) \
	  python3 -B -m pytest -p no:cacheprovider ai/tests

# The real server at its promised scale (docs/scale/match.md): one human, 99 AIs, a
# France-sized map, with the server's tick records and, with
# `--browser`, the human's frame rate. SCALE_MATCH_ARGS passes harness flags, for example
# `make scale-match SCALE_MATCH_ARGS="--players 4 --tiles 500 --map flat --minutes 1 --out reports/scale/x.json"`.
.PHONY: scale-match scale-match-steps scale-match-smoke scale-match-smoke-steps
scale-match: resource-bootstrap
	@$(RESOURCE_LONG) scale-match -- $(MAKE) --no-print-directory scale-match-admitted

.PHONY: scale-match-admitted
scale-match-admitted: job-bootstrap
	@$(MAKE) --no-print-directory scale-match-steps

scale-match-steps:
	@$(MAKE) --no-print-directory orchestrator-tools browser-deps
	@$(DEV_ORCH_RUN) cargo run --release --locked -p aoe-harness -- scale-match $(SCALE_MATCH_ARGS)

# Four players for one minute on a flat 500-tile map: the whole path, none of the scale.
scale-match-smoke: resource-bootstrap
	@$(RESOURCE_LONG) scale-match-smoke -- $(MAKE) --no-print-directory scale-match-smoke-admitted

.PHONY: scale-match-smoke-admitted
scale-match-smoke-admitted: job-bootstrap
	@$(MAKE) --no-print-directory scale-match-smoke-steps

scale-match-smoke-steps:
	@$(MAKE) --no-print-directory orchestrator-tools
	@$(DEV_ORCH_RUN) cargo run --release --locked -p aoe-harness -- scale-match --players 4 --humans 1 --tiles 500 --map flat --start-villagers 20 --minutes 1 --label smoke --out reports/scale/match/match-smoke.json
