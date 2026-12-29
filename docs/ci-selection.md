# CI selection

[ci.yml](../.github/workflows/ci.yml) contains the path filters and the result check.
The filter compares GitHub's test merge with its first parent, the PR base.
Git lists both sides of renames, including deletions, with NUL separators.
A failed checkout, wrong parent or failed diff fails the filter. Unknown paths,
workflow changes and an empty diff run all ordinary checks.

| Change | PR checks |
|---|---|
| Markdown under docs, README, license | Light static checks |
| Harness and agent tooling | Checks and unit tests |
| Web, browser tests or browser/night | Light checks, unit tests, browser tooling and e2e |
| Server, SDK or AI | Checks, unit tests and e2e |
| Engine, client, rendering, browser configuration, test runners, shared or unknown | Checks, unit tests, browser tooling, WASM and e2e |

Browser tooling starts after selection. WASM tests use the shared harness
and run independently of browser tooling. A mixed change takes the union.
Server, engine, SDK, AI and shared changes run Python bindings against the
local server. For engine, client and shared changes the optimized WASM
build and lint run in parallel. Unit tests use the same affected crates as
local tests against the base SHA, falling back to the full workspace.
For broad changes and dev pushes, separate runners take the harness, simulation,
SDK with server and AI, and remaining crates. Each runs its own doctests.
The last group also runs smoke. The daily run tests the workspace together.
See [testing](testing.md) and [cache costs](ci-cache.md).

## Safety net

The required job runs even after failure. The filter, shared build and static matrix
must succeed. Every conditional job must succeed when selected and report skipped
when deselected. A missing output, unexpected skip, failure or cancellation fails
the aggregate. The two decision jobs compile nothing. A manually dispatched
feature branch runs all ordinary checks and reports the result on that SHA.

A push to dev runs all ordinary checks, the performance and game benchmarks
and parser fuzz smoke. GitHub keeps the current run and the newest pending push.
The daily run has its own concurrency group. It adds native coverage, source
qualification, exhaustive sweeps and the Python SDK tests. Those also run for
main and manual validation of dev. Only a [release dispatch](release.md) on dev
publishes a build. The separate per-merge static check still identifies the merge
that broke dev. [Issue tracking](issues.md) keeps a daily-only failure visible.

## Auto-merge

Ship posts the review status for the approved head and arms GitHub auto-merge
with a matching SHA. A replacement head needs its own review. Conflicts require
a resolution and another ship. A workflow cannot safely resolve an arbitrary
source conflict on behalf of the reviewer.

In the 50 PRs ending with #3134, 29 merged after another PR landed during
their final auto-merge wait. No validation reran on the same head. Of 62
replacement heads, 23 followed a failing job, five explicitly merged dev,
three changed parents with the same commit subject and 31 had other edits.
The 25 auto-merge disable events all accompanied a return to draft. A
replacement can have several reasons. These counts use Actions runs,
commit subjects and timeline events, which do not record every author's intent.
