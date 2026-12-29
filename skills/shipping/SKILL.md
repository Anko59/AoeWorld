# Shipping

Read [shipping](../../docs/shipping.md) and [review](../../docs/review.md).
Fill in [the template](../../.github/pull_request_template.md) with the result, proof and limits. Commit after focused tests and the
[local checks](../../docs/agent-engineering.md). Use `make ship` with
`SHIP_TITLE`, `SHIP_BODY`, `SHIP_MODEL` and the issues this merge finishes
in `SHIP_ISSUE`. A standalone `Refs #N` keeps issue N open. Use `make ship-watch` for CI. Address failures on the branch.
