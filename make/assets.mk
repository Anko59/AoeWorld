assets-inspect:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets inspect

assets-import:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets import

# The owner's licensed install is mounted read-only; the pack, previews and table go to local-assets/.
DE_DIR ?= $(HOME)/.steam/steam/steamapps/common/AoE2DE
export DE_DIR
.PHONY: assets-de-civ-roster assets-de-civilisations
assets-de-civ-roster:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --locked -p aoe-harness -- assets de-civ-roster /de-install

assets-de-civilisations:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --locked -p aoe-harness -- assets de-civilisations /de-install

.PHONY: assets-unit-table-de
assets-unit-table-de:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --locked -p aoe-harness -- assets unit-table /de-install
assets-import-de:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --release --locked -p aoe-harness -- assets import-de /de-install $(if $(AOE_ASSET_PACK),$(call MOUNT_QUOTE,$(AOE_ASSET_PACK)))

.PHONY: assets-de-reference
assets-de-reference:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --locked -p aoe-harness -- assets de-reference /de-install .cache/tc-shots

assets-verify:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets verify $(if $(AOE_ASSET_PACK),$(call MOUNT_QUOTE,$(AOE_ASSET_PACK)))

assets-dat-table:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets dat-table

.PHONY: fishing-scenario
fishing-scenario:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- fishing-scenario
.PHONY: assets-dat-table-de
assets-dat-table-de:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --locked -p aoe-harness -- assets dat-table --de /de-install/resources/_common/dat/empires2_x2_p1.dat
.PHONY: assets-series-art
# Compressed web copies of the generated paintings; sources stay outside Git, copies go to ignored local-assets/series-art/.
ART_SERIES_DIR ?= $(HOME)/Work/archive/aoeworld-art/local-assets-art/series
assets-series-art:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(ART_SERIES_DIR),/art-series,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --release --locked -p aoe-harness -- assets series-art /art-series
.PHONY: assets-building-preview

BUILDING_PREVIEW_OUT ?= .cache/tc-shots/tc-composite.png
assets-building-preview:
	@$(DOCKER_RUN) cargo run --locked -p aoe-harness -- assets building-preview '$(AOE_ASSET_PACK)' '$(BUILDING_PREVIEW_OUT)' $(if $(BUILDING_PREVIEW_RECIPE),--recipe '$(BUILDING_PREVIEW_RECIPE)')

.PHONY: building-proof building-proof-run building-proof-build building-proof-build-steps
building-proof: building-proof-build

# Repeat local protocol preparation with the already-built proof tool.
building-proof building-proof-run:
	@$(subst $(RESOURCE_RUN) docker run,$(RESOURCE_RUN) docker run --network host,$(DOCKER_RUN)) target/debug/examples/building-proof '$(BUILDING_PROOF_REQUEST)'

building-proof-build: job-bootstrap
	@$(JOB_RUN) building-proof-build -- make --no-print-directory building-proof-build-steps

building-proof-build-steps:
	@$(DOCKER_RUN) cargo build --locked -p aoe-harness --example building-proof

.PHONY: test-assets-pack test-assets-pack-steps
test-assets-pack: job-bootstrap
	@$(JOB_RUN) test-assets-pack -- make --no-print-directory test-assets-pack-steps

test-assets-pack-steps:
	@$(subst $(TOOL_IMAGE),-e $(call MOUNT_QUOTE,AOE_REVIEWED_PACK_MANIFEST=$(ROOT)/$(AOE_ASSET_PACK)/manifest.json) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo nextest run --locked -p aoe-assets --run-ignored only --no-tests fail --success-output immediate -E 'test(original_manifest_all_reviewed_frames_fit_bounded_atlas)'

.PHONY: test-assets-ui test-assets-ui-steps ui-proof ui-proof-steps
test-assets-ui: job-bootstrap
	@$(JOB_RUN) test-assets-ui -- make --no-print-directory test-assets-ui-steps

test-assets-ui-steps:
	@$(DOCKER_RUN) cargo nextest run --locked -p aoe-assets --no-tests fail -E 'test(interface_)'

# Local screenshots stay ignored; the spec requires .cache/ui/proof.json.
ui-proof: browser-deps job-bootstrap
	@$(JOB_RUN) ui-proof -- make --no-print-directory ui-proof-steps

AOE_UI_PROOF_PROJECT ?= webgpu
ui-proof-steps:
	@$(BROWSER_RUN) xvfb-run -a npx playwright test tests/proofs/ui-panel.spec.ts --project=$(call MOUNT_QUOTE,$(AOE_UI_PROOF_PROJECT)) --output=../.cache/ui/playwright-results

.PHONY: test-assets-ui-local test-assets-ui-local-steps
test-assets-ui-local: job-bootstrap
	@$(JOB_RUN) test-assets-ui-local -- make --no-print-directory test-assets-ui-local-steps

test-assets-ui-local-steps:
	@$(DOCKER_RUN) cargo nextest run --locked -p aoe-assets --run-ignored only --no-tests fail -E 'test(interface_trial_dat_icon_ids)'

.PHONY: assets-de-civilisations-art
assets-de-civilisations-art:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --release --locked -p aoe-harness -- assets de-civilisations-art /de-install $(call MOUNT_QUOTE,$(AOE_ASSET_PACK))

.PHONY: assets-import-sounds
assets-import-sounds:
	@$(DOCKER_RUN) cargo run --locked -p aoe-assets --bin sounds -- $(call MOUNT_QUOTE,$(AOE_ASSET_PACK))

# The owner's installed DE sounds, for private play only: they go into the ignored pack, never into Git.
.PHONY: assets-import-de-sounds
assets-import-de-sounds:
	@$(subst $(TOOL_IMAGE),$(call BIND_MOUNT,$(DE_DIR),/de-install,1) $(TOOL_IMAGE),$(DOCKER_RUN)) cargo run --release --locked -j 1 -p aoe-assets --bin sounds -- $(call MOUNT_QUOTE,$(AOE_ASSET_PACK)) /de-install
