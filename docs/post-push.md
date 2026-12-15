# After the push

`make ship` first pushes a draft into `dev` for CI alongside review. Approval
posts the review status, marks it ready and arms auto-merge. Two pieces keep
`harness/review` valid while the pull request waits for CI and `dev` moves; the
workflow `.github/workflows/post-push.yml` only decides when the carry runs, the
logic is in `crates/harness/src/ship/postpush/`.

`dev` does not require branches to be up to date (since 2026-10-19): a green
pull request merges as it is, and nothing updates a waiting pull request with
`dev` (the updater that did was removed on 2026-11-30: it took a runner for
about 2.5 minutes on every push to `dev` and did nothing). The code changes no
repository setting, branch protection or ruleset.

## 1. The marker

When `make ship` (or `make review-pr`) posts `harness/review` into `dev`, it
also writes a pull request comment that starts with the hidden line
`<!-- aoe-harness:review-marker -->`, then one JSON comment line: the approved
`head`, its own-patch `patch` identity (SHA-256 of the exact changed bytes
against the base, as `review/reuse.rs` computes it, recomputed from Git), the
review `policy` fingerprint (`Report::policy_fingerprint_at`), `tier` and
`grade`. The next passing review edits that comment in place; if it cannot,
it adds one. A comment, not the status description: a description holds 140 characters and
the two fingerprints are 128. A marker that cannot be written is a warning;
the ship still succeeds, only a later update will not carry the review.

Only a marker from `OWNER`, `MEMBER` or `COLLABORATOR` counts, the newest one:
anyone can comment on a pull request, and a forged marker would let a changed
patch through.

### Delivery data

The same comment ends with one more hidden line, `<!-- aoe-delivery {…} -->`,
that the site's collector reads (`postpush/delivery.rs`). From the stored
reviews of the branch (reuse reports excluded) it holds the published review's
`tier`, `grade` and `closing`, the number of `reviews` that ran, their `rounds`
and `review_seconds` added up, `reships` (reviewed heads after the first: each
is a `make ship` after a fix) and `first_review` (Unix seconds). Time from
opening to merge is not there: the merge comes later, so the collector reads it
from GitHub. A ship also records its `contributor` (below); `make review-pr` has
none.

The site stores `review_yield` in `data/pulls.jsonl` on `site-data`. Each
non-reused review includes its start time, tier, panel, closing flag, completion
and pass result. Clean reviews have an empty findings list. Each defect has
one severity (the highest in its cluster), status, blocking and test-integrity
flags, and the persona and round of each report. Count distinct personas per
defect to identify sole reporters. Exclude `carried` (an earlier finding) and
`unknown` from new credit. Claims, paths and reviewer prose stay out of this
record. If the escaped delivery JSON exceeds 60,000 bytes, `review_yield`
is null and the totals remain. History covers the branch reports available
on the shipping machine.

On a ship into `dev`, auto-merge gets the squash commit body: the branch's
messages as GitHub writes them (one commit: its body; several: `* ` items), then
the trailers `Agent-Session`, `Agent-Runtime`, `Agent-Model`, `Lane` and, with
`SHIP_ISSUE=N`, `Issue: #N`. The runtime and session come from the runtime's own
markers: `CLAUDECODE` with `CLAUDE_CODE_SESSION_ID`, `CODEX_THREAD_ID`, and
`PI_CODING_AGENT` (pi names no session). No runtime puts its model in the environment: `SHIP_MODEL` gives it, and when it is unset a Claude Code
session's model is read from its own transcript (the newest `<session>.jsonl` under the Mac's
`~/.claude/projects`, which `colima.sh` names in `AOE_CLAUDE_PROJECTS`; only the last 1 MiB is read);
a model still unknown makes `make ship` print a warning; `SHIP_AGENT` and `SHIP_SESSION` override the others (a
human ships with `SHIP_AGENT=human`). A missing value reads `unknown`. `Lane` is
`standard` until the lane classifier exists. A bad `SHIP_ISSUE` stops the ship
before anything runs.

