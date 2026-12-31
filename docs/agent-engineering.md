# Agent engineering guide

## Ownership

`aoe-core` owns typed identifiers and coordinates. `aoe-scenario` owns seeded
workload definitions. `aoe-simulation` owns deterministic state and spatial
queries. `aoe-protocol` owns wire messages. `aoe-server` owns configuration,
HTTP, WebSocket lifecycle, and clocks. `aoe-harness` runs checks and measurements.
Rendering, assets, QA, and release adapters must consume these boundaries.

Simulation and core code must avoid OS, browser, filesystem, network, and clock
APIs. Keep transport types out of simulation storage. Add golden fixtures
pinning the current wire format for protocol changes and determinism checks
(the same input gives the same output) for simulation changes. When behaviour
changes on purpose, regenerate the affected pins and justify the change in the
PR; a changed replay is never a blocker by itself ([working agreement](../AGENTS.md)).
Performance-sensitive changes require scenario-specific counts and benchmarks,
measured against the scale ladder of #1587.

## Workflow

Use Dockerized Make targets. Before committing, run `make hooks-install`,
`make hooks-check`, `make fmt-check` and `make structure-check`, then ship. CI
runs every suite on the pull request, so finished work never waits for local
tests. A focused test helps while you write, for example,

```sh
make test-harness-focused HARNESS_TEST_FILTER=agents::
make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-simulation AOE_NATIVE_TEST_FILTER='test(navy::)'
```

CI runs the broad suites. See [testing](testing.md) and [local gates](local-gates.md).
A coordinator can lend a whole suite with `make lease AOE_LEASE_TARGET=<target>`.
`make load-status` shows resources. A busy pool returns 75 and low memory
returns 76. Work on something else while the machine is busy.

[Ship](shipping.md) and report the exact revision, commands, results,
working tree status, CI evidence and what remains unverified.

When adding a field to `gates/registry.json`, land its reader first. The
judge built from `dev` rejects unknown fields.
