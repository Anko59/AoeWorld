# Rust AI changes

`aoe-ai` plays through the SDK's fog-filtered `World` only and sends ordinary
`Order`s. Keep tunables in `config.rs` and decisions deterministic with ordered
maps and sets, no clocks and randomness seeded from the world. Cover each
behaviour in `src/tests/`. Run focused tests with
`make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-ai AOE_NATIVE_TEST_FILTER='test(<module>::)'`.
