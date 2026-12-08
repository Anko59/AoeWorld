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
| `bot-bump` | a pull request by a bot of `bot_authors` that changes only manifests and lock files (`manifest_names`) |
| `quarantine` | only the quarantine list of flaky tests (`gates/flaky.json`) |
| `plan` | exactly one Markdown file directly under `docs/plans/` |
| `docs` | only Markdown under `docs/` (data files that code reads are not documentation), outside the plans and the instruction files (`instruction_files`: the shipping, review, exact-review, issue, lane and engineering rules, the roadmap rules, the ADRs) |
| `agent-bump` | only manifests and lock files, by anyone else |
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

## What a lane changes

Apart from the revert lane, nothing yet: every lane keeps the review floors of `gates/review.json` and
the CI selection of [CI selection](ci-selection.md). The other lanes that
check a rule in place of a model review (bot bump, quarantine) and the
lighter reviews of follow-ups and small fixes come with their own pull
requests, each at the high review tier. Two rules will hold for all of them:
size never lowers review below what the touched paths need, and every lane
still ends with the `required` and `harness/review` checks that branch
protection requires.

## Limits

- Apart from the revert lane, a lane is picked from paths only; the issue a
  change closes (follow-up, small fix, planned story) is not read yet.
- `manifest_names` matches file names: a crate's `Cargo.toml` that changes
  features rather than versions is still an `agent-bump` by its paths.
