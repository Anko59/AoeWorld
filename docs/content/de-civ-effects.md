# Definitive Edition effect inventory

The installed `VER 8.9` DAT and the skirmish and art packs share source digest
`ee111552cc11cfbf535a5e4bc28adb7137ce4b2eee68fd2faf3bac96f9235c9e`.
The scope is the 62 playable civilisations in the two eras of this DAT.
Gaia and the separate Return of Rome ruleset are outside this inventory.

## How to read the inventory

Generate the two local reports using `make assets-de-civ-roster` and
`make assets-de-civilisations`. Review the available tree nodes and the raw
ordered commands in the tree, team, civilisation-owned hidden research and
unique technologies. The tree says what can be offered. DAT requirements,
research sites, command targets and the runtime determine what actually happens.

`crates/harness/src/assets/de_civ/game_pack.rs` projects known hidden triggers
onto match start and age milestones. `crates/simulation/src/civilisations/`
compiles the rules. Check both the compiler and the corresponding simulation
consumer. For example, a 13 command on a villager profession is a gather rate
and on a production building it is queue throughput. A runtime may handle
one of those and ignore the other. Unit upgrades may also have an alternate
training copy or target an actor that lacks a runtime binding.

## Games without an installation

The public pack in `crates/simulation/src/civilisations/default.json` uses the
same tree, research, object and command format. Its inputs are the public
technology, unit and building rules at `e98368b8b`. The zero digest marks a
synthetic source. It contains no installation data. The simulation compiles
the pack once and shares the immutable result. The browser receives the
compiled ranks and changes, with no second set of client combat bonuses.

Each percentage command applies to the result of the preceding command.
In the bundled catalogue, Masonry and Architecture together give 121% of
age-adjusted HP before rounding. Both hull improvements multiply ship speed
in turn, after Caravan for trade vessels. Speed rounds down at each step.
The former hand rules added both increases against the same base.
Fishing Lines and Gillnets also multiply in sequence. Together they give
fishing ships 121% of base speed on fish and traps, up from 120% with
the old additive rule.

Age changes also belong to the seat. A Scout whose catalogue supplies no
Feudal stat changes keeps its starting stats. Copying the bundled Scout
bonuses into that seat would give it effects outside its own research tree.

The game keeps these balance choices on top of the catalogue.

- Castle and Imperial research prices scale by four and twelve, except age
  advances and the separately priced Spies action.
- The balanced civilisation bonuses still apply.
- Farms keep the game's harvest and renewal model.
- Upkeep stays tied to the building and unit economy.

The same research command can have different targets for different seats.
A player can buy any technology in the seat’s tree at its producer once
the age and prerequisites are met, if it is affordable and neither complete
nor queued. Its current usefulness does not affect availability. Standard
abilities such as conversion still use the corresponding gameplay systems.

## What the import leaves out

`make assets-de-civilisations` ends with a list of every bonus and technology
effect that no rule took up, with its civilisation, and of the hidden bonuses
that wait for an event the importer does not know. It finds them by compiling
the rules once more without each command: if nothing changes, the command was
lost. A command that reaches only some of its targets is not found this way,
and the technologies built into the game are not looked at.

Each kind of lost effect has its reason in
`crates/simulation/src/civilisations/imported/dropped/known.rs`. A test fails on a
kind without a reason and on an entry that has been repaired. With the private
data installed, `every_effect_the_real_catalogue_loses_has_a_reason` asks the
same of the real civilisations.

Of what the import prints, only the last lines, which begin with "Not on the
reasoned list", may leave the machine: the others name private game data.

## Bonuses projected from the effect inventory

Starting resource adjustments follow command order, including direct grants
and changes to the four starting balances. Food jobs use the assigned yield
and subsequent multipliers. Carry changes start from the job's own capacity,
apply once across paired worker records and precede research upgrades.

Team sight reaches bound units and buildings across the era, including
actors that only an ally can produce. The deployed form uses its own combat
record. Shared range follows the same alliance changes as attack and armour.

Fortification research can change sight, range, primary piercing attack and
reload time. Sight updates when research completes. Each new volley reads
the current weapon, so a change does not shorten a cooldown already underway.
A card can still have other missing effects, including extra damage classes,
special projectiles or auras. Hidden bonuses without a resolved event remain
on the import report and are not granted early.

The affected scale rows are `economy.delivered_total`, `fights.hits` and
`size.technologies_researched`.

## Mechanics to check

