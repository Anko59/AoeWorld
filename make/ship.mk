# Publishing (docs/shipping.md). `make ship` is the only way agents publish:
# preflight gates at the exact commit, evidence, push, pull request. It runs the
# same judge as the agent hooks: built from origin/dev, or (labelled
# non-authoritative) from this checkout's committed HEAD while bootstrapping;
# never from uncommitted edits. `ship` and `duel` share one machine-wide lock
# SHIP_TITLE, SHIP_BODY, SHIP_FORCE and SHIP_BASE reach it
# through the environment only; they are never pasted into shell text.
# PR is the public Make argument; REVIEW_PR is the process environment value
# consumed by the harness. Neither is embedded in recipe shell text.
# PR= on the command line wins over a REVIEW_PR already in the environment;
# it reaches the harness through the exported variable, never shell text.
override REVIEW_PR := $(or $(PR),$(REVIEW_PR))
# make revert PR=N: the same public argument, as REVERT_PR in the environment.
override REVERT_PR := $(or $(PR),$(REVERT_PR))
export REVERT_PR
# Video paths are data, including literal Make/shell metacharacters.
override SHIP_VIDEO := $(value SHIP_VIDEO)
export DUEL_TASK DUEL_ISSUE DUEL_TRIM DUEL_RUNTIME DUEL_MODEL DUEL_EFFORT DUEL_ROUNDS DUEL_CHECK DUEL_BUDGET_MINUTES DUEL_QUALIFY DUEL_QUALIFY_MINUTES DUEL_QUALIFY_ATTEMPTS
export SHIP_TITLE SHIP_BODY SHIP_FORCE SHIP_BASE SHIP_TIER SHIP_RUNTIME SHIP_VIDEO SHIP_SESSION SHIP_AGENT SHIP_MODEL SHIP_ISSUE STILL_NEEDED SHOWCASE_STORYBOARD SHOWCASE_OUT NARRATE_VIDEO NARRATE_LINES NARRATE_VOICE REVIEW_TIER REVIEW_RUNTIME REVIEW_TASK REVIEW_PR NIGHTLY_RESULTS CARRY_PR METRICS_REV
export COMPARE_ASSET_PACK COMPARE_BOOKMARKS COMPARE_VIEWS COMPARE_BEFORE COMPARE_AFTER COMPARE_BEFORE_PACKAGES COMPARE_AFTER_PACKAGES COMPARE_BASE COMPARE_OUT COMPARE_VIEW_TIMEOUT_SECONDS COMPARE_BUDGET_MINUTES
export MAKE BROWSER_IMAGE SHIP_TOOLS_IMAGE
.PHONY: \
  load-status \
  duel \
  duel-check \
  ship \
  ship-status \
  ship-watch \
  describe-check \
  review \
  review-floor \
  level-floor \
  level-stats \
  review-pr \
  issue \
  next \
  story \
  roadmap-health \
  nightly-triage \
  dev-ci-status \
  ledger \
  roadmap \
  usage \
  carry-review \
  metrics \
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
duel:
	@.agents/hooks/harness.sh exec duel

export HARNESS_DUEL_BASE HARNESS_DUEL_REVISION

ship:
	@.agents/hooks/harness.sh exec ship

# A full build pool must not block its own diagnostics.
load-status: resource-bootstrap
	@$(call MOUNT_QUOTE,$(RESOURCE_BINARY)) --load-status

ship-status:
	@.agents/hooks/harness.sh exec ship-status

# CI of HEAD, read every 20 s until a job fails (named, with its step and log tail) or all pass.
# Run it in the background after `make ship`: CI compiles and tests (docs/shipping.md).
ship-watch:
	@.agents/hooks/harness.sh exec ship-watch

# The tiered adversarial review of HEAD (docs/review.md): REVIEW_TIER (default:
# the floor), REVIEW_RUNTIME and REVIEW_TASK reach it through the environment.
review:
	@.agents/hooks/harness.sh exec review

review-floor:
	@.agents/hooks/harness.sh exec review-floor

# Review a same-repository PR the harness did not open. REVIEW_PR is passed
# through the environment and never interpolated into shell text.
review-pr:
	@.agents/hooks/harness.sh exec review-pr

# File out-of-scope work; title, optional labels and body arrive on standard input.
issue:
	@.agents/hooks/harness.sh exec issue

# File a Story under a Goal (docs/planning.md#story); the document arrives on standard input.
story:
	@.agents/hooks/harness.sh exec story

# The nightly gardener (docs/planning.md#health): rewrites the "Roadmap health" issue in place.
roadmap-health:
	@.agents/hooks/harness.sh exec roadmap-health

# Print the next open, unblocked issue by priority and age.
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

# Which model did what, with measured results (docs/models.md); cached in .cache/ledger.
ledger:
	@.agents/hooks/harness.sh exec ledger

# The roadmap read from the GitHub issue tree (docs/planning.md#roadmap).
roadmap:
	@.agents/hooks/harness.sh exec roadmap

# What is left of each provider's allowance, then the last 7 days of the ledger.
usage:
	@.agents/hooks/harness.sh exec usage

