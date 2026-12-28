# AoeWorld for Claude Code

@AGENTS.md

The rules above are canonical; this file only adds what is specific to Claude
Code. [Agent runtimes](docs/agent-runtimes.md) explains every hook and how
Codex, DeepSeek Harness and pi get the same rules.

For work outside this PR's scope, notice it and don't fix it in this PR. The
main session, testers and implementers may file it with `make issue`; review
findings are filed later by `make ship` (#174). Use `make next` to select an
unblocked task. `make issue` takes a title, optional `labels: a, b` line, a
blank line and the body on standard input.

## What the hooks do

`.claude/settings.json` sends every hook event to `aoe-harness agent-hook`
through `.agents/hooks/harness.sh`. A denial always says what to do instead:
follow it rather than rephrasing the command to get past it.

- **Every Bash, Edit and Write call is judged** by the caller's role. Host
  `cargo`/`npm` are refused (use the Dockerized Make targets), as are hook
  bypasses (`--no-verify`, `git -c`, hook or alias configuration), edits to
  `.git/` or `.cache/agent-hook/`, and merging, approving or pushing
  `dev`/`main`/`release/*`.
- **Edited files** are checked at once against the 500-line and 14-files rules.
- **Stopping** runs check-fast: the static stop-cadence gates that
  `gates/registry.json` selects for the change. Red results come back to you;
  fix them without weakening a test, gate or baseline.

## Shipping

Commit on a feature branch (the pre-commit hook runs `make pre-commit`), then
publish with `make ship SHIP_TITLE=… SHIP_BODY=<description file> SHIP_TIER=<tier>`:
it runs the light preflight gates at that exact commit (CI compiles and tests), records evidence, runs the
tiered [adversarial review](docs/review.md) (choose the tier; `make
review-floor` prints the minimum), renders the two-part description from your
`SHIP_BODY` (see `.github/pull_request_template.md`) with `SHIP_VIDEO`, and only at 7/10 or more, with no confirmed major or critical finding, pushes, opens the
pull request against `dev` and arms auto-merge ([shipping](docs/shipping.md)). Direct `git push` and
`gh pr create` are refused. GitHub merges when the required checks pass; never
merge, approve, or push `dev` or `main`.

## Credentials

API keys and tokens are in the keyring, not in the environment: before saying
you lack a credential, look it up with
`secret-tool lookup service codex-api name <VARIABLE>` and set it only for the
command that needs it ([credentials](docs/credentials.md)). Never print it.

## Roles

Delegate test-first work to the agents in `.claude/agents/`: `tester` writes
failing tests only, `implementer` writes production code only, `reviewer` only
reads. They never commit or push; the duel driver commits each step and the main session reviews and ships.
Built-in read-only agents (`Explore`, `Plan`) are held to the reviewer's rules.
Any other agent works freely outside the protected classes (harness, gates,
baselines, `.claude/`, instructions), which only the main session edits.

## Threat model

The rules catch what coding agents realistically do: skipped steps, shortcuts,
weakened tests, edits outside their role and honest mistakes; such an escape
through ordinary commands is a bug. A deliberate, contrived attack built to
defeat a rule, by any agent, is a documented limit backstopped by the Git hooks,
the adversarial review and CI: `dev` merges only when both the `required` CI check
and the `harness/review` status pass, and no session merges. The policy reads shell text and the files commands name,
never the code an interpreter runs.
