# Importing Definitive Edition civilisations

The owner asked for a programmatic import of every civilisation, including
hidden bonuses, animations, projectiles, buildings and technologies. This
spike reads the licensed install locally and compares one civilisation with
AoeWorld's generic rules.

## Reproduce the proof

```sh
make assets-de-civ-roster
# Set DE_DIR=/absolute/path/to/AoE2DE for a different install.
```

The command mounts the same `DE_DIR` as `make assets-import-de`, read-only.
It writes `local-assets/de-civ-roster.json` with a source DAT fingerprint, unit
and technology IDs, availability, ordered effects and the Franks comparison. Keep the
report, DAT, strings, artwork and generated packs local. The console prints
table counts. Tests generate an invented DAT in memory.

The measured `VER 8.9` file contains 63 civilisation records (Gaia plus 56
base-game and six Chronicles civilisations), 136,861 populated unit records,
1,510 technologies, 1,500 effects and 20,883 populated graphic records. All
175 unique-unit entries, six unique-building entries and 159 unique-tech
entries in the report resolved English labels on this install.
The scope is the AoE II ruleset in `empires2_x2_p1.dat`. Return of Rome's
AoE I ruleset has its own DAT and a separate roster.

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
queues. The General uses the same producers and classes as the two menus.

The world stores the roster once per seat. Units carry a 16-bit code.
A seat indexes combatants and production queues when the world loads.
Every code has a census entry. The wire sends occupied entries in code
order. Kill reports and portraits share the same actor keys.

The local pack of 62 civilisations has 4,818 available unit and building
entries across its trees. The standard era adds 192 unit IDs and 12
building IDs to the project definitions. Chronicles adds 42 and four.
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

Standard skirmishes place a Town Center for every seat. The importer can
therefore include the DAT's match-start recipe changes that require the
Shadow TC Annex. These include the Goth one-second Loom recipe and several
Town Center prices and construction times. Loom keeps its native gold cost.

Conditional events still need explicit gameplay support, including food
granted for each Town Center completed. Other missing triggers include
special unit abilities, enemy and neutral effects, and modifiers that need
new production or resource mechanics. Coupled work-rate and yield changes
for Maya and Muisca are skipped together. See the
[effect inventory](de-civ-effects.md) for the remaining gaps by mechanic and civilisation.

The in-process Rust AI receives the public rules of its own seat when it joins.
It plans with native prices and prerequisites, trains Castle units, and researches
unique technologies supported by the simulation. That includes native upgrades
and timed unique technologies that apply supported stat changes to imported units.
Passive combat and price advantages influence production and research priorities.
Opening workers account for gathering-rate bonuses and can hunt before collecting
berries. The Python tournament strategy uses the generic planner.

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

## Franks versus generic content

The JSON includes the base Knight, Castle, Throwing Axeman and elite forms,
their referenced projectiles and attack timelines, and three farm technologies
next to the generic rules. Base values and effect operands are separate.

| Check | Finding |
| --- | --- |
| Knight | HP, cost, training time, speed, melee attack and melee/pierce armour match the base `UNIT_COMBAT` row. The native zero range encodes a melee hit where AoeWorld uses one tile. The civ effect for cavalry HP is age-gated and selects four Genie unit classes. The team bonus adds sight and search radius by unit ID. |
| Castle | Cost and build time fit `BUILDING_RULES`. Two age-gated first-cost multipliers compound to reach the final discount before rounding. The DAT also carries the primary arrow, volley fields and native damage classes. |
| Farms and forage | DAT tree commands set three farm technologies' costs and time to zero. Their base rows retain age prerequisites and research locations. Generic `TECH_RULES` has farm effects and paid queues, so the slice needs to verify how the native game completes the free upgrades at each age. The forager bonus targets profession unit IDs and modifies work rate. |
| Unique techs | Chivalry modifies work rate on Stable variants. Ordonnance Companies modifies gold cost for the mounted crossbow line. The generic rules need per-player production and cost modifiers keyed by unit or building IDs. |
| Throwing Axeman | Both forms have six attack entries. The main melee damage uses class 4. Pierce armour uses class 3. Signed amounts, zero-valued class presence, ranged melee hits and class-specific bonus damage need the native damage table. The current research `ArmorClass` groups targets for upgrades. |
| Projectile and animation | The axe is a separate moving unit with a signed arc and its own graphic. Both attacks have 45 cells per direction, 16 directions and release at cell 28, with different cell durations for base and elite. Native windup and projectile pose tables cover a limited set of fixed AoeWorld kinds. The axe needs an asset binding and a matchup test for melee damage delivered by a projectile. |

## Effect coverage

