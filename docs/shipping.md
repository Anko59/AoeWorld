# Shipping

Commit on a clean feature branch. Run the [local checks](agent-engineering.md#workflow)
and copy [the template](../.github/pull_request_template.md) outside the checkout.

```sh
make ship SHIP_TITLE='Describe the change' SHIP_BODY=/tmp/change.md SHIP_MODEL="$MODEL"
make ship-watch
```

- A standalone `Closes #123` or `SHIP_ISSUE=123,456` requests closure on merge.
  A standalone `Refs #123` keeps that issue open even if also listed for closure.
  Use ordinary mentions for context. Leave SHIP_ISSUE unset for ongoing work.
  Before review, ship lists each requested closure and how to keep it open.
  `make describe-check` shows the same preview.
- Add `SHIP_VIDEO=/absolute/path/play.webm` to attach a recording. Use MP4,
  MOV or WebM, with letters, digits, dots, underscores or hyphens in the filename.
  Keep private inputs and recordings out of Git. If GitHub refuses an upload,
  ship warns and continues. Check the PR and attach the clip manually.
- For a visual change without a film, add its screenshots with
  `SHIP_PICTURES="/absolute/path/wood-before-after.png ..."` (PNG or JPEG, separated
  by spaces). The file name becomes the caption on the Changes page. Give them again
  when you ship again. A change to the drawing code is refused without a film or
  pictures: the owner looks for it on the Changes page (#3241 came without). Set
  `SHIP_PICTURES=none` when the player sees no difference.
- Use `make describe-check` with the same arguments to validate the title,
  description and media. Use `make review` for [review](review.md) alone.
- `make ship SHIP_DRAFT=1` publishes a reviewed draft. When changing the
  publisher itself, use `SHIP_DRAFT=checkout` to try the checkout's build
  on a branch you trust. To request auto-merge, run
  `make ship` again without SHIP_DRAFT. The judge from origin/dev reviews
  the commit, sets `harness/review` and requests squash auto-merge into dev.
  GitHub also requires `required` to pass.

The [reviewer](../crates/harness/src/review/rules.md) reads the whole change
once. A second session checks every finding that would block, and one it
refutes becomes minor. After a failed review, commit the fixes and ship again.
The next review checks those findings and reads only what you added. After
three such checks, split the change. A change that passed is not reviewed
again until you add to it.

If a push fails, inspect the remote branch. After a deliberate history
rewrite, verify the tip of origin/your-branch before using `SHIP_FORCE=1`.
It leases exactly that tip. Handle conflicts on the branch and ship again.
See [CI failures](post-push.md).

## The pull request description

Run `make level-floor` for the minimum level, including uncommitted changes.
Set the level on the first line. Only added lines count toward size thresholds.
The [level definitions](../gates/levels.json) also account for the paths changed.

| Level | Optional video | Metrics |
|---|---|---|
| low | None | Line changes and totals |
| medium | Up to 60 seconds | Standard |
| high | Up to 120 seconds with narration | Extended |
| max | Up to 300 seconds with narration | Full |

- Under `## Why`, give one quote, link, screenshot or measured result and up
  to two lines explaining the need.
- Under `## What`, use one or two lines. Ship puts the video and pictures here.
- Under `## For AI`, explain checks, decisions and limits. Include the benchmark
  row for gameplay and any issue directives. Optional `game-score:` and
  `game-score-count:` lines pass through to the published description.

Ship adds How with the review grade, summary and a table comparing the merge
base and the reviewed commit. Higher levels add tests by layer, comment
density, dependencies, unsafe code, files near the line limit and any available
build or performance measurements. Gate time sums the timed phases of the
pre-push checks. For AI also shows the level, recent distribution
(`make level-stats`), gate evidence and the full review.
See [delivery data](post-push.md#delivery-data) for the site's inputs.
