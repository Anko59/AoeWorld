# Local gates

Owner, 2026-11-30: "I am limited by ram and cpu on the machine where my agents run. I want you to
limit what agents run locally and run more on the CI." and "I want faster delivery overall, not
just CI."

Several agents work at once on one Mac. Every container a gate starts takes memory and processor
there, and CI runs the same gates again on GitHub's runners, where a pull request merges only when
`required` is green. So a gate that compiles or tests runs in CI only; the Mac keeps what compiles
nothing and what only the Mac can do.

**Ship is light; CI compiles and tests. Run focused tests yourself when you changed logic.**
`make lint`, `make deny`, `make build-wasm`, `make perf-wasm-cap`, `make test-unit` and every
focused test stay available by hand; only the automatic cadences shrank.

## What runs where

| Cadence | Runs locally (Mac) | Runs in CI on the pull request |
|---|---|---|
| edit hook (after each file edit) | UTF-8, 500 lines, 14 files per directory, in the judge process: no container | not applicable |
| stop hook (`check-fast`) | `fmt-check`, `structure-check`, `architecture-check`, `docs-check`, `browser-check` (browser changes only) | all of them, and the rest |
| commit hook (`make pre-commit`) | the same checks on the staged index: nothing compiles | `static (checks)` compiles with clippy and the wasm check |
| `make ship` preflight | the stop hook's checks plus `check-fixtures-report` (local packages CI does not have) | `static (checks)`: clippy (`lint`), `deny`, `build-wasm`; `static (unit)`: `test-unit`, `perf-smoke`; `target-performance`: `perf-bundle`, the wasm size cap |
| pre-push (without ship evidence) | `make preflight-light` | the same |
| ship's review | the adversarial review and signing, which need the Mac | `harness/review` status |
| what ship starts beside the review | nothing: the playtest child (its `make playtest` target never existed) is removed, and the game score moved to CI | the game score, in the performance comment CI writes on the pull request |

`make preflight` (everything, by hand) and `make preflight-checks` / `preflight-unit` are CI's two
legs: an agent may run them, no hook does.

## Which build runs a light gate

`make fmt`, `fmt-check`, `structure-check`, `architecture-check`, `docs-check`, `check-fixtures-report`,
`hooks-install`, `hooks-check`, `pre-commit`, `pre-push` and `preflight-light` run the judge that `.agents/hooks/harness.sh` builds from
origin/dev (`harness.sh program` prints it, building it if missing). Every worktree shares it, so a
change to a game crate rebuilds nothing before these checks: each takes under a second plus its own
work, instead of 40 to 55 seconds and 3 GB to rebuild the harness first. The judge itself is built
at most once per change of dev's compiled inputs, and not at all when only the game changed (26 builds in 4.4 days on this Mac: median 51 s, p90 74 s).

The pre-push hook checks ship evidence with the same judge as the light gates. Missing or
rejected evidence still runs the light preflight. If the branch is behind origin/dev on the
harness, gates, hook launcher or Make files, the launcher takes a kept judge built from the same
rules as the branch's merge base. Without one, or without a merge base, it falls back to the
checkout's build. A change to `gates/benchmark/rows.json` alone
needs no fallback because the architecture check reads the rows from the checkout.

CI, and any run with `AOE_BRANCH_GATES=1`, run this checkout's own build (`cargo run -p aoe-harness`).
The trade: a branch that changes a gate's own code (a structure limit, the architecture rules, the
docs-check or the generated `docs/gates.md`) is judged locally by dev's version and in CI by its
own. Run the gate with `AOE_BRANCH_GATES=1 make <gate>` to test the branch's version. A gate the
branch adds is unknown to dev's judge until the branch merges.

Before timing `check-fixtures-report`, ship runs `make fixtures-loader`. It
starts the same judge with `check-fixtures --help` so a cold build gets its
own 600 seconds. A failed preparation stops the report. The game loaders
still have 120 seconds for the actual files.

## Data pins

`make docs-check` also runs the data pins (`crates/harness/src/gates/pins`): checks that read only
tracked files and repository data and compile nothing, about a second. They were harness unit
tests, which failed in CI after 20 minutes and about 170 runner-minutes. Now they fail in the
stop hook, the commit hook and `make preflight-light`, with the entry to add or edit:

- every tracked path has a rule in `gates/ci-rules.json`;
- every `*.spec.ts` under `browser/tests` is in exactly one tier of `gates/e2e-tiers.json`, and
  every listed path exists;
- every job of `gates/registry.json` is a job of `ci.yml` that `required` waits for, and the
  nightly cadence lists the gates `nightly.yml` runs.

The judge reads the rules, the tiers and the workflows from the checkout at run time and embeds
none of them, so a branch that adds a file with its rule passes under dev's judge. The harness unit
tests still call the same functions.

## The failure loop

A compile, lint or dependency error now shows in CI. `make ship` pushes a draft before the review,
so CI runs beside it. Run `make ship-watch` in the background after the ship: it reads CI of HEAD
every 20 seconds and ends at the first failed job, naming the job, its failed step and up to 40
lines from the job log when available. It reads the completed job directly while other jobs
still run and ends the excerpt at the process error when present, before artifact uploads. It ends green when every job passed. Ship itself
reads CI once at its end and prints this command.

## The trade

See the pull request that introduced this page for the measurements. A clippy, wasm or `deny`
error used to stop `make ship` before the push; it now arrives from CI's `static (checks)` leg,
about 8 to 9 minutes after the push (2.5 minutes of `select`, then 5 to 6.5 minutes), and a unit
failure from `static (unit)` 19 to 22 minutes after it. A green change reaches the push minutes
earlier and the Mac carries less.
