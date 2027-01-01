# Upgrade an older save

This offline conversion reads every snapshot from 82 on in save envelope 62 and writes
the current snapshot.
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

The conversion reads the world type by type. It gives each field added since
its empty value (war camps, orders to raise an army, the wood bill of a
building and of a player, who works for whom, the Captain’s river orders) and moves the codes of imported units up when built-in
kinds were added before them. In `save_upgrade/import/older.rs`, `NEW_FIELDS`
lists the missing fields. Imported units follow the last built-in kind in
the source and move to the end of the current built-in roster. Snapshot 83 only added cases after what 82
could hold and needs none. Farms keep the size they were laid in.
The command checks that the converted save is exactly as long as the original
plus additions and minus removals, its listing counts and its statistics segments before
publishing the new directory.
In a snapshot 82 save a worker or fighter starts its current trip or approach
again, as on every load before snapshot 83.

An older save (snapshot 78 or 81) first needs the conversion at commit
`b6efc423f`, which writes snapshot 82.

Keep the saves, statistics and terrain outside Git.

Snapshot 97 already has Kings. The converter keeps them and moves only imported
unit codes. Saves from before 98 start without Ranger patrols or intelligence.
The converter clears the old one-time Spies research and refunds queued Spies
orders because they had no target Kings. Order the service again in the loaded
game. Bridges founded before snapshot 101 remain stone.
Saves from before 99 have no recorded first meetings.
Before snapshot 102, each resource starts at a peak of its saved balance with
a 10% reserve. Existing town orders keep player authority. The converter drops
the Vassal’s obsolete local delivery counts and keeps the district ledger.

Saves from before snapshot 115 lack wildlife populations by area. Their living wild
animals are counted into them, and pending herd births are dropped.
Herds from before snapshot 105 are of one species. A carcass keeps its
started fraction of food, now counted in thousandths, which loses under one
food.
