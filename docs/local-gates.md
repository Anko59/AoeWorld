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
| `make ship` preflight | the stop hook's checks plus `check-fixtures-report` (local packages CI does not have) | `static (checks)`: clippy (`lint`), `deny`, `build-wasm`; `static (unit)`: `test-unit`, `perf-smoke`; `target-performance`: `perf-ci` with the wasm size cap |
| pre-push (without ship evidence) | `make preflight-light` | the same |
| ship's review | the adversarial review and signing, which need the Mac | `harness/review` status |
| what ship starts beside the review | nothing: the playtest child (its `make playtest` target never existed) is removed, and the game score moved to CI | the game score, in the performance comment CI writes on the pull request |

`make preflight` (everything, by hand) and `make preflight-checks` / `preflight-unit` are CI's two
legs: an agent may run them, no hook does.

## Which build runs a light gate

`make fmt-check`, `structure-check`, `architecture-check`, `docs-check`, `check-fixtures-report`,
`pre-commit` and `preflight-light` run the judge that `.agents/hooks/harness.sh` builds from
origin/dev (`harness.sh path` prints it, building it if missing). Every worktree shares it, so a
change to a game crate rebuilds nothing before these checks: each takes under a second plus its own
work, instead of 40 to 55 seconds and 3 GB to rebuild the harness first. The judge itself is built
once per change of dev's compiled inputs (26 builds in 4.4 days on this Mac: median 51 s, p90 74 s).

CI, and any run with `AOE_BRANCH_GATES=1`, run this checkout's own build (`cargo run -p aoe-harness`).
The trade: a branch that changes a gate's own code (a structure limit, the architecture rules, the
docs-check or the generated `docs/gates.md`) is judged locally by dev's version and in CI by its
own. Run the gate with `AOE_BRANCH_GATES=1 make <gate>` to test the branch's version. A gate the
branch adds is unknown to dev's judge until the branch merges.

## The failure loop

A compile, lint or dependency error now shows in CI. `make ship` pushes a draft before the review,
so CI runs beside it. Run `make ship-watch` in the background after the ship: it reads CI of HEAD
every 20 seconds and ends at the first failed job, naming the job, its failed step and the last 40
lines of its log, while the other jobs still run. It ends green when every job passed. Ship itself
reads CI once at its end and prints this command.

## The trade

See the pull request that introduced this page for the measurements. A clippy, wasm or `deny`
error used to stop `make ship` before the push; it now arrives from CI's `static (checks)` leg,
about 8 to 9 minutes after the push (2.5 minutes of `select`, then 5 to 6.5 minutes), and a unit
failure from `static (unit)` 19 to 22 minutes after it. A green change reaches the push minutes
earlier and the Mac carries less.
