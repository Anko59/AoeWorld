# Importing Definitive Edition civilisations

For the game menu see [choosing a civilisation](../village-interface.md#choose-a-civilisation).
Use your own installation. Keep the catalogue, reports, art and saves private.
Set `DE_DIR` to the installation directory before importing.

## Check the source

`make assets-de-civ-roster DE_DIR="$DE_DIR"` audits the installed roster.
The report includes the source fingerprint, availability and ordered effects.
This importer covers the Age of Empires II ruleset.

## Use the civilisation rules in a local skirmish

```sh
make assets-de-civilisations
make assets-de-civilisations-art AOE_ASSET_PACK=local-assets/packs/<base-pack-hash>
make dev AOE_ASSET_PACK=local-assets/packs/<base-pack-hash>
```

The import writes `local-assets/civilisations.json` and digest-named PNGs in
`local-assets/civilisation-emblems/`. It reads the full-colour shields from
`widgetui/textures/menu/civs`, plus the standard and Chronicles records, English
civilisation and team bonus descriptions, and each playable tech tree. Keep these files local alongside the sprite pack. The server loads
the catalogue once at startup when the pack is present. Set
`AOE_CIVILISATIONS=0` to run a local game using the generic rules.

Choose a civilisation for yourself and each opponent in Game Setup. A seat
left on Homeland plays a civilisation from near its start on the real map: every
civilisation of the roster first takes the free start nearest its homeland (a few
historical centres each, in `crates/server/src/civilisations/homelands.rs`),
trading places while that brings them nearer home together, then
the seats left go to the nearest homeland, at most six seats a civilisation. A match uses one era's rules: Homeland seats
choose within the named seats' era, or from the standard roster. Saves keep the name, choice and compiled numeric rules. The
scoreboard, diplomacy list and the selected unit or building identify the
civilisation of its owner. The local catalogue supplies emblems, descriptions
and the full technology tree. The gameplay menu uses the saved or newly
compiled rules for its own seat's costs and valid commands.

The server binds the active tree to compact codes in DAT order for each
era. The finished Town Center and its construction object share one order.
The seat catalogue supplies each unit's producers, training times, price,
class, portrait, name, strength and replacement line. A second producer
can train its own actor of the same line. A researched rank keeps the
line's button and replaces earlier ranks on the map, in shelters and in
queues. The Captain uses the same producers and classes as the two menus.

The world stores the roster once per seat. Units carry a 16-bit code.
A seat indexes combatants and production queues when the world loads.
Every code has a census entry. The wire sends occupied entries in code
order. Kill reports and portraits share the same actor keys.

To check the installed pack, run

```sh
make test-native-focused AOE_NATIVE_TEST_PACKAGE=aoe-server \
  AOE_NATIVE_TEST_FILTER='test(civilisations::tests::production::catalogue)'
```

The test walks the available tree nodes and compares the world, command
card, far training list, kill report and SDK. An invented pair of trees
exercises the same path on hosts without the private pack.

Stat commands determine attack, armour, health, range, sight, movement
speed and reload time. Health upgrades preserve damage already taken.
Attacks in flight keep their launcher's researched attack values. The
DAT's starting scout resource selects regional scouts. Direct attacks and
projectile impacts use the participants' signed attack and armour classes
and the target's default armour for absent classes. Projectiles survive a
save and restore.

The art command checks the rule pack's DAT fingerprint, follows the playable
objects' graphic references, and attaches a separate, content-addressed
category to the base pack. It streams native colour and mask cells through
the existing visible-frame cache. Idle, movement, work, attack, death and
decay animations use native timing and up to 16 facings. Long poses sample
a bounded set of source cells and switch on the original cell boundaries.
Imported dimensions and hotspots use the same 1× coordinate space as stock
actors. Directional projectiles select the nearest heading in the isometric
sprite sheet, and untimed arrow sheets use the level-flight pitch. Building
graphics come from the owner's DAT rows for the building's current age, including
architecture-specific annexes, construction, damage, collapse and rubble.
The command card loads imported unit icons from the installed DE DDS sheets
using the DAT's icon indices. The measured overlay includes 4,047 building
bindings and 213 unit icons. Its 241,393 streamed cells use 2,972,229,191
compressed bytes. Rerun the art command after changing the local art catalogue.

Passive effects use the DAT object or class targets. Supported effects cover
villager gathering, including separate rates for farmers, hunters, shepherds
and shore fishers, starting and age-up resources, baseline prices, health,
attack, armour, movement speed, reload and technology availability. Match-start
creation-time commands compose in DAT order for each existing training or
construction site. Construction combines creation time and the builder's work
rate before rounding to the runtime's whole-second recipes. Recognized age
prerequisites also enable supported unit stat modifiers at the corresponding
advance. The simulation keeps damage already taken when a health modifier
takes effect.
Team unit and building sight, supported gather modifiers and creation-time
multipliers apply once per civilisation among the player and their mutual
allies. The runtime recomputes them on alliance changes and match restore.
Creation-time bonuses use the recipient's available unit classes and preserve
fractional seconds in the training queue and foundation work. Production-site
work-rate multipliers apply to both units and technologies queued at the site.
A queued order keeps its duration when diplomacy changes.

Native time commands update the research recipe in DAT order. A bound
research card with zero duration completes automatically once its age and
supported prerequisites are met. It uses the same effects as queued research
and occupies no production slot. A bound unit replacement can also run
directly on an age milestone.

The importer reports effects it cannot apply. A technology in a tree does
not guarantee support for every trigger. See the [effect inventory](de-civ-effects.md)
for coverage and known gaps.

The in-process Rust AI receives the public rules of its own seat when it joins.
It plans with native prices and prerequisites, trains Castle units, and researches
unique technologies supported by the simulation. That includes native upgrades
and timed unique technologies that apply supported stat changes to imported units.
Passive combat and price advantages influence production and research priorities.
Opening workers account for gathering-rate bonuses and can hunt before collecting
berries.

[genieutils-py 0.1.2](https://pypi.org/project/genieutils-py/0.1.2/) read the
local file independently and provided the layout reference. It is LGPLv3
and the full Python object graph used about 1.04 GiB RSS on this file. The
published [genie-dat Rust crate](https://docs.rs/genie-dat/0.1.0/genie_dat/)
targets older formats through HD, and the DE-capable
[Libre:Match Rust format reader](https://github.com/librematch/genie)
is GPLv3. The asset tool uses the existing bounded Rust cursor and inflater,
and adds the current DE table walk without adding a parser dependency. It
indexes native record boundaries and decodes the selected civ-specific unit
rows on demand. A format change requires validating and updating the layout.

## Where the data goes

| Installed source | What it gives us | AoeWorld mapping |
| --- | --- | --- |
| DAT civilisation and unit tables | Slot IDs, icon set, player resources, tree and team effect IDs, unit/class IDs, stats, attack and armour arrays, tasks, build/train locations, projectile IDs, graphic roles | One rule set per player and civilisation. Join on the DAT slot, then use the player's unit row. Generate static cost, HP, movement speed, timing and placement first. Map identities explicitly while the runtime uses fixed `UnitKind` and `BuildingKind`. |
| DAT technology and effect tables | Research prerequisites and required count, location/time, enabled costs, civ scope, effect links, hidden research and ordered operands `(type, A, B, C, D)` | Generate a prerequisite graph and a player-scoped modifier layer. Preserve IDs and command order, including operands that lack a current simulation mapping. |
| DAT connection lists and `resources/_common/dat/CivTechTrees` | Global connection IDs in the DAT plus per-civ availability, ages, trigger-tech IDs and UI edges in JSON | Use the UI graph to classify options and check generated cards. Use DAT commands and prerequisites for actual unlock order. |
| `resources/_common/dat/civilizations.json` and `resources/en/strings/key-value/` | Era, headline unique and elite units, unique techs, localisation IDs and English strings from the main and Chronicles tables | Join metadata by record order with name checks. Use labelled unique nodes for additional variants and buildings. Debug names identify hidden research without a translated label. |
| DAT graphic table and `resources/_common/drs/graphics` | Sprite ID and filename, animation cell timing and directions, mirroring, deltas, particles and projectile art | Extend the DE SLD pipeline and bounded streamed atlases. Retain native roles, hotspots, masks, layers and sampled facings. Verify the DAT IDs against the actual SLD before binding. |

Unit slots frequently exist across multiple civilisations even when only one
can train a particular unit. The playable trees and headline IDs identify the
displayed unique units. Regional units remain available in the tree data.
The dump keeps the full technology and effect tables, the civ resources, and
the raw tree and team commands. It identifies potential hidden bonuses by
civ-owned technology with an effect and no positive research location, and
follows tree commands that enable hidden research or force research.
An eligible hidden record can be a gate or an unused row. Prerequisites,
availability and runtime triggers decide when it fires. Some abilities are
expressed in baseline unit variants or starting resource slots and have no
separate effect record.
