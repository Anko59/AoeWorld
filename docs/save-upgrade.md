# Upgrade a snapshot 78 or 81 save

This one-time offline conversion writes snapshot 82 in save envelope 62.
The game accepts only its current format.

Copy the original `.save`, its JSON listing card and its `.statistics`
directory into the ignored `.cache/save-upgrade/input/` directory.
Keep their original names. A snapshot 78 save also needs the civilisation pack
(`civilisations.json`) the game was built from; a snapshot 81 save does not.
From a committed checkout run

```sh
make save-upgrade SAVE_UPGRADE_ARGS='--source .cache/save-upgrade/input/MATCH.save --output .cache/save-upgrade/converted'
```

(add `--pack .cache/save-upgrade/input/civilisations.json` for snapshot 78).

The output directory must be new. It receives the converted save, its card
and any statistics archive. Keep the three together when copying the result
into the server's map-package `saves/` directory. The server still needs the
original map package and terrain pages identified by the card's map hash.
Use **Load Game** to start the match.

The command reads the snapshot version from the save's envelope and builds a
temporary exporter from the current Git HEAD. Only this isolated build changes
serialization. Six council seats were inserted after the last built-in unit
(Palace, #1973), so every imported unit code moves up by six (imported land
from 73, naval from 393). The exporter writes each unit kind, each civilisation's
built-in unit rows (six empty rows are added) and each unit's victim tally at
its new place. For a snapshot 78 save the fields added since (wildlife grazing
state, imported units' DAT class) are skipped when reading and take their
fresh-restore values; the class then comes from the pack. The command checks
binary round trips, listing counts and referenced statistics segments before
publishing the new directory. For a snapshot 81 save it also checks that every
unit and queued unit of the converted world is the original unit at its new code.

The shift is written for exactly the roster of 73 built-in and 417 total unit
codes: the exporter refuses to build against any other roster, so a later
unit insertion needs its own conversion.

Keep the saves, statistics and terrain outside Git.
