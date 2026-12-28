# AoeWorld working agreement

Read [the engineering guide](docs/agent-engineering.md), then the scoped
`AGENTS.md` for any subsystem you change. Use Dockerized Make targets for
compilation and checks. Keep original game assets outside Git and images, and
recordings outside Git too: attach them with `SHIP_VIDEO`.
The provider-neutral task guides in `skills/` route focused work to the same
canonical documentation and commands. Claude Code, Codex, DeepSeek Harness and pi
are judged by the same hooks; see [agent runtimes](docs/agent-runtimes.md).

Product work: branch, focused tests, `make ship SHIP_ISSUE=<task>`. `make duel` is optional,
for a well-scoped Task or bugfix given to a cheap model. Tests live in test files.

Before committing, run `make hooks-install`, `make hooks-check`, `make fmt-check` and
`make structure-check`. Ship is light; CI compiles and tests: run focused tests yourself when you
changed logic (e.g. `make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-simulation
AOE_NATIVE_TEST_FILTER='test(navy::)'` or `make test-harness-focused
HARNESS_TEST_FILTER=agents::`), and `make lint` or `make perf-wasm-cap` when you want the answer
before CI's. `make ship-watch` (in the background) reports the first failed CI job as soon as it
fails ([local gates](docs/local-gates.md)). Full suites, e2e and performance benchmarks run in CI.
Publish only with `make ship` ([shipping](docs/shipping.md)), with
`SHIP_MODEL=<your model id>` (no runtime tells the harness its model) and
`SHIP_ISSUE=N` when the change is for issue N: they become trailers of the merge commit. Never bypass hooks or reduce a gate/baseline to obtain
a pass. Human-authored text files must stay within 500 lines, and a directory
may directly contain at most 14 code/config files. Place substantive command
logic in Rust, not Make, shell, or workflow YAML.

No backward compatibility before v1.0 (the owner's rule). There are no
players and no data worth keeping: change formats, generators, schemas and
protocols in place, keep exactly one current version, and regenerate local
data instead of migrating it. Do not add legacy or "prior" versions, opt-in
"V2" profiles beside the old path, version-gated branches, or fixtures that
keep a superseded version's output alive; delete such code when you touch it.
A regression pin of the current output, regenerated whenever that output is
changed on purpose, is not such a fixture. Old requirements saying otherwise
(for example in #200) are void.

No rules until there is a very strong reason (the owner's rule, 2026-12-28), above
all for experiments and free-roaming work such as the AI tournament. A new rule
names the harm it prevents and what happened without it; prefer a wall (a
sandbox) to a list of allowed things, and delete a rule that blocks work and
cannot name its reason. The ones that stay: publishing only through review, no
weakened gate or test, no secrets or original assets out, the machine's memory.

Track and justify behaviour changes; never block them for changing replays
(the owner's rule, 2026-11-13). Current gameplay is not a reference to keep:
pathfinding, movement, combat and unit management may change whenever the
result is equal or better. The PR says what changed and why, and regenerates
the affected hashes, checkpoints and goldens. Identical replay hashes are not
a merge requirement; determinism (the same input gives the same output at any
worker count) is. Performance is #1587: the
owner's own games in real time at 10 ticks/s and 30 FPS, up to 2M units on this
machine; 1,000 seats and 10M units stay the ambition after that. Research runs
as [experiments](docs/planning.md#experiments), not as plans.

A change that adds or changes game behaviour names the row of
`gates/benchmark/rows.json` that shows it works at scale, and adds one if none
does: one counter in the game, one line in the file
([recipe](docs/scale/benchmark-rows.md)).

Credentials (API keys, tokens) are in the keyring, never in the repository or
the default environment: look them up with `secret-tool` before concluding you
lack access ([credentials](docs/credentials.md)).

For work outside this PR's scope, notice it and don't fix it in this PR.
The main session, testers and implementers may file it with `make issue`; review
findings are filed later by `make ship` (#174). Use `make next` to select an
unblocked task. `make issue` takes one bounded document on standard input:
title, optional `labels: a, b` line, a blank line, then the body. For example:
`printf 'Follow-up title\n\nFollow-up details\n' | make issue`.

Report the exact revision, commands, results, and limits. Keep the working tree
clean and commit intended changes. Synthetic workloads do not demonstrate
finished RTS performance or dedicated hardware qualification.
