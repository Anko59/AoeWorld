# Upgrade a snapshot 82 save

This offline conversion writes snapshot 83 in save envelope 62.
The game accepts only its current format.

Copy the original `.save`, its JSON listing card and its `.statistics`
directory into the ignored `.cache/save-upgrade/input/` directory.
Keep their original names. Then run

```sh
make save-upgrade SAVE_UPGRADE_ARGS='--source .cache/save-upgrade/input/MATCH.save --output .cache/save-upgrade/converted'
```

The output directory must be new. It receives the converted save, its card
and any statistics archive. Keep the three together when copying the result
into the server's map-package `saves/` directory. The server still needs the
original map package and terrain pages identified by the card's map hash.
Use **Load Game** to start the match.

Snapshot 83 added kinds of saved work (a load under way, a fight under way) and
the soldiers sharing a place. All of them come after what snapshot 82 could
hold, so the current types read an old save unchanged and only its version
number moves. The command checks that the save writes back the bytes it was
read from, its listing counts and its statistics segments before publishing the
new directory. A worker or fighter starts its current trip or approach again,
as on every load before snapshot 83.

An older save (snapshot 78 or 81) first needs the conversion at commit
`b6efc423f`, which writes snapshot 82.

Keep the saves, statistics and terrain outside Git.
