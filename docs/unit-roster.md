# Unit sources

The [project roster](../web/interface/menu/units.js) is a data-only ES module.
Keep its default export valid JSON. The browser imports it directly and
[aoe-core's build script](../crates/core/build.rs) parses the same rows during
compilation. The build needs neither a game installation nor a generated file
in Git. Rebuild the native server, browser content and WASM together after edits.

## What each row controls

- The first field is the wire code and must equal the row index. The kind
  supplies the Rust variant and the browser command key. The next fields are
  display name and portrait ID. A portrait can be shared by unrelated units. Manager and council seat rows
  have none here: theirs is in [manager-icons.js](../web/interface/menu/manager-icons.js).
- The DE tree ID selects availability. A separate object ID selects stats
  when different, as for the unpacked Trebuchet. A null tree ID marks a
  project unit. The Spy can use the Scout's portrait without inheriting its
  availability, cost or research effects.
- Each producer has its own zero-based menu position. A Governor has two
  producers. An empty list means no direct queue entry, even for an unpacked
  unit that retains the packed unit's value.
- Combat and training fields use integer units documented above the rows.
  These are the generic rules. The selected civilisation supplies its own
  balance and prices. Null speed delegates movement to worker rules.
- The pose group identifies idle, walk, attack and death animations.
  Villagers and fishing ships select animations by task.
- The DE class and default card button finish a row. The class table in
  [classes.js](../web/interface/menu/classes.js) also supplies Rust's
  `UnitClass`. It determines who serves as a soldier and in which arm.
  The button is one-based, with zero for automatic placement.

## From the tree to the player

The server assigns each DAT object a compact command code within its era.
A seat binds the objects in its tree to their names, portraits, producer
locations and classes. The seat can replace a producer or add another one.
A later rank can name the original unit in its effects and the previous rank
in its tree. Both are valid sources for the same upgrade.

| Consumer | Source |
| --- | --- |
| Simulation | `civilisation::Catalogue` projects unit and building rows from a seat or the project defaults. At installation, each seat indexes producers and classes for use during play. |
| Protocol | Full-width command codes identify actors. The player census sends nonzero counts in code order. A unit and a building have disjoint HUD codes. |
| Browser | `BrowserContent::bind` assembles the seat once. Both training menus use `offered` and the same active ranks. Units of a line share a producer's card position. |
| Bots | `rules::Catalogue` in Rust and `aoeworld.Catalogue` in Python consume the same two responses as the browser. The General and the SDK calculate strength from the unit's own hit points, attack and period. |

The server test `every_civilisation_unit_and_building_reaches_the_player`
walks the available source nodes in an installed `local-assets/civilisations.json`.
Generated trees cover both eras when private install data is unavailable.
The simulation's replacement test also exercises queued orders, living units
and the kill record after upgrading a Skirmisher across the code range.
