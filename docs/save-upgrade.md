# Upgrade a snapshot 78 save

This one-time offline conversion writes snapshot 80 in save envelope 62.
The game accepts only its current format.

Copy the original `.save`, its JSON listing card and its `.statistics`
directory into the ignored `.cache/save-upgrade/input/` directory, with the
civilisation pack (`civilisations.json`) the game was built from.
Keep their original names. From a committed checkout run

```sh
make save-upgrade SAVE_UPGRADE_ARGS='--source .cache/save-upgrade/input/MATCH.save --output .cache/save-upgrade/converted --pack .cache/save-upgrade/input/civilisations.json'
```

The output directory must be new. It receives the converted save, its card
and any statistics archive. Keep the three together when copying the result
into the server's map-package `saves/` directory. The server still needs the
original map package and terrain pages identified by the card's map hash.
Use **Load Game** to start the match.

The command builds a temporary reader from the current Git HEAD. Only this
isolated build changes deserialization: the fields added since snapshot 78
(wildlife grazing state, imported units' DAT class) are skipped when reading
and take their fresh-restore values. Imported units then get their class
from the pack. The command checks binary round trips, listing counts and
referenced statistics segments before publishing the new directory.

Keep the saves, statistics and terrain outside Git.