| Mechanic | DAT evidence | Runtime gap |
| --- | --- | --- |
| Research eligibility, price and duration | 8/18 and 101–103, resource 85 and 86, counted prerequisites | Timed modifications, grants, research site and age changes, alternative unlocks and repeatable research need distinct handling. Some recipes are bound to a single generic site. |
| Production and construction | 13 and 101; unit and structure cost 100 and 103–106 | Match-start unit prices and creation time, allied positive speed factors and researched unit/building prices have paths. Personal/researched site work rates, dynamic costs and some actor variants need consumers. |
| Gathering and conservation | Profession work rate 13 and carry 14; yield and depletion resource operands 47, 79, 189, 190, 216, 219, 268, 296 | Villager passives cover ordinary work-rate multipliers. Coupled rate/yield, naval work and carry, per-source carry and resource shares need separate paths. |
| Other income, refunds and loot | Resource commands 1 and 6, including operands 291 and 295, plus task and kill triggers | Periodic generation, drops, death refunds and razing credit require gameplay events. [Resource and task reference](https://ugc.aoe2.rocks/captain/resources/resources/#291-razing-pillage) |
| Structure stats and replacements | Attributes 0, 8, 9, 12, 21, 107 and 130; op 3 | Many baseline values apply. Researched/age-scaled durability, weapon changes, extra projectiles, garrisons and structure replacement need live and future-entity paths. |
| Actor access and substitution | 2, 3, 7 and hidden/visible tech rows; shared tech changes 18 | Bound train sites and several upgrades apply. Unbound locations, spawn events, transformation, unit caps and allied unlocks need explicit ownership and trigger semantics. |
| Damage, healing and abilities | Packed damage classes 8/9 plus attack, conversion, healing, projectile and task fields | Existing stat and circular blast effects cover some commands. Special damage, volleys, auras, regeneration, poison, charge, active modes and death abilities have separate rules. |
| Team and diplomacy scope | 10–18, 21/26, 31/36 and direct team effect tables | Supported allied sight, work rates and creation time recompute for mutual allies. Prices, damage, HP, income, special unlocks and hostile or neutral rules need their own scope handling. |
| Starting state, age triggers, and world visibility | Resources 90–94, spawn 7, hidden annex prerequisites and exploration flags | Ordinary starting and age resources apply. Special starting actors, building completion, population, visibility, victory and map restrictions also affect the world. |

The grouped rows concern outstanding or partial runtime support at the
start of this lane. If an effect has several operations, a supported stat
change is insufficient to mark the whole effect applied. The technology or
bonus names below refer to the current installed tree.

| Civilisation | Personal effects still missing or partial | Unique technologies still missing or partial | Team effects still missing or partial |
| --- | --- | --- | --- |
| Britons | Age-based Town Center price and foot-archer range need verification across actor variants | Yeomen tower attack | |
| Franks | Free Mill technologies and mounted crossbow upgrade chain | Chivalry site throughput | Knight sight on imported variants |
| Goths | Instant paid Loom, hunter carry and conservation, Imperial population | Anarchy alternate site and Perfusion throughput | |
| Teutons | Stock garrison capacity, Monk healing reach, free Murder Holes and Herbal Medicine | Crenellations Castle range and infantry volleys | Conversion resistance |
| Japanese | Fishing Ship age-based work | Kataparuto pack cycle | Galley-line sight on imported actors |
| Chinese | Starting villagers and starting deficits, age-based research discount and Town Center population | Great Wall structure HP and Rocketry substitution | Farm food |
| Byzantines | Age-based building HP, fire warship coverage and free scouting techs | Greek Fire alternate actors and structure blast, Logistica actor coverage | Monk healing rate |
| Persians | Age-based Town Center and Dock work, earlier Parthian Tactics | Citadels structure substitution, attack and incoming damage | |
| Saracens | Market fee and Transport Ship capacity | Bimaristan area healing | |
| Turks | Free Chemistry and light cavalry line, discount coverage on all relevant research sites | Artillery on Bombard Towers | Creation time coverage on all gunpowder actors |
| Vikings | Free Wheelbarrow and Hand Cart | | Dock price |
| Mongols | | Nomads population after destruction | Scout sight on imported variants |
| Celts | Livestock capture restriction | Stronghold structure reload and healing aura | |
| Spanish | Gold on research, moving-target cannon fire | Inquisition conversion rates | Trade yield |
| Aztecs | Villager carry, Monk HP per Monastery research | | Relic gold |
| Maya | Starting villager and food deficit, resource conservation | | Wall prices |
| Huns | Housing exemption and deficit, nomad start, Trebuchet precision | Marauders alternate site, Atheism victory and relic rules | |
| Koreans | Free archer armour and tower upgrades, including unbound Bombard Tower | Eupseong tower range, Shinkichon extra fire | |
| Italians | Research discount coverage and earlier site handling | Pirotechnia pass-through damage and moving-target accuracy | Condottiero access |
| Hindustanis | | Grand Trunk Road gold sources, fees and Market effects | |
| Inca | Housing and Settlement population, villager Blacksmith eligibility | Andean Sling minimum range | Starting Llama |
| Magyars | Wolf kill and free melee attack research | | |
| Slavs | Free Arson and Gambesons | | Production buildings add population |
| Portuguese | Berry wood and Feitoria income | Circumnavigation exploration and ship time, Arquebus moving-target accuracy | All research time |
| Ethiopians | Free Pikeman | Royal Heirs incoming mounted damage and Torsion Engines dimensions | Outpost stone cost |
| Malians | Gold yield | | |
| Berbers | Age-dependent villager movement | Kasbah allied Castle throughput | Genitour access |
| Khmer | Building prerequisite exemption, direct farm income and House garrison | | Scorpion range |
| Malay | Age research time, free infantry armour, Fish Trap yield | Thalassocracy Dock replacement | |
| Burmese | Free lumber research | | Relic visibility |
| Vietnamese | Initial enemy Town Center visibility, economic research time, free Conscription | Paper Money lumber gold | Imperial Skirmisher upgrade access |
| Bulgarians | Free infantry upgrades | | |
| Tatars | Livestock conservation, elevation damage, Castle-age Town Center sheep, free archer techs | Timurid Siegecraft Flaming Camel unlock coverage | Sight on imported mounted archers |
| Cumans | TC build limit and earlier Workshop/Ram progression | Steppe Husbandry training speed, Cuman Mercenaries limited allied recruitment | Palisade HP |
| Lithuanians | Food from new Town Centers, relic count scaling | Hill Forts Town Center range | |
| Burgundians | Earlier eco and Cavalier eligibility | Vineyards farming gold, Flemish Revolution transformation | Relic food |
| Sicilians | Extra farm research yield, Donjon replaces towers | First Crusade spawn and resistance | Transport price and imported-variant sight |
| Poles | Folwark replacing Mill and first food credit, stone mining gold | | |
| Bohemians | Free mining research, earlier Chemistry and Hand Cannoneer, Monastery research on villagers | Hussite Reforms Monastery research price conversion | |
| Dravidians | Shore fisher and Fishing Ship carry | | Dock population |
| Bengalis | Villagers on age advance, elephant conversion resistance | Mahayana fractional population | Trade food |
| Gurjaras | Starting bushes, livestock garrison and food, mounted bonus damage scaling | | |
| Romans | Repair rate, doubled armour technologies | Comitatenses training time and charge | Scorpion minimum range |
| Armenians | Mule Cart research effectiveness, early infantry upgrades, first church Relic, extra naval projectiles | Fereters healing | Sight on imported infantry |
| Georgians | Starting Mule Cart, elevation damage reduction, mounted regeneration and church work aura | Svan Towers structure stats and pass-through, Aznauri Cavalry fractional population | Repair cost |
| Achaemenids | Shipyard work and individual Town Center upgrades, Stable research time | Scythed Chariots and military options with mutually exclusive research, individual Town Center choices | |
| Athenians | Repeatable policies, incremental re-selection cost, lumber food | Taxiarchs aura, Trierarchies charge, Eisphora with mutually exclusive research, Delian League aura and policies | Shipyard research time |
| Spartans | Free Polemarchs and food yield, early elite prerequisite | Helot Levies throughput, Xyphos and Agoge proximity, Peloponnesian League Fort gold, Skeuophoroi charge, Ephorate and Morai exclusivity | Barracks research time |
| Shu | Lumber food and research cost coverage | Coiled Serpent Array proximity | Imported foot-archer sight |
| Wu | Food on military buildings, infantry regeneration and free Careening/Dry Dock | Red Cliffs Tactics fire and the Sitting Tiger armour bypass | |
| Wei | Villager on economic research | Tuntian military food | |
| Jurchens | No meat decay, early Siege Engineers, research duration and friendly fire | Fortified Bastions regeneration and Thunderclap Bombs death/projectile explosions | Gunpowder sight on imported variants |
| Khitans | Pastures, doubled attack upgrades and earlier heavy cavalry archers, upgrade duration | Ordo Cavalry regeneration | |
| Macedonians | Uphill damage reduction, Recruitment Doctrines and armour applicability | Veteran Chiliarchs research modifiers, Pezhetairoi minimum range, Ends of the World aura and Sarissophoroi charge | Individual Fortified Outpost upgrade |
| Thracians | Free Elite Skirmisher, regeneration, early Battle Drills, elevation permissions, tower work/drop-off and hunting gold | Odomantian Raiders kill gold, Dii Plunderers attack income, Bessian Metalworking armour loss and Peltasts pass-through | Imported building sight |
| Puru | Stone food and conservation, Oyster work, out-of-combat healing and age scaling | Leaf-Headed Shafts distance damage, Vedic Teachings work scaling and Skandhavaras individual Fort upgrade | Cart movement |
| Muisca | Settlement healing, Monk faith recovery and free Caravan/Guilds | Huaracas training time | Natural gold conservation |
| Mapuche | Extra berry drop-off, Settlement train and upgrade sites, mounted kill gold, enemy Castle visibility | Malon pass-through, Butalmapu allied unit prices | Imported variant sight |
| Tupi | Starting credits, Settlement garrison and unit death refund | Curare poison | Tower and Castle population |
| Saxons | Resources on finished camps, price based on controlled structures, building arrows | Clerical Recruitment train speed, Shield Wall proximity | Repair rate |
| Varangians | Animal gathering gold, stronger Bloodlines and Caravan, Varangian gold | Gothikon periodic axes | |
| Danes | Food drop-off yield and razing bounty | Hamask health-dependent damage, Northmen’s Fury actor coverage | Imported siege sight |

## Unit traits and team stats now applied

Four DAT attributes that no unit field held are now unit traits, from a
match-start bonus or from research: regeneration (109, HP per minute,
healed once a second), combat ability flags 1 and 2 (63, armour bypass and
its resistance), melee damage reflection (118) and bonus damage resistance
(24). Team attack and armour class commands (9 and 8) reach the provider and
its mutual allies. Ability flag 4 (armour damage, Bessian Metalworking) and
the aura flags have no runtime yet.

## Native harvesting effects now applied

The importer combines the profession's work rate with its yield multiplier.
The amount added to cargo can consume less physical stock at the source. A
fractional balance per player and job class survives saving and loading.
The same native rates apply during a remote collection trip. A rejected
resource transaction leaves the source and fractional balance unchanged.

| Civilisation | Effect covered |
| --- | --- |
| Aztecs | Villager carry increases before Wheelbarrow and Hand Cart multipliers. |
| Goths | Hunters carry more meat. Slower source use and increased yield preserve the native net harvest rate. |
| Maya | Sources with native yield adjustments last longer. Their separate native work rate affects delivery speed. |
| Tatars | Herders take less from each herd animal for the same cargo. |
| Japanese | Fishing Ship work rates change at each native age milestone. |
| Dravidians | Shore fishers and Fishing Ships carry more. |
| Malay | Newly placed Fish Traps hold the native food amount. |
| Sicilians | Mill technologies add the native extra food to newly placed Farms. |
| Muisca | Mutual allies conserve natural gold along with the owning civilisation. |
| Puru | Stone deposits last longer at the native yield. |

The scale row is `economy.delivered_total`. Periodic side resources, special
drop-off rewards and other native triggers remain in the mechanic inventory.

## Native building durability

The importer projects age and imported research modifiers onto matching
structure classes and individual records. A completed modifier applies to
existing structures and future construction. Existing damage is retained.
An unfinished building gains the share of the new maximum that it has earned
through construction. Match-start HP multipliers apply to the full new age
base before age-specific bonuses.

| Civilisation | Effect covered on bound structures |
| --- | --- |
| Byzantines | Building hit points increase in each age. |
| Chinese | Great Wall increases hit points on the affected wall and tower records. |

The installed DAT provides 26 bound Byzantine building targets in each of
the three age transitions and seven Great Wall targets. The Chinese targets
include walls, gates, Watch Towers, Guard Towers and Keeps. Bombard Tower
still needs a gameplay binding.

Tests cover live primary armour, bonus damage class armour and save
restoration. The scale rows are `fights.hits` and `fights.losses`.
New building attacks, alternate foundations and player-specific structures
remain in the mechanic inventory.

## Native combat rewards

The importer projects debit and credit rates from the installed task
selectors. A death refund returns eligible food, wood and gold to the
unit's player. A razing reward goes to the hostile attacker. The fractional
balance is saved so repeated small events accumulate the full credit.

| Civilisation | Effect covered on bound actors |
| --- | --- |
| Tupi | Eligible land unit deaths refund part of the native price. The task assigns half of the unit price to each member of a paired unit. |
| Danes | A hostile raze credits a share of the affected structure's price. An unfinished Town Center uses the native flat stone basis. |

The scale row is `fights.combat_rewards`. Periodic side resources,
on-attack rewards and other native task triggers remain in the inventory.

## Native queue throughput

Native building work-rate multipliers apply to both training and research in
a bound production building. Native unit creation-time multipliers apply to
the bound unit recipes. A civilisation age or an imported technology can
change both. An already paid order retains its payment and share of work
completed when its timer changes.

| Civilisation | Native effect projected on bound recipes |
| --- | --- |
| Persians | Town Center and Dock work rates by age |
| Franks | Chivalry increases Stable throughput. |
| Goths | Perfusion increases Barracks throughput. |
| Cumans | Steppe Husbandry shortens affected cavalry training. |
| Portuguese | Circumnavigation shortens affected naval training. The team bonus shortens non-age research for mutual allies and the owning seat. |
| Romans | Comitatenses shortens affected military training. |
| Spartans | Helot Levies shortens affected troop and villager training. |
| Muisca | Huaracas shortens Slinger training. |
| Saxons | Clerical Recruitment shortens affected Monk training. |

The scale rows are `size.units_produced` and
`size.technologies_researched`. Team-scoped changes from a unique technology
remain in the inventory.

### Building replacements

Building upgrades in the tree use the same site before and after research.
The Malay Dock gains the Harbor weapon and sight with Thalassocracy, including
Docks already training ships. Fortified Wall uses the installed wall baseline
once while keeping its connections. Construction offers the original site,
and the card follows its current rank. The scale rows are
`size.technologies_researched` and `size.buildings_produced`.

## Native research prices

Resource 85 changes the cost of research ordered in the seat's current age.
The browser and Rust AI read the same price as the server. Cancelling an
order refunds what the seat paid. The Chinese DAT rows set the research
cost to 95%, 90% and 85% of the recipe in Feudal, Castle and Imperial Age,
respectively. Age advances keep their original price. The scale row is
`size.technologies_researched`.

## Native Farm production

| Civilisation | Match-start effect on the Farm object |
| --- | --- |
| Romans | Farm food is produced at 105% of the base rate. |
| Slavs | Farm food is produced at 115% of the base rate. |

Object IDs 50 and 1187 are paired forms of the same Farm. Their attribute 13
multiplier supplies the Farm's production clock. The farmer's own native
work rate still comes from the villager profession, and the Farm's stored
food and fractional progress survive saving and loading. The scale row is
`economy.delivered.food`.

## Starting Town Center annex

The Shadow TC Annex prerequisite is supplied when a standard skirmish places
its initial Town Center. Commands on the hidden technology compose with the
other DAT commands in order, through the existing recipe compilers.

| Civilisation | Effect projected on bound recipes |
| --- | --- |
| Goths | Loom takes one second and costs 50 gold. |
| Spanish | The faster builder also shortens Town Center construction. |
| Inca | The native stone discount applies to Town Center construction. |
| Malians | The native wood discount applies to Town Center construction. |
| Bulgarians | Town Centers cost half their base stone. |
| Sicilians | Town Centers, Castles and other bound structures use the native faster construction times. |

The scale rows are `size.technologies_researched` and
`size.buildings_produced`. Effects tied to a separate Town Center spawn,
including per-building food, remain in the inventory.

## Unique roster comparison

The 175 unique-unit records in the roster cover every available `UniqueUnit`
DAT ID in the installed trees and imported game pack. For each row, compare
class, health, sight,
speed, footprint, garrison, attack and armour entries, reload, range, primary
projectile, cost and creation location. For art, resolve the owner and DAT ID
in the compiled animation catalogue and compare idle, movement, attack and
death roles with their DAT graphic IDs. Check that the corresponding SLD and
train icon exist and compare the stored animation timing. These comparisons
passed for all 175 rows. The Dragon Ship's primary projectile has a DAT graphic
row without an SLD filename. The other referenced primary projectile bindings
match their DAT graphics and arc. The audit verifies the stored data and asset
bindings. Visual output and combat abilities require separate gameplay evidence.

The report's display-name joins include obsolete or other-era technologies.
Use the active `UniqueTech` nodes in the installed tree when comparing a
civilisation's current research cards. For example, Italians have Silk Road
and Pirotechnia in this DAT. Pavise appears in the broader report, but has no
available Italian tree node. Bonus coverage still depends on runtime
projections for each command in the active records.
All 146 available `UniqueTech` rows match the DAT price, research sites,
duration, prerequisite IDs and count, and ordered effect operands.
