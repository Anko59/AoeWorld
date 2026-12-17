# Upgrade an older save

Use the offline upgrader for saves written by one of these dev builds. It reads
the envelope version at the start of the `.save` and picks the writer itself.

| Save | Snapshot | Writer revision |
| ---- | -------- | --------------- |
| 47 | 53 | `ab7a1af338791e56b86646c27713bd17cfab535d` |
| 52 | 58 | `0b58ffc84790ce5987d74d5003007f4796252eae` |
| 62 | 77 | `f061715fd499899562665eecb0838007f863f454` |

Run it from the checkout you intend to play. A full Git checkout is needed to
build the pinned exporter the first time.

Copy the `.save`, its JSON listing card, and its `.statistics` directory into
the ignored `.cache/` directory. Keep their original names. A save that
references statistics requires its archive.

```sh
make save-upgrade SAVE_UPGRADE_ARGS='--source .cache/save-upgrade/input/MATCH.save \
  --intermediate .cache/save-upgrade/MATCH.cbor \
  --output .cache/save-upgrade/converted'
```

The output directory must be new. It receives the converted save, its card,
and any statistics archive. Keep the three together when copying the result
into the server's map-package `saves/` directory. The server still needs the
original map package and its terrain pages, identified by the card's map hash.
Use **Load Game** to start the match.

For save 62 / snapshot 77 omit `--intermediate`. The pinned exporter writes
a temporary binary file, shifting imported unit codes by one and appending an
empty Spy slot to each civilisation’s built-in unit table. The upgrader checks
both binary round trips and the roster before writing snapshot 78.

For the other versions the first invocation builds an exporter against the pinned source. It reopens
the staged CBOR file and checks that it re-encodes the original save byte for byte.
Later invocations reuse the intermediate and check it against the original
file and card. Use a fresh output directory when rerunning the import from a
newer checkout.

The import checks that the current types retain every exported field and
sequence. Save 52 gains empty Navy and chat checkpoints, as does save 47.
Allied relic victory starts disabled for every seat. An active countdown or
completed relic victory keeps its original leader as the sole victor.
Save 47 also reconstructs unfinished foundation costs for cancellation
refunds. Flares, civilisation price effects, and native blast and accuracy
settings start with their current new-game defaults.
The loader still accepts only the native save version for its build.
When a format change adds a field, add it to the migration in
`crates/harness/src/save_upgrade/import.rs`. To support a newer source build,
add a row to `SOURCES` in `save_upgrade/mod.rs` with that revision's
`legacy/vNN/dependencies.patch` (it adds `ciborium` and `blake3` to the old
server crate), and a branch in `migrate` for the fields added since.

Keep the original, intermediate, output, and terrain data outside Git.
