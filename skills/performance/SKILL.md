# Performance changes

Read [performance](../../docs/performance.md) and [benchmark ADR](../../docs/adr/0005-benchmarks.md). Keep workload identities and counts explicit. Use focused tests for touched crates before committing; CI runs `make perf-smoke`, and `make perf-bundle` checks the client bundle size. Use `make perf-baseline-propose` for a reviewable bundle baseline change; never weaken a threshold to obtain a pass.

Record the question, measurement and result in an [experiment](../../docs/planning.md#experiments).
