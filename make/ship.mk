# Shipping and recordings. Pass data through the environment only.
override SHIP_VIDEO := $(value SHIP_VIDEO)
override SHIP_TITLE := $(value SHIP_TITLE)
override SHIP_BODY := $(value SHIP_BODY)
export SHIP_TITLE SHIP_BODY SHIP_FORCE SHIP_VIDEO SHIP_DRAFT SHIP_AGENT SHIP_SESSION SHIP_MODEL SHIP_ISSUE SHOWCASE_STORYBOARD SHOWCASE_OUT NARRATE_VIDEO NARRATE_LINES NARRATE_VOICE NIGHTLY_RESULTS
export COMPARE_ASSET_PACK COMPARE_BOOKMARKS COMPARE_VIEWS COMPARE_BEFORE COMPARE_AFTER COMPARE_BEFORE_PACKAGES COMPARE_AFTER_PACKAGES COMPARE_BASE COMPARE_OUT COMPARE_VIEW_TIMEOUT_SECONDS COMPARE_BUDGET_MINUTES
export MAKE BROWSER_IMAGE SHIP_TOOLS_IMAGE
.PHONY: \
  load-status \
  ship \
  ship-watch \
  level-floor level-stats describe-check \
  review \
  issue \
  next \
  nightly-triage \
  dev-ci-status \
  video-probe \
  ship-tools \
  showcase \
  film \
  showcase-check \
  showcase-narrate \
  showcase-session \
  compare \
  dev-server \
  dev-server-status \
  dev-server-stop
SHIP_TOOLS_IMAGE := aoeworld/ship-tools:5.1.9


# A publisher change can exercise its own code up to a reviewed draft.
# Only dev's judge may post the required status or arm auto-merge.
ifeq ($(SHIP_DRAFT),checkout)
ship: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' ship --draft
else
ship:
	@.agents/hooks/harness.sh exec ship
endif

# A full build pool must not block its own diagnostics.
load-status: resource-bootstrap
	@$(call MOUNT_QUOTE,$(RESOURCE_BINARY)) --load-status

# CI of HEAD, read every 20 s until a job fails (named, with its step and log tail) or all pass.
# Run it in the background after `make ship`: CI compiles and tests (docs/shipping.md).
ship-watch:
	@.agents/hooks/harness.sh exec ship-watch

review:
	@.agents/hooks/harness.sh exec review

# File out-of-scope work; title, optional labels and body arrive on standard input.
issue:
	@.agents/hooks/harness.sh exec issue

# List open issues by priority and age.
next:
	@.agents/hooks/harness.sh exec next

# The nightly workflow's last job (docs/issues.md): NIGHTLY_RESULTS, its
# `needs` context JSON, reaches the harness through the environment only.
nightly-triage:
	@.agents/hooks/harness.sh exec nightly-triage

# The tracking issue of CI on dev (docs/issues.md), rewritten in place from the latest
# runs of ci.yml after a push to dev or the daily full run; dev-status.yml runs it.
dev-ci-status:
	@.agents/hooks/harness.sh exec dev-ci-status

# Duration and sound of SHIP_VIDEO (read from the environment), for make ship.
video-probe:
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm $(call BIND_MOUNT,$(SHIP_VIDEO),/video,readonly) "$$BROWSER_IMAGE" sh -c 'ffmpeg=$$(ls /ms-playwright/ffmpeg-*/ffmpeg-linux); $$ffmpeg -hide_banner -i /video 2>&1; true'

ship-tools:
	@docker build -q -f docker/ship-tools.Dockerfile -t "$$SHIP_TOOLS_IMAGE" . >/dev/null

# The showcase video of SHOWCASE_STORYBOARD (docs/showcase.md); Rust checks the
# voiced plan before invoking Make to build the pinned recording images.
showcase: showcase-check
	@.agents/hooks/harness.sh exec showcase

showcase-check:
	@.agents/hooks/harness.sh exec showcase-check

# Voice NARRATE_LINES ([{"at": seconds, "text": "..."}]) onto NARRATE_VIDEO, a
# video recorded another way; writes SHOWCASE_OUT (docs/showcase.md, "Voice-over").
showcase-narrate:
	@.agents/hooks/harness.sh exec showcase-narrate

