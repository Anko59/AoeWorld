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
| `bot-bump` | a pull request by a bot of `bot_authors` that changes only manifests and lock files (`manifest_names`) |
| `quarantine` | only the quarantine list of flaky tests (`gates/flaky.json`) |
| `plan` | exactly one Markdown file directly under `docs/plans/` |
| `docs` | only Markdown under `docs/` (data files that code reads are not documentation), outside the plans and the instruction files (`instruction_files`: the shipping, review, exact-review, issue, lane and engineering rules, the roadmap rules, the ADRs) |
| `agent-bump` | only manifests and lock files, by anyone else |
| `harness` | any path under `harness_prefixes` (workflows, gates, Make, the harness, skills, the agent configuration of every runtime, Docker) or any `AGENTS.md`, `CLAUDE.md` or instruction file |
| `standard` | everything else |

## What a lane changes

Nothing yet: every lane keeps the review floors of `gates/review.json` and
the CI selection of [CI selection](ci-selection.md). The lanes that check a
rule in place of a model review (revert, bot bump, quarantine) and the
lighter reviews of follow-ups and small fixes come with their own pull
requests, each at the high review tier. Two rules will hold for all of them:
size never lowers review below what the touched paths need, and every lane
still ends with the `required` and `harness/review` checks that branch
protection requires.

## Limits

- A lane is picked from paths only; the issue a change closes (follow-up,
  small fix, planned story) is not read yet.
- `manifest_names` matches file names: a crate's `Cargo.toml` that changes
  features rather than versions is still an `agent-bump` by its paths.
