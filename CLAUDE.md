# AoeWorld for Claude Code

@AGENTS.md

The [shared hooks](docs/agent-runtimes.md) check commands and file edits.
At stop, fix any failed checks reported by check-fast. When delegating,
testers write tests, implementers change production code and reviewers only
read. The main session commits and [ships](docs/shipping.md).

Look up keys with `secret-tool lookup service codex-api name <VARIABLE>`
inside the command that needs the value. Never echo a credential.
