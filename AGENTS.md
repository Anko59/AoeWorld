# AoeWorld working agreement

Make the owner's games playable at 10 ticks/s and 30 FPS, up to 2 million
units on this machine (#1587). The longer goal is 1,000 seats and 10 million
units. Use real games to judge play and the [benchmark rows](docs/scale/benchmark-rows.md)
to show how a change scales. Name the row in the PR and add one when needed.

Read [engineering](docs/agent-engineering.md) and the scoped `AGENTS.md`.
Choose the method. Go straight to code when the answer is clear. Otherwise
run an [experiment](docs/planning.md#experiments). Prefer a sandbox for
experiments. Before adding a rule, explain the harm and where it happened.

- Use one current format before v1.0. Regenerate local data and current pins.
  Explain deliberate behaviour changes. The same input must give the same
  output at every worker count. Replays can change as play improves.
- Keep original game assets out of Git and images. Keep recordings out of Git
  and attach them with `SHIP_VIDEO`. Use the [keyring](docs/credentials.md)
  for credentials. Never print them.
- Use Dockerized Make targets. Never bypass hooks or weaken a gate, test or
  baseline to obtain a pass. Put command logic in Rust and tests in test files.
  Keep authored text files within 500 lines and directories within 14 code/config files.
- Keep unrelated work separate. `make next` lists open issues by priority.
  The main session, testers and implementers can file an [issue](docs/issues.md).
- Commit on a feature branch. Before committing run `make hooks-install`,
  `make hooks-check`, `make fmt-check` and `make structure-check`. Then ship.
  CI tests every pull request, so finished work never waits for local tests.
  Publish only with [make ship](docs/shipping.md), setting `SHIP_MODEL` to
  your model ID. Fill in [the PR template](.github/pull_request_template.md).
  Use `SHIP_ISSUE` or a line `Closes #N` for completed work.
  A line `Refs #N` keeps that issue open.
  GitHub merges after review and CI. Never merge, approve, or push protected branches.
- Report the exact revision, commands, results, dirty files and limits of the
  evidence. Keep the working tree clean.
