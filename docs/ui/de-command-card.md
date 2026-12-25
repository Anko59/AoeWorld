# Age of Empires II DE command grid

This reference covers the mouse and keyboard Definitive Edition controls. Read
the card left to right within each row. Grid keys are local to the selected
object and the page currently open.

| Row | 1 | 2 | 3 | 4 | 5 |
| --- | --- | --- | --- | --- | --- |
| Top | Q | W | E | R | T |
| Middle | A | S | D | F | G |
| Bottom | Z | X | C | V | B |

The official tutorial demonstrates Archery Range training and research in
matching columns, Town Center villager training, and two-step construction.
The grid trainer and guides give the other shortcuts. The forum screenshots
show how the command card sits beside the selection and queue.
[official tutorial](https://www.ageofempires.com/learn-to-play/match-goals-aoe2/),
[hotkey wiki](https://ageofempires.fandom.com/wiki/Hotkey),
[grid trainer](https://jeyaganesh.com/aoe2-hotkey-trainer/),
[build-menu guide](https://aoe2.guide/learning-and-setting-up-hotkeys/),
[building and unit tables](https://diamondlobby.com/age-of-empires-2/hotkey-guide-aoe2/),
[villager screenshot](https://forums.ageofempires.com/t/shift-queue-issue-with-resource-dropping/61948),
[Town Center footage](https://forums.ageofempires.com/t/shift-cancelling-queue-can-cancel-the-task-in-progress/211529).

## Construction and unit orders

| Selection or page | Top row | Middle row | Bottom row |
| --- | --- | --- | --- |
| Villager | Q economic, W military, E repair, T garrison | G stop | Context actions |
| Economic buildings | Q house, W mill, E mining camp, R lumber camp, T dock | A farm, S blacksmith, D market, F monastery, G university | Z Town Center, X wonder, V more buildings, B cancel |
| Military buildings | Q barracks, W archery range, E stable, R siege workshop, T civilization-dependent | A outpost, S palisade wall, D stone wall, F watch tower, G bombard tower | Z stone gate, X palisade gate, C castle, V page navigation, B cancel |
| Military units | Q patrol, W guard, E follow, R attack move, T garrison or unit ability | A aggressive, S defensive, D stand ground, F no attack, G stop | Z line, X box, C staggered, V flank, B unit ability where present |
| Fishing ship or transport | Q fish trap or unload respectively | G stop | Further fishing actions where supported |

Delete and Shift+Delete are separate unit deletion shortcuts. Pack and unpack
use W and Q for trebuchets, and attack ground uses T on eligible siege units.
Villagers open the economic page with Q then choose Q for a House or A for a
Farm. W then Q selects Barracks. Page navigation and cancel occupy the edge of
the build card, so the same Q or W can choose a different action after opening it.

## Buildings

| Building | Training and other top-row actions | Upgrades and lower rows |
| --- | --- | --- |
| Town Center | Q Villager, T rally | A Loom, S Wheelbarrow/Hand Cart, D Town Watch/Patrol, F Back to Work, G ungarrison, Z advance age, B bell |
| Barracks | Q militia line, W spear line | A militia upgrade, S spear upgrade, X Squires, C Arson |
| Archery Range | Q archer, W skirmisher, E cavalry archer, R hand cannoneer | A/S/D line upgrades, Z Thumb Ring, C Parthian Tactics |
| Stable | Q scout, W knight, E camel | A/S/D line upgrades, Z Bloodlines, X Husbandry |
| Siege Workshop | Q ram, W mangonel, E scorpion, R bombard cannon | A/S/D line upgrades |
| Castle | Q unique unit, W trebuchet, E petard | F Conscription, Z Hoardings, X Sappers, V Spies |
| Monastery | Q monk, W Redemption, E Atonement, R Fervor | A Sanctity, S Faith, D Illumination, F Block Printing, Z Heresy, X Theocracy, C Herbal Medicine |
| Market | Q trade cart, W Caravan, E Coinage/Banking, R Guilds | S/D/F sell wood/food/stone, X/C/V buy wood/food/stone |
| Blacksmith | Q melee attack, W infantry armor, E cavalry armor | A ranged attack, S archer armor |
| University | Q Masonry/Architecture, W Treadmill Crane, E Heated Shot, R Ballistics, T Chemistry | A Siege Engineers, S Murder Holes, D Fortified Wall, F tower upgrades, G Arrowslits |
| Mill and camps | Q farm, wood or gold upgrade, W stone upgrade at Mining Camp, R farm reseed at Mill | Upgrade tiers reuse the same cell |
| Dock (before 169123) | Q fishing ship, W transport, E trade cog, R galley | Naval page reuses Q/W/E/R for warships |
| Dock (169123 onward) | Ships share one page | Z Fishing Lines/Gillnets, F Medium/Heavy Warships, A demolition upgrade, V Elite Cannon Galleon |

The naval overhaul moved ship armor, speed and shipbuilding technologies to
University. Some ship lines in DE are civilization alternatives. See the
[official naval changes](https://www.ageofempires.com/news/a-new-naval-warfare-in-age-of-empires-ii-definitive-edition/)
and [Dock hotkey screenshot and discussion](https://forums.ageofempires.com/t/bug-ship-hotkey-conflicts-after-merging-all-naval-units-into-a-single-page-plus-unresolved-tech-hotkey-conflicts-between-dock-and-university/284242).

## AoeWorld placements

Common commands use the grid above. AoeWorld retains its own command frame,
artwork and order semantics. The grids preserve blank positions when an
action is unavailable. Unit and technology successors reuse their line's
cell when they replace a predecessor.

| Context | AoeWorld additions |
| --- | --- |
| Villager | A War camp (a group of buildings with one click), S Edit war camp, E Move, V switches build pages, B or Escape returns, economic C Bridge and military T Road |
| Military | W Move, E General-only Move or Auto-scout, G Stop, B Delete. A mixed group keeps villager and combat commands reachable across pages. |
| Fishing and transport | Move uses an adjacent cell while the supported ship action keeps Q |
| Town Center and Castle | Steward W at Town Center, Vassal Q and General R at Castle |
| Dock and University | The Dock fits all nine AoeWorld ship lines on one card. The University opens a maritime research page with V. |
| Buildings | Cancel Construction uses V. Click a production queue entry to cancel it. Delete keeps the Delete shortcut. |
