# CI selection

[CI](../.github/workflows/ci.yml) compares GitHub’s test merge with its first parent, the PR base.
The NUL-separated diff includes both sides of renames. Checkout, parent or diff errors fail the filter.
Both parents must match the pull request. If the event still names an older base after a
conflict, the first parent must match the live branch tip. This runs all ordinary checks
and all native groups without selecting crates. A different head or base fails the filter.
Mixed changes take the union. Empty diffs, unknown paths and workflow changes run all ordinary checks.

| Change | PR checks |
|---|---|
| Markdown under docs, README, license | Light static checks |
| Harness and agent tooling | Checks and unit tests |
| Web, browser tests or browser/night | Light checks, unit tests, browser tooling and e2e |
| `ai/league/` or `ai/tests/` | Checks, unit tests, e2e and `make test-league` once in the lint job |
| Other server, SDK or AI | Checks, unit tests and e2e |
| Engine, client, rendering, browser configuration, test runners, shared or unknown | Checks, unit tests, browser tooling, WASM and e2e |

Web checks start after selection. Other jobs [share the harness build](ci-cache.md).
PRs run and report client and rendering WASM packages separately. Other runs combine them.
[Native tests](testing.md) select affected crates from the base SHA. Broad changes and dev pushes
split them into harness, simulation, SDK with server and AI, and remaining crates. All run doctests, the last also runs smoke.

## Safety net

The required job always checks the filter, shared build and static matrix for success.
Selected jobs must pass and deselected jobs must report skipped. Missing results and cancellations fail.
Manual feature branch runs report all ordinary checks against the head SHA.
Dev pushes add performance, game benchmarks and parser fuzz smoke. GitHub keeps the current and newest pending runs.
Daily runs, main and manual dev validation add coverage, source qualification, exhaustive sweeps and league tests.
Only a [release dispatch](release.md) on dev publishes builds. Per-merge static checks and [daily issues](issues.md) track regressions.

## Auto-merge

Ship posts the review status and arms auto-merge for the reviewed SHA. A replacement head or conflict resolution needs another ship.
Of 50 PRs through #3134, 29 merged after another PR landed during their final wait. No validation reran on the same head.
Of 62 replacements, 23 followed a failing job, five merged dev, three changed parents with the same subject and 31 had other edits.
All 25 disable events accompanied a return to draft. Actions, commits and timelines cannot establish every author’s intent.
