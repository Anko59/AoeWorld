# Lanes

Owner, 2026-12-08: merge lanes, "so docs, bumps, small fixes and follow-ups
merge faster with gates fit to their risk" ([#1544](https://github.com/Anko59/AoeWorld/issues/1544), step 2).

A lane is the path a change takes to `dev`: which checks run, how much review
it gets and how it merges. The harness picks it from the diff, never from the
agent's word, with the rules of `gates/lanes.json` read from `origin/dev`
(`crates/harness/src/lanes/`), so a branch cannot widen its own lane.
`make ci-explain` and `make ship` print it, and the merge commit carries it in
its `Lane` trailer ([delivery data](post-push.md#delivery-data)).

## The lanes today

The first rule that holds wins, narrowest first: a change with one file
outside a narrow lane falls to a wider one. A harness path outranks every
lane but the quarantine list, whatever the branch name or the author, and a
test keeps every path of the registry's `everything` suite a harness path.

| Lane | Recognised by |
|---|---|
| `experiment` | an `exp/` branch; never merged |
| `revert` | a `revert/N` branch that `make ship` checks is exactly the inverse of pull request N while `dev` is red because of it ([below](#revert)) |
| `bot-bump` | a pull request by a bot of `bot_authors` that changes only manifests and lock files (`manifest_names`); merged by the hourly sweep ([below](#bot-bump)) |
| `quarantine` | only the quarantine list of flaky tests (`gates/flaky.json`); a rule check answers the review ([below](#quarantine)) |
| `docs` | only Markdown under `docs/` (data files that code reads are not documentation), outside the instruction files (`instruction_files`: the shipping, review, exact-review, issue, lane and engineering rules, the standing rules, the ADRs) |
| `agent-bump` | only manifests and lock files, by anyone else |
| `small-fix` | outside every lane above, a change that closes a Bug (`SHIP_ISSUE`) and adds at most `small_fix_max_lines` lines ([below](#issue-lanes)) |
| `follow-up` | outside every lane above, a change that closes an issue whose Source field is `review-finding` ([below](#issue-lanes)) |
| `harness` | any path under `harness_prefixes` (workflows, gates, Make, the harness, skills, the agent configuration of every runtime, Docker) or any `AGENTS.md`, `CLAUDE.md` or instruction file |
| `standard` | everything else |

## Revert

```sh
make revert PR=1363          # main session: branch revert/1363 from origin/dev, the revert commit, a description
make ship SHIP_TITLE='Revert #1363' SHIP_BODY=.cache/revert/1363.md
```

`make revert` writes the revert of the merge commit of pull request N on a
new branch `revert/N`, its message ending with `Reverts: #N`, and the
description `make ship` takes; it publishes nothing. A revert that conflicts
is undone whole (branch deleted, checkout as before): it is no exact inverse. `make ship` then checks,
with no model, that the change is the revert lane's (`lanes/revert.rs`):

- the branch is `revert/N` and N is a pull request merged into `dev`;
- the change from the merge base is exactly the inverse of N's merge commit:
  the same patch identity as `N..N^` (changed bytes exact, context ignored);
- `dev` is red: the latest finished `ci.yml` run on `dev` (a push or the daily
  run) failed, and N's merge commit landed after the last green run. The state
  comes from the Actions API, never from issue #1141, which any session can edit.

When all hold, the rule check answers the review: a report with grade 10,
no reviewer and no round, whose summary says what was checked. It is never
stored, so no later ship reuses it: every ship checks the rule again;
`harness/review` carries that summary and auto-merge is armed as after a
review. When any fails, `make ship` says which and the change gets the normal
review, never a refusal. The owner's word cannot be checked (sessions act as
the owner's account), so a revert on the owner's word alone takes that normal
review.

## Bot bump

After every run of `ci.yml` on `dev` ends (pushes and the daily run; this
repository's schedules start hours late), once an hour as a fallback, and by
hand, the `bumps` job of `.github/workflows/bumps.yml`
runs `make bump-sweep` from `dev`'s own code (no pull request's code runs;
the sweep reads pull requests through the API only). For every open
Dependabot pull request into `dev` it checks a fixed rule (`lanes/bump.rs`):

- opened by a bot of `bot_authors`, into `dev`, from this repository;
- every commit is the bot's, and each lists its updates in Dependabot's
  metadata; every `update-type` is a patch or a minor version;
- its files are the `bot-bump` lane's: manifests and lock files only, so a
  workflow or Docker bump (harness paths) never is.

When the rule holds it posts `harness/review` (`bot-bump rule check: …`) on
the checked head and arms squash auto-merge pinned to it; CI's `required`
check still gates the merge. A head already checked is left alone. When CI
failed on a weeks-old base, it asks Dependabot to rebase, once per head; a
second failure, a major update or a workflow or Docker bump is left for
`make review-pr`, which the main session runs. `.github/dependabot.yml`
groups the patch and minor updates of Cargo and npm into one pull request a
week per directory.

The job's token may write contents and pull requests (auto-merge) and
statuses (`harness/review`). GitHub starts no workflow for events made with a
workflow's own token, so the merge of a bump may start no `push` run of
`ci.yml` on `dev`; the daily full run covers it.

## Quarantine

A change to the quarantine list of flaky tests (`gates/flaky.json`) alone is
the `quarantine` lane. `make ship` checks, with no model (`lanes/quarantine.rs`):

- the list at the head is one the quarantine gate accepts (a known gate, a
  reason, an issue, at most 14 days old, no duplicate);
- every entry it adds or changes (any field: date, issue, reason) names an open flaky-test report: an issue whose body has
  the `<!-- flaky: ... -->` marker.

Ending a quarantine (removing entries) always holds. When the rule holds it
answers the review as the revert lane's does (a report never stored, its
summary on `harness/review`); otherwise the change gets the normal review. A
quarantine never skips a test: it lets a known flaky test be retried, and the
test still runs every night.

## Issue lanes

The `small-fix` and `follow-up` lanes key on the issue a change closes
(`SHIP_ISSUE`, [planning](planning.md#ship)). When the paths give no narrower
lane than `standard` and an issue is named, `make ship` reads the issue's type
and its Source field in one GraphQL query (never from the agent's word) and
counts the lines the change adds as the pull request levels do. A Bug and at
most `small_fix_max_lines` lines (`gates/lanes.json`, one under the 61 lines at
which `gates/levels.json` stops allowing the low level) is `small-fix`; a Source
of `review-finding` (set on GitHub by the owner's session; `make issue` and `make story` refuse it) is `follow-up`, at any size (game code in it still needs the duel's commits, as everywhere but a Bug: [shipping](shipping.md)); a small Bug with that Source is
`small-fix`. Unreadable facts, no issue, or a path of a narrower lane (a harness path,
documentation, a bump) leave the lane the paths give.

The lighter review: both lanes review at the path floor of `gates/review.json`
and never above it, so a `SHIP_TIER` above the floor is lowered to the floor
(one below it is still refused). Size never lowers review below what the
touched paths need, and the CI selection is unchanged.

## What a lane changes

Apart from the revert, bot-bump and quarantine lanes (a rule check instead of a
review) and the issue lanes (the floor tier), nothing: every lane keeps the
review floors of `gates/review.json` and the CI selection of
[CI selection](ci-selection.md), and every lane still ends with the `required`
and `harness/review` checks that branch protection requires.

## Limits

- Apart from the revert lane and the issue lanes, a lane is picked from paths
  only; a planned story is not read.
- A harness path outranks the issue lanes: a small Bug fix in the harness is
  the `harness` lane, at the harness's `high` floor.
- `manifest_names` matches file names: a crate's `Cargo.toml` that changes
  features rather than versions is still an `agent-bump` by its paths.
