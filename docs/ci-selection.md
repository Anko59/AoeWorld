# CI selection

[ci.yml](../.github/workflows/ci.yml) contains the path filters and the result check.
The filter compares GitHub's test merge with its first parent, the PR base.
Git lists both sides of renames, including deletions, with NUL separators.
A failed checkout, wrong parent or failed diff fails the filter. Unknown paths,
workflow changes and an empty diff run all ordinary checks.

| Change | PR jobs after the shared harness build |
|---|---|
| Markdown under docs, README, license | Light static checks |
| Harness and agent tooling | Checks and unit tests |
| Web, browser tests or browser/night | Light checks, unit tests, browser tooling and e2e |
| Server, SDK or AI | Checks, unit tests and e2e |
| Engine, client, rendering, browser configuration, test runners, shared or unknown | Checks, unit tests, browser tooling, WASM and e2e |

A mixed change takes the union. Server, engine, SDK, AI and shared changes run the Python
binding tests against the local server. The optimized WASM build and lint run in parallel
for engine, client and shared changes. The unit leg uses the same affected-crate calculation
as local tests with the base SHA. If it cannot narrow the workspace it tests everything.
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

Across 600 merges from 15 to 28 December 2026, 599 final heads had a successful
PR workflow. For the 591 with that success and a recorded auto-merge timestamp,
the time from the later of run completion and arming to merge was three seconds
in the median and seven at most. Run completion is a proxy for the required check.
Cancelled runs on earlier heads and review time are outside that interval. Among the
longest waits before arming, [#2099](https://github.com/Anko59/AoeWorld/pull/2099)
and [#2871](https://github.com/Anko59/AoeWorld/pull/2871) returned to draft for new
heads. [#2864](https://github.com/Anko59/AoeWorld/pull/2864) spent most of its
two days in draft. No merged head in the sample lacked a PR run.