# After a head changed without a ship (docs/post-push.md): CARRY_PR names the pull request;
# it reaches the harness through the environment.
carry-review:
	@.agents/hooks/harness.sh exec carry-review

# The metrics snapshot of HEAD, or of METRICS_REV (docs/shipping.md); read-only.
metrics:
	@.agents/hooks/harness.sh exec metrics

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
describe-check:
	@.agents/hooks/harness.sh exec describe-check

# The lowest PR level the change allows (gates/levels.json), and the levels of
# the last merged PRs against the target distribution (uses gh, read-only).
level-floor:
	@.agents/hooks/harness.sh exec level-floor

level-stats:
	@.agents/hooks/harness.sh exec level-stats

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

# The film of the nightly game from the notes it left (docs/scale/nightly-film.md): film.mp4, still.jpg and
# film.json in NIGHT_FILM_OUT. It holds no original art and needs no key.
.PHONY: nightly-film
NIGHT_NOTES ?= $(ROOT)/.cache/benchmark/stages/notes.jsonl
NIGHT_FILM_OUT ?= $(ROOT)/.cache/nightly-film
nightly-film: browser-deps ship-tools
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)
	@$(BROWSER_RUN) node night/film.mjs $(call MOUNT_QUOTE,$(abspath $(NIGHT_NOTES))) $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)
	@$(RESOURCE_RUN) docker run $(JOB_ENV) $(RESOURCE_CAP) --rm --init --user $(UID):$(GID) $(ROOT_MOUNTS) -w $(ROOT) $(SHIP_TOOLS_IMAGE) ffmpeg -v error -y -framerate 25 -i $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures/%05d.jpg) -c:v libx264 -preset medium -crf 25 -pix_fmt yuv420p -movflags +faststart $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/film.mp4)
	@rm -rf $(call MOUNT_QUOTE,$(abspath $(NIGHT_FILM_OUT))/pictures)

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

# Read-only report using this checkout before the command reaches the dev judge.
export TIMELINE_DAYS
.PHONY: timeline
timeline: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' timeline

# The CI numbers over time as one offline page (docs/ci-report.md).
# GitHub reads go through gh: AOE_GH_ACCOUNT=<login> picks the Mac's account.
.PHONY: ci-report
ci-report: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' ci-report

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

# The revert of merged pull request PR on a revert/N branch; make ship then decides the lane
# (docs/lanes.md#revert). Main session only: it reads pull requests and the runs of dev through gh.
.PHONY: revert
revert: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' revert

# The bot-bump lane: Dependabot's patch and minor bumps of manifests and lock files, checked by a
# fixed rule, get harness/review and auto-merge (docs/lanes.md#bot-bump). CI's bumps.yml and the
# main session only: it posts statuses and arms auto-merge.
.PHONY: bump-sweep
bump-sweep: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' bump-sweep

# The issue types and fields of the planning tree (docs/planning.md#setup): prints what is missing;
# PLANNING_APPLY=1 creates it on the owner's account. Main session only, on the owner's word.
export PLANNING_APPLY
.PHONY: planning-setup
planning-setup: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' planning-setup

# Start a task of the planning tree: make take ISSUE=<n> assigns it to the caller, sets it In
# progress and prints its branch (docs/planning.md#take). ISSUE reaches the harness as TAKE_ISSUE.
override TAKE_ISSUE := $(or $(ISSUE),$(TAKE_ISSUE))
export TAKE_ISSUE
.PHONY: take
take: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' take

# Research (docs/planning.md#experiments): make experiment ISSUE=<n> [IDEA='a few words'] opens a worktree on
# exp/<n>-<idea>, a branch with few rules that never ships. make report ISSUE=<n> REPORT=<file>
# DECISION=adopt|reject|inconclusive tags its commit and comments the report; adopt files the Task that
# lands it. ISSUE reaches the harness as EXPERIMENT_ISSUE.
override EXPERIMENT_ISSUE := $(or $(ISSUE),$(EXPERIMENT_ISSUE))
export EXPERIMENT_ISSUE REPORT DECISION IDEA
.PHONY: experiment report
experiment report: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' $@

# The plan of a Story lives in its issue body (docs/plans/README.md): make plan STORY=<n> writes the
# template filled with the Story's words there; PLAN_FILE=<path> puts an agent-written plan instead,
# PLAN_REPLACE=1 over an existing one. STORY reaches the harness as PLAN_STORY.
override PLAN_STORY := $(or $(STORY),$(PLAN_STORY))
export PLAN_STORY PLAN_FILE PLAN_REPLACE
.PHONY: plan
plan: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' plan

# The three-lens review of the plan in a Story's body (docs/plans/README.md): make plan-review
# STORY=<n> comments the verdict on the Story and, on a pass, labels it plan-passed.
# REVIEW_RUNTIME picks the runtime as for make review.
.PHONY: plan-review
plan-review: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' plan-review

# Restates the success measure on planned Stories whose Tasks are all done (docs/plans/README.md);
# make next runs the same sweep.
.PHONY: plan-check
plan-check: job-bootstrap
	@'$(HARNESS_TARGET_CACHE)/debug/aoe-harness' plan-check

