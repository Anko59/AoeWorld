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
- The last field is the DE unit class. It decides whether a unit is a soldier
  and in which arm, for managers and sheltering villagers. Imported units bring
  theirs from the game data, so both kinds follow one rule
  (`soldier_role` in `economy/general/mod.rs`).

## Consumers and remaining boundaries

| Area | Source and responsibility |
| --- | --- |
| Identity | `core/src/economy_kinds/units.rs` passes the roster to simulation, protocol and the Python SDK mirror. Imported land and naval slots follow the named codes. |
| DE input | `assets/src/dat/de_civ/units.rs` reads native objects. Server `civilisations/compile.rs` applies their values using roster bindings. |
| Civilisation-specific units | Server `civilisations/imported/slots.rs` assigns remaining DAT IDs by era. `imported.rs` compiles their training sites, prerequisites and stats. These runtime rows still have a separate representation. |
| Simulation | `combat/table/units.rs` constructs typed rows. `economy/buildings.rs` and protocol `gameplay/economy/rules.rs` consume the same queues. `research/content/source.rs` projects seat rules to the browser. |
| Browser | `web/interface/menu/catalog.js` derives keys, labels and portraits. Client `unit_visuals/roster.rs` reads pose groups. Asset `de/unit_catalog/bindings.rs` still binds individual actions to DAT graphics. |
| AI | SDK `rules/production.rs` and `rules/civilisation.rs` derive profiles and trainable options. AI `play/military.rs` still chooses lines and weights. |
| Special rules | Simulation `research/upgrades.rs`, `combat/classes`, `navy/stats.rs` and `combat/lifecycle.rs` retain upgrade conditions, class bonuses, weapon geometry and death timing. Client `building_ui/availability.rs` chooses primary shortcuts. |

The next step is a shared projection for native and project records, including
the remaining traits and asset actions. Keep tactical preferences and task
behaviour separate from prices, identity and base stats.
