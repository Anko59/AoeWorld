//! The tables of a full minute: the state of every realm, unit and building, and what each realm sees.
use super::{By, EventLog, Kind, SECOND, is_soldier, tile, units, write};
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_simulation::{GameUnit, GameWorld, UnitKind, UnitTask};
use std::collections::BTreeMap;

impl EventLog {
    /// The state of the whole game at a full minute: every realm, unit and building, and which
    /// foreign ones each realm sees at that moment.
    pub(super) fn minute(&mut self, world: &GameWorld, minute: u64) -> std::io::Result<()> {
        let mut out = Vec::new();
        let living = crate::gameplay_match::result::living(world, &self.players, SECOND as u32);
        for player in self.players.clone() {
            let alive = living.contains(&player);
            let realm = self.realms.entry(player).or_default();
            if realm.alive && !alive {
                out.push(player);
            }
            realm.alive = alive;
        }
        for player in out {
            self.event(world.tick().0, player, "out", "", None, By::Nobody)?;
        }
        let mut counts: BTreeMap<PlayerId, [u32; 3]> = BTreeMap::new();
        let mut all = Vec::new();
        for (unit, inside) in units(world) {
            if unit.hp == 0 || !self.players.contains(&unit.player) {
                continue;
            }
            let count = counts.entry(unit.player).or_default();
            if unit.kind == UnitKind::Villager {
                count[0] += 1;
                count[1] += u32::from(unit.task == UnitTask::Idle);
            }
            count[2] += u32::from(is_soldier(unit.kind));
            let at = tile(&unit);
            let optional = |id: Option<EntityId>| id.map_or(String::new(), |id| id.0.to_string());
            let gathers = world
                .gathering_kind(unit.id)
                .map_or_else(String::new, |kind| format!("{kind:?}"));
            write(
                &mut self.out,
                format_args!(
                    "units\t{minute}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{gathers}",
                    unit.player.0,
                    unit.id.0,
                    self.names.unit(unit.kind),
                    unit.task,
                    at.x,
                    at.y,
                    unit.hp,
                    unit.max_hp,
                    optional(unit.attack_target),
                    optional(inside),
                ),
            )?;
            if inside.is_none() {
                all.push(unit);
            }
        }
        for building in world.buildings().filter(|b| b.hp > 0) {
            if !self.players.contains(&building.player) {
                continue;
            }
            let queue: Vec<_> = building
                .queued_units()
                .map(|kind| self.names.unit(kind).to_owned())
                .chain(
                    building
                        .queued_technologies()
                        .map(|tech| world.technology_name(building.player, tech)),
                )
                .collect();
            write(
                &mut self.out,
                format_args!(
                    "buildings\t{minute}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    building.player.0,
                    building.id.0,
                    self.names.building(building.kind),
                    building.footprint.min.x,
                    building.footprint.min.y,
                    building.hp,
                    building.max_hp,
                    building.progress_permille() / 10,
                    building.garrison.len(),
                    queue.join(" "),
                ),
            )?;
        }
        for economy in world.players().filter(|e| self.players.contains(&e.player)) {
            let stock = economy.stockpile;
            let [villagers, idle, soldiers] =
                counts.get(&economy.player).copied().unwrap_or_default();
            let realm = self.realms.entry(economy.player).or_default();
            let [food, wood, gold, stone] = world.recent_deliveries(economy.player);
            let income = food + wood + gold + stone;
            write(
                &mut self.out,
                format_args!(
                    "realms\t{minute}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{villagers}\t{idle}\t{}\t{soldiers}\t{income}\t{food}\t{wood}\t{gold}\t{stone}",
                    economy.player.0,
                    u8::from(realm.alive),
                    economy.age,
                    stock.food,
                    stock.wood,
                    stock.gold,
                    stock.stone,
                    economy.population_used,
                    economy.population_cap,
                    std::mem::take(&mut realm.idle),
                ),
            )?;
        }
        self.seen(world, minute, &all)
    }

    fn seen(&mut self, world: &GameWorld, minute: u64, all: &[GameUnit]) -> std::io::Result<()> {
        let buildings: Vec<_> = world
            .buildings()
            .filter(|b| b.hp > 0 && self.players.contains(&b.player))
            .collect();
        for &player in &self.players {
            if !self.realms.get(&player).is_some_and(|realm| realm.alive) {
                continue;
            }
            // Of one owner and kind in one area of 16 tiles: how many, and where the first is.
            let mut groups: BTreeMap<(PlayerId, String, i32, i32), (u32, TileCoord)> =
                BTreeMap::new();
            let names = &self.names;
            let mut see = |owner, kind: Kind, at: TileCoord| {
                let key = (owner, kind.name(names).to_owned(), at.x / 16, at.y / 16);
                groups.entry(key).or_insert((0, at)).0 += 1;
            };
            for unit in all.iter().filter(|unit| unit.player != player) {
                if world.unit_visible_to(player, unit.id) {
                    see(unit.player, Kind::Unit(unit.kind), tile(unit));
                }
            }
            for b in buildings.iter().filter(|b| b.player != player) {
                if world.building_entity_visible_to(player, b.id) {
                    see(b.player, Kind::Building(b.kind), b.footprint.min);
                }
            }
            for ((owner, kind, _, _), (count, at)) in groups {
                write(
                    &mut self.out,
                    format_args!(
                        "seen\t{minute}\t{}\t{}\t{kind}\t{count}\t{}\t{}",
                        player.0, owner.0, at.x, at.y
                    ),
                )?;
            }
        }
        Ok(())
    }
}
