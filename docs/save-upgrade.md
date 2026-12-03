# Upgrade a save from envelope 47

Use the offline upgrader for saves written by the dev build at
`ab7a1af338791e56b86646c27713bd17cfab535d` (save 47, world snapshot 53).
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

The first invocation builds an exporter against the pinned source. It reopens
the staged CBOR file and checks that it re-encodes the original save byte for byte.
Later invocations reuse the intermediate and check it against the original
file and card. Use a fresh output directory when rerunning the import from a
newer checkout.

The import checks that the current types retain every exported field and
sequence. It reconstructs the original cost of unfinished foundations for
cancellation refunds. New civilisation price effects start empty.
When present in the target format, flares, chat, Navy orders, and native
blast and accuracy settings start with their current new-game defaults.
The loader still accepts only the native save version for its build.
If a later format introduces another field, add its migration to
`crates/harness/src/save_upgrade/import.rs` and rerun the import.

Keep the original, intermediate, output, and terrain data outside Git.
