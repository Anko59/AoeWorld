# Upgrade a snapshot 77 save

This one-time offline conversion writes snapshot 78 in save envelope 62.
The game accepts only its current format.

Copy the original `.save`, its JSON listing card and its `.statistics`
directory into the ignored `.cache/save-upgrade/input/` directory.
Keep their original names. From a committed checkout run

```sh
make save-upgrade SAVE_UPGRADE_ARGS='--source .cache/save-upgrade/input/MATCH.save --output .cache/save-upgrade/converted'
```

The output directory must be new. It receives the converted save, its card
and any statistics archive. Keep the three together when copying the result
into the server's map-package `saves/` directory. The server still needs the
original map package and terrain pages identified by the card's map hash.
Use **Load Game** to start the match.

The command builds a temporary writer from the current Git HEAD. Only this
isolated build changes serialization. Inserting Spy before imported units
moves their codes by one, including raw victim codes in combat tallies.
Each civilisation gains an empty built-in unit slot. The command checks
binary round trips, unit codes, listing counts and referenced statistics
segments before publishing the new directory.

Keep the saves, statistics and terrain outside Git.
