# Issues

Use GitHub issues as the shared list of work outside the current pull request.
When you notice out-of-scope work, file it and leave it for a follow-up:
**notice it, file it, don't fix it in this PR.**
The main session, testers and implementers may use these commands; reviewers'
findings are filed later by `make ship` (#174).

```sh
printf 'Flaky perf-smoke timeout\ntype: Bug\narea: harness\npriority: P2\n\nThe timeout reproduces under load; investigate the worker queue.\n' |
  make issue
make next
```

The entire issue document is read from standard input; `make issue` takes no
Make variables. Line 1 is the title (up to 256 characters). An optional second
line has the form `labels: a, b` (only `blocked`), followed by header lines and a blank line and the body. Bodies
are limited to 60,000 characters including the harness fingerprint marker.
Newlines and tabs are allowed; other control characters are refused. After the labels line, `type:` and `parent: #N` lines place the issue in the
planning tree ([planning](planning.md#filing)); `area:`, `source:`, `priority:` and `status:` lines set its fields and status, and `make story` files a Story under a Goal ([planning](planning.md#story)). Every issue is
filed in the tree: its type is Task unless `type:` says otherwise, and it
hangs under `parent: #N` or, when none is given, under the Goal of its `area:`
(`goals` in `gates/issues.json`); without either the command refuses. Priority
and area are fields, not labels; the only optional label is `blocked`. The
harness adds `agent-found`.
Issue commands always target the GitHub repository named by the checkout's
`origin` remote.

Filing computes a fingerprint from the title, ignoring case, punctuation and
repeated whitespace. An open issue is a duplicate only when its title's
recomputed fingerprint matches, its body contains the matching marker, and it
has the `agent-found` label. In that case the harness comments on it instead
of opening another issue. The nightly flaky-test report files through the same
path as a Bug under the Goal of area `ci` (Area ci, Source agent, Priority P2,
Backlog), and finds its open issue by the marker `<!-- flaky: spec and test
title -->` in the body (the project is not part of it), so one test never
gets two issues.

`make next` first lists open pull requests into `dev` with auto-merge armed
when GitHub confirms a merge conflict or the latest carry comment on the
current head refuses `harness/review` (`reship: <reason>`). An older head's refusal,
or a later successful carry, does not appear. This command only reads GitHub.

It then prints the best ready issue of the planning tree and its parents
([selection rules](planning.md#next)). While dev CI is red, ready flaky-test
Bugs come first. Blocked or assigned issues still wait.

## Review follow-ups and nightly triage

Ship files confirmed or disputed review findings as Tasks in the planning tree, one per pull request and side: `Review findings of PR #N (game code)` under the Goal of Area simulation, `(tooling)` under the Goal of Area harness (`gates/issues.json`), Source review-finding, Priority P2, Backlog. Minor findings and nits from blind reviews are unverified suggestions. Ship groups them in one PR comment and leaves them out of the planning tree. Nightly triage files one Task `Nightly failures of <run>` under the Goal of Area ci, Source nightly, when a job failed. For each failed job it names the first failed step with a link to that step's log, then quotes up to five failing tests or errors from the log (`FAIL`, `FAILED`, a Playwright failure or an `error:` line); when GitHub cannot describe the run it keeps the plain `failed` line. A filing failure warns and does not fail ship or nightly; file it by hand with `make issue`.

### Workflow failures

The daily triage job also checks the five latest completed runs of each active GitHub Actions
workflow, even when all nightly jobs passed. Five failures, timeouts or startup failures in
a row open one Task under the CI Goal with links to the runs. Skips and cancellations break
the streak. An open report gets no duplicate or daily comment. Close it once the workflow
recovers. The monitor needs no check runs, but it does need the nightly triage job to start
and GitHub to record the runs. It cannot detect a missing schedule that leaves no run record.

## CI on dev: one tracking issue

Issue #1141 (`dev_ci` in `gates/issues.json`) says whether CI on `dev` is red or green. After a push to `dev` or the daily full run of `ci.yml` ends, the `dev-ci-status` job of `dev-status.yml` runs `make dev-ci-status`. It reads the latest completed push and scheduled runs of `ci.yml` on `dev` (cancelled runs and dispatches say nothing) and edits the issue in place (a green push does not clear a daily run that failed in a job a push to `dev` skips: [CI selection](ci-selection.md#safety-net)), with its title: `CI on dev: red` or `CI on dev: green`. A red body names each failed job the way nightly triage does (the first failed step linked to its log, up to five failing lines), the last green run, and the commits since it; a green body names the run that cleared it. A closed issue reopens when `dev` is red. The static checks of every merge (`dev-checks.yml`, never cancelled by the next merge) have their own part of the issue: when they fail the title is red whatever the other runs say, and the body names the first red merge since a green one, or says that merges in between have no result. The issue never gets a comment per failure and is never closed by the tool; a run whose result the body already states changes nothing. Because it reads the state from GitHub, a job that a newer run replaced, or runs that end out of order, write the same issue.
