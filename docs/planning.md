# Choosing work

Start with `make next`. It lists every open issue in the repository by
priority, oldest first within each group. Check the issue, related work and
recent merges. When you know what to change, go straight to code.

## Filing

Use [make issue](issues.md) with a short title, optional labels, a blank
line and the body. Choose `now`, `next` or `later`. Unranked work comes last.
Add an existing `area:` label when it helps someone find the work.

## Experiments

Use `experiment` for an open question. Record three things in the issue.

1. What do we want to learn?
2. What measurement would tell us? Include the workload and comparison.
3. What happened, and what decision follows?

For example, replay the same save with and without a change, compare
instructions per tick and count how many orders the game served. Give
the revision, worker counts and limits. Leave private inputs out of Git.

A local `exp/` branch gives you room to explore. Keep experiments local.
Ship an adopted change on a feature branch with its tests.

## Ship

Name only issues the merge finishes in `SHIP_ISSUE`. Use a standalone
`Refs #N` for work that stays open. See [shipping](shipping.md).
