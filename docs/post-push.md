# After the push

Run `make ship-watch` in the same checkout. On failure, read the named step
and its log excerpt. Use the run link for the full logs. Reproduce the
failure with a [focused test](testing.md), commit the fix and [ship](shipping.md)
again. For an infrastructure outage, retry the failed jobs on GitHub.

Confirm the merge with `gh pr view --json state,mergeCommit,mergeStateStatus`.
If CI passed but the PR is still open, check for conflicts, draft state,
auto-merge and `harness/review` on the current head.

A manual dispatch on a feature branch runs the full set of ordinary PR checks.
[GitHub ignores dispatch job checks on pull requests](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks#checks-from-some-workflow-jobs-are-not-evaluated).
The final step of `required` uses `gh api` to report the aggregate as a commit status
on the dispatched SHA, with a link to the run. Only this job gets `statuses: write`.
The step excludes tags, dev and main.

## Delivery data

Set `SHIP_MODEL` for the squash commit. If the launcher cannot identify the
runtime and session, set `SHIP_AGENT` and `SHIP_SESSION`. The site reads their
trailers and the issues this merge closes from the squash commit. It also
reads the review marker comment for grade, review count, rounds, time,
distinct heads after the first, first review time and findings by reviewer.
Counts cover completed reviews of this branch in this local Git repository,
including failed grades. Each review uses one independent reviewer at high
effort. A later push always needs a fresh review.
