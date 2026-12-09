# Plans

A plan is the short document an M or L Story (the Size field,
[planning](../planning.md)) needs before its first Task. It says what the owner
will notice, how we will know, how it will be built and in which pull requests.
Owner, 2026-12-08: "Agents, I can veto". Owner, 2026-11-19: a question about
what we will work on is answered with the plan.

```sh
make plan STORY=N                          # docs/plans/<N>-<slug>.md from TEMPLATE.md
make plan-review PLAN=docs/plans/<file>.md # three reviewers; on a pass the Story's Tasks are ready
```

## Rules

- One file per Story, `docs/plans/<story number>-<slug>.md`, from
  [TEMPLATE.md](TEMPLATE.md), at most 150 lines. Every section is filled; a
  section that does not apply says why in one line.
- The plan starts when the reviewers pass it (`plan-passed` on the Story). The
  owner vetoes at any time with the label `plan-vetoed`: `make next` and
  `make take` then refuse every Task under that Story until it is removed.
- The **success measure** is a row of `gates/benchmark/rows.json` with its
  target, or a playtest check the owner can run. When the last Task merges,
  `make plan-check` restates it on the Story for someone to verify.
- Each **Task** is one pull request. `make ship SHIP_ISSUE=<task>` adds a
  reviewer that checks the diff against the plan; a deviation is listed in the
  pull request's For AI section, or it is a finding.
- Plans are short because they are read: design in a page, no code.

## Decisions (ADR rules)

A plan that makes an architectural decision records it in a `## Decision
YYYY-MM-DD: <name>` section. Later plans cite it by file and date. An accepted
plan is never edited: a changed mind is a new plan with a new Decision section
that says `Supersedes <file> <date>`; the old plan keeps its text and gains
only a first line `Superseded by <file>`. Decisions that outlive one Story also
get a short file in [adr](../adr/index.md).
