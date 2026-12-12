# Plans

A plan is the short document an M or L Story (the Size field,
[planning](../planning.md)) needs before its first Task. It says what the owner
will notice, how we will know, how it will be built and in which pull requests.
Owner, 2026-12-09: "in my head plans lived in issues". The plan lives in its
Story's issue body, not in git: a plan needs no pull request of its own.

```sh
make plan STORY=N          # the filled TEMPLATE.md goes below the Story's text, between plan markers
make plan STORY=N PLAN_FILE=<path> [PLAN_REPLACE=1]  # an agent-written plan instead
make plan-review STORY=N   # three reviewers; on a pass the Story's Tasks are ready
```

## Rules

- The plan is the text under `## Plan` in the Story body, between
  `<!-- plan:start -->` and `<!-- plan:end -->`, from [TEMPLATE.md](TEMPLATE.md),
  at most 150 lines. Every section is filled; one that does not apply says why.
  `make plan` refuses a Story that has a plan: edit it on GitHub, or replace it
  with `PLAN_REPLACE=1` and `PLAN_FILE`.
- The plan starts when the reviewers pass it (`plan-passed` on the Story). The
  verdict comment records the plan's hash; the label counts only while the
  plan text still has that hash, so an edit after a pass needs a new review.
  The owner vetoes at any time with the label `plan-vetoed`: `make next` and
  `make take` then refuse every Task under that Story until it is removed.
- The **success measure** is a row of `gates/benchmark/rows.json` with its
  target, or a playtest check the owner can run. When the last Task merges,
  `make plan-check` restates it on the Story for someone to verify.
- Each **Task** is one pull request and names the failing test that proves it
  (`Test: ...`); `make duel DUEL_ISSUE=<task>` may implement it, test first.
  `make ship SHIP_ISSUE=<task>` adds a reviewer that checks the diff against the plan; a
  deviation is listed in the pull request's For AI section, or it is a finding.
- Plans are short because they are read: design in a page, no code.
- A decision that outlives one Story gets a short file in [adr](../adr/index.md).
  A plan that makes a decision records it in a `## Decision YYYY-MM-DD: <name>`
  section (dated, named) and later plans cite it; a changed mind is a new
  Decision that says `Supersedes`.