# Every problem of the description (SHIP_BODY, SHIP_TITLE, SHIP_VIDEO), as
# `make ship` checks it up front; read-only, no lock.
describe-check level-floor level-stats:
	@.agents/hooks/harness.sh exec $@

# Convert a headless agent log (SESSION=<jsonl>, claude stream-json or codex
# exec --json) into the steps of an agent-session scene; read-only.
showcase-session:
	@.agents/hooks/harness.sh exec showcase-session

# Before and after screenshots of the bookmarked cameras of qa/bookmarks.json
# (docs/showcase.md, "Compare"). Builds and serves both sides on free ports,
# so it needs no running server; read-only towards the repository.
compare:
	@.agents/hooks/harness.sh exec compare

# A video of the recorded game FILM_GAME between two of its minutes, through the
# real client (docs/spectator.md, "Films"). Writes SHOWCASE_OUT.
film: build-wasm dev-build
	@.agents/hooks/harness.sh exec film

# The shared dev server (docs/dev-server.md): built from origin/dev in a
# harness-owned checkout, on a fixed port, with the preset maps prepared once.
dev-server:
	@.agents/hooks/harness.sh exec dev-server

dev-server-status:
	@.agents/hooks/harness.sh exec dev-server-status

dev-server-stop:
	@.agents/hooks/harness.sh exec dev-server-stop

# Injected readiness hooks need Chromium, but no game server or assets.
.PHONY: test-showcase-browser test-showcase-browser-steps
test-showcase-browser: browser-deps job-bootstrap
	@$(JOB_RUN) test-e2e -- make --no-print-directory test-showcase-browser-steps

test-showcase-browser-steps:
	@$(BROWSER_RUN) npx playwright test tests/showcase/ --project=webgpu --output=../.cache/showcase-browser-tests

.PHONY: test-showcase test-showcase-steps
test-showcase: job-bootstrap
	@$(JOB_RUN) test-harness -- make --no-print-directory test-showcase-steps

test-showcase-steps:
	@$(DOCKER_RUN) cargo test --jobs 1 --locked -p aoe-harness showcase

# Classify every worktree; APPLY=1 removes merged clean ones and idle target/ (docs/troubleshooting.md).
.PHONY: clean-stale
clean-stale: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' clean-stale $(if $(filter 1,$(APPLY)),--apply)

# The public site (docs/site.md): pages of the site-data history in SITE_DATA
# (default .cache/site-data) into SITE_OUT (default reports/site). Paths reach
# the harness through the environment, never shell text.
export SITE_DATA SITE_OUT SITE_FROM
.PHONY: site site-collect site-backfill site-pages
site: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' site build

# Adds what GitHub knows now to the history (a worktree of site-data in SITE_DATA); only the
# collector job of site.yml commits and pushes it.
site-collect: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' site collect

# Adds the first metrics page's files in SITE_FROM to the history in SITE_DATA.
site-backfill: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' site backfill

# The AI tournament's results for ai.html, from the tournament's directory AI_RESULTS to the
# ai-results branch. AI_DASHBOARD_EVERY=<seconds> keeps publishing (docs/site.md).
export AI_RESULTS
.PHONY: ai-dashboard
ai-dashboard: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' site tournament $(if $(AI_DASHBOARD_EVERY),--every '$(AI_DASHBOARD_EVERY)')

# The Pages job of site.yml: the pages of site-data as it is on origin, into SITE_OUT.
site-pages: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' site build --checkout

# Pictures of the published site at phone width and what is hard to read there, into reports/site-pictures.
.PHONY: site-pictures
site-pictures: browser-deps
	@$(BROWSER_RUN) node site/phone.mjs

# The bot-bump lane: Dependabot's patch and minor bumps of manifests and lock files, checked by a
# fixed rule, get harness/review and auto-merge (docs/lanes.md#bot-bump). CI's bumps.yml and the
# main session only: it posts statuses and arms auto-merge.
.PHONY: bump-sweep
bump-sweep: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' bump-sweep
