# Issues

Use `make next` for the open list and [choose work](planning.md) by priority.
The main session, testers and implementers can file an issue from standard input.

```sh
printf 'Measure the late game\nlabels: next, experiment, area:benchmark\n\nHow many orders finish per tick?\n' | make issue
```

The title can use up to 256 characters. The labels line is optional.
Leave a blank line before the body, which can use up to 60,000 characters
including the title fingerprint. The command targets the checkout's
`origin`. If an open issue has the same normalized title and matching
fingerprint, the harness comments there instead of creating a duplicate.

## Review follow-ups and nightly triage

Ship groups serious findings by PR and area. Unverified suggestions go in
one PR comment. Nightly failures get an issue with the failing steps and
links to logs. Repeated flaky tests are matched by the marker in the body.
If automatic filing fails, the warning names what to file with `make issue`.

### Workflow failures

The daily triage job also checks the five latest completed runs of each active GitHub Actions
workflow, even when all nightly jobs passed. Five failures, timeouts or startup failures in
a row open one issue labelled `area:ci` with links to the runs. Skips and cancellations break
the streak. An open report gets no duplicate or daily comment. Close it once the workflow
recovers. The monitor needs no check runs, but it does need the nightly triage job to start
and GitHub to record the runs. It cannot detect a missing schedule that leaves no run record.

## CI on dev: one tracking issue

Issue #1141 (`dev_ci` in `gates/issues.json`) says whether CI on `dev` is red or green. After a push to `dev` or the daily full run of `ci.yml` ends, the `dev-ci-status` job of `dev-status.yml` runs `make dev-ci-status`. It reads the latest completed push and scheduled runs of `ci.yml` on `dev` (cancelled runs and dispatches say nothing) and edits the issue in place (a green push does not clear a daily run that failed in a job a push to `dev` skips: [CI selection](ci-selection.md#safety-net)), with its title: `CI on dev: red` or `CI on dev: green`. A red body names each failed job the way nightly triage does (the first failed step linked to its log, up to five failing lines), the last green run, and the commits since it; a green body names the run that cleared it. A closed issue reopens when `dev` is red. The static checks of every merge (`dev-checks.yml`, never cancelled by the next merge) have their own part of the issue: when they fail the title is red whatever the other runs say, and the body names the first red merge since a green one, or says that merges in between have no result. The issue never gets a comment per failure and is never closed by the tool; a run whose result the body already states changes nothing. Because it reads the state from GitHub, a job that a newer run replaced, or runs that end out of order, write the same issue.
