# Shipping a change

Explain why the change matters, what changed and how you checked it in a
Markdown file outside Git. The site can highlight `## Why` and `## What` sections. Include any behaviour changes, measurements,
limits and continuing work. Attach in-game footage of visible changes
with `SHIP_VIDEO` ([recording guide](showcase.md)).

After the [local checks](agent-engineering.md), commit on a feature branch.
Use your actual model ID. For example, to finish issue 123, run

```sh
make review-floor
make ship SHIP_TITLE='Keep scouts moving after a crossing' \
  SHIP_BODY=/tmp/scouts.md SHIP_MODEL="$model" SHIP_ISSUE=123
make ship-watch
```

`SHIP_ISSUE=12,34` closes both issues on merge. Omit it when the change
finishes no issue. Use plain references in the description for ongoing work.
`make describe-check` accepts the same title, body and video for a dry run.
An existing PR can keep its title.

## Publication

The harness checks the clean branch against its base, runs the light gates
and starts CI on a draft. The [code review](review.md) uses the description
you supplied. `SHIP_TIER` can raise the review above the path minimum.
`SHIP_RUNTIME` selects the reviewing runtime. A failed review leaves a
draft. Address confirmed problems, commit and ship again.

A passing review publishes the reviewed description and `harness/review`
status and arms GitHub auto-merge on the reviewed head. `required` must
also pass. Never push, merge or approve by hand. See [after the push](post-push.md)
for how a changed head is handled. `make ship-watch` reports the first
failed CI job or all jobs passing. Check the PR for the actual merge.

Use `make ship-status` to see the last gate results for HEAD and locks.
Other worktrees can ship during review. If the branch changes, ship again
from a clean commit. After a deliberate rebase inspect the remote tip
before using `SHIP_FORCE=1`, which requests a lease on the feature branch.

## Stacked pull requests

Set `SHIP_BASE` to the parent feature branch. A local parent without an open
PR permits a review ahead of publication. A published parent must have
an open harness PR. After its merge, restack onto `dev` and ship again.

## Delivery data

`SHIP_MODEL`, `SHIP_SESSION` and `SHIP_AGENT` provide attribution for the
merge commit. The [site](site.md) reads delivery and review data from
GitHub. The harness keeps gate reports outside the checkout.
