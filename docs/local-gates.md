# Local gates

Before committing, use the [engineering checklist](agent-engineering.md#workflow).
The Git hooks run `make pre-commit` on the index and `make preflight-light`
before a push. Run `make check-fixtures-report` to check private packages
that CI cannot load. Use `make lint` or `make perf-wasm-cap` for early feedback.
See the [registry](gates.md) for individual checks.

Light checks normally use a shared judge built from origin/dev. If a
branch changes a gate, use `AOE_BRANCH_GATES=1 make <gate>` to test that
change locally. CI runs the branch's code. See [CI selection](ci-selection.md)
and [handling failures](post-push.md).