Each cell counts distinct civilisation/effect pairs containing the opcode
at least once. The categories overlap and a single effect can use several
opcodes. The census excludes Gaia and includes 526 non-empty bonus-candidate
pairs and 159 non-empty unique-research pairs. The tree column also covers
availability and the team column counts the direct team effects. The
bonus-candidate count includes unlocks and is an engineering inventory of
records to model. Prioritise availability and ordered attribute modifiers
for the first slices. Player-resource changes and scoped team, enemy and
neutral variants are needed before bonuses can be considered complete.

| Opcode | Operation | Bonus | Team | Tree | Unique tech |
| --- | --- | ---: | ---: | ---: | ---: |
| 0 | Set object attribute | 16 | 4 | 1 | 26 |
| 1 | Set or add player resource | 66 | 6 | 1 | 35 |
| 2 | Enable or disable unit | 205 | 0 | 5 | 4 |
| 3 | Upgrade unit | 12 | 0 | 0 | 12 |
| 4 | Add object attribute | 81 | 22 | 2 | 84 |
| 5 | Multiply object attribute | 141 | 20 | 6 | 36 |
| 6 | Multiply player resource | 10 | 4 | 1 | 2 |
| 7 | Spawn unit | 12 | 0 | 0 | 4 |
| 8 | Modify technology | 5 | 0 | 55 | 1 |
| 10 | Team attribute set | 2 | 0 | 0 | 0 |
| 11 | Team resource change | 1 | 0 | 0 | 0 |
| 12 | Team unit availability | 0 | 0 | 0 | 1 |
| 15 | Team attribute multiplier | 0 | 0 | 0 | 2 |
| 18 | Team technology change | 1 | 1 | 3 | 1 |
| 21 | Enemy resource change | 1 | 0 | 0 | 1 |
| 26 | Enemy resource multiplier | 0 | 0 | 0 | 1 |
| 31 | Neutral resource change | 1 | 0 | 0 | 1 |
| 36 | Neutral resource multiplier | 0 | 0 | 0 | 1 |
| 101 | Modify research cost | 16 | 2 | 23 | 4 |
| 102 | Disable technology | 13 | 1 | 62 | 32 |
| 103 | Modify research time | 14 | 4 | 17 | 3 |

Attribute commands need an attribute dictionary as well as an opcode
dispatcher. IDs 0 (HP), 1 (line of sight), 8/9 (packed armour/attack),
12 (range), 13 (work rate), 23 (search radius), 100 (first cost slot),
101 (train time) and 103–106 (individual resource costs) illustrate the
range. Packed operands combine the class and amount. Preserve class
presence and distinguish damage classes from target unit classes. Resource
IDs are a separate namespace that includes player mechanics beyond the
four spendable stockpiles. See the [Advanced Genie Editor effect list](https://github.com/Tapsa/AGE/blob/master/AGE_Frame/Lists.cpp),
[Genie technology subcommands](https://ugc.aoe2.rocks/general/xs/constants/constants/#10-effect-amount-technology-attribute)
and [object attributes](https://ugc.aoe2.rocks/general/attributes/attributes/).

## Delivery slices

Estimates are engineering days for one developer, including tests and
integration. They assume a licensed install and the current asset pipeline.

| Slice | Estimate | Acceptance |
| --- | --- | --- |
| 1. Reader, civilisation selection, stats and tech availability | 5–8 days | Generate the per-era roster and private numeric rules for all civs. Select at player setup, validate on the server, apply baseline stats and default tech access. Check deterministic starting state, integer conversion, costs and prerequisite counts. Keep the development mode usable without an install. |
| 2. Unique and regional units, buildings and graphics | 8–14 days | Align DAT identity, local artwork and training paths. Import idle, moving, working, attack and death animations, building states, corpses, deltas and projectile graphics. Verify referenced resources, bounded atlas residency and representative browser scenes across architecture sets. |
| 3. All bonus effects | 12–22 days | Implement each observed command and operand family with typed inputs, then trace every civ's initial state, age-up and ally changes. Test production timing, resource mechanics, repeatable techs, upgrades, combat and exceptional tasks. Audit advertised and hidden bonuses against the licensed build. |
| 4. Civilisation-aware AI | 5–10 days | Choose builds and research from the imported player rules, including unique lines and allies. Run deterministic matches across baseline, naval and special-mechanic civs and check choice quality and tick budgets. |

Automatically extract records, availability, localisation IDs, asset
references and effect arguments. Hand-map unit actions, terrain and formation
interactions, native engine mechanics, packed class values, and how effects
apply to existing entities, queued orders and future spawns. Resolve tied
prerequisites, inactive rows and DLC/era rules before they reach simulation.
Campaign scripting, external AI files, audio banks, non-English localisation
and SLD pixel validation are follow-up work.

The largest risks are mistaking UI availability for runtime activation,
applying player effects globally, rounding chained modifiers too early,
assuming an unrecognised effect is inert, and budgeting per-civ art as one
shared atlas. Record the source build privately, validate references on
import, report unsupported operands with source IDs, and test worker-count
determinism with the same compiled rules.