## 2. Carrying `harness/review` (`make carry-review`)

On `pull_request_target` `synchronize` into `dev`, with `CARRY_PR=<number>`. The
event is `pull_request_target` so that the workflow and the harness come from
`dev`: the pull request's head is fetched as Git data (`refs/pull/N/head`) and
none of its code runs. The command computes the head's own-patch identity against
the current `dev` and the review policy fingerprint at `dev`, with the marker's
tier. If both equal the marker's, it posts `harness/review` = success on the
new head, "carried from <sha12>: patch and policy unchanged". Draft PRs are skipped
without a status or carry comment. Otherwise it posts
nothing and writes one comment saying which: `patch changed`, `policy changed`
or `no review marker`. A successful carry also comments on the updated head, so
`make next` can show open PRs into dev with auto-merge armed whose latest carry
comment on their current head is a refusal, first, as `reship: <reason>`.
Comments on older heads do not count. It never posts success for a head whose own patch
differs. This is the rule of the local re-check carry (#367) and of the
unchanged-patch reuse (#386), run where the update happens. Token: `statuses:
write` and `pull-requests: write`.

## 3. The `required` status of a dispatched run

A `ci.yml` run started by hand (`workflow_dispatch`) on a pull request branch
selects its gates against the merge base of the head with `origin/dev`, with the
`pr` cadence, just like a pull request. Dispatches on `dev`/`main` and other
events without a base select all gates; an unavailable comparison also selects
all.

[GitHub does not evaluate dispatch-run workflow-job checks for pull requests](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks#checks-from-some-workflow-jobs-are-not-evaluated).
The `required` job therefore finishes every dispatch with `make ci-dispatch-status`:
it posts a commit status named `required` on `GITHUB_SHA`, using the workflow's
`GITHUB_TOKEN` and the GitHub Actions app. Only this job gets `statuses: write`.
The status is success only when the aggregate job succeeded, otherwise failure,
and links to the workflow run. The command refuses other events, execution
outside GitHub Actions, and the `dev`/`main` refs.

Before every push, including without SHIP_FORCE and with an unchanged dev, ship fetches the branch again. If its only additions since
the ship's starting head are two-parent merges committed by `GitHub
<noreply@github.com>`, each with a dev second parent, it prints one line and
leases on the fetched head. A remote holding an earlier push of the same patch
also becomes the lease base: compare stable per-commit patch IDs and authors
against the current dev, in order, skipping GitHub merges of dev. The remote
sequence must equal the evidenced push commit's sequence or be its prefix,
including with `SHIP_FORCE=1`. The checkout's mutable HEAD never supplies this
comparison: it may have advanced while this ship waited for the lock. A remote
with more patches than the pushed commit refuses. Extra, reordered,
modified or foreign-author commits refuse; empty commits without a patch ID
are not inferred to be our own. Ship prints
`ship: origin/<branch> held an earlier push of the same patch; replacing it`.
Other remote changes refuse the push; the lease
still rejects a push that races this final fetch. These validation fetches
disable remote-tracking updates, so a refused attempt cannot authorize the
same overwrite on an unchanged retry. Without force, ordinary fast-forwards
remain allowed.

Ship's CI summary says `CI: queued (run N)` when a visible run has no jobs,
and `CI: not started yet` when no run for the pushed head is visible. A failed
workflow still reports failure even when its jobs are unavailable.

## What only GitHub can show

The commands are tested against stubbed `gh` and real Git (`cargo test`, the
`ship::postpush` tests). After merge, on a real pull request: that
`pull_request_target` runs from `dev`, the workflow token and permissions suffice,
that the explicit dispatch commit status is accepted as `required` from the
Actions app, and that the carried status is accepted for `harness/review`.

The dispatched status satisfying branch protection is verified only after merge
on a real pull request; local stub tests do not verify that GitHub behavior.
