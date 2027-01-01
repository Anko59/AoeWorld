//! A moment cut out of a saved game: one place with everybody in it, their orders, their wounds and
//! their managers. The map, the realms, their techs and their stores stay whole. Used to play one
//! place of a real game again without the rest of the world (`make fidelity`, #2578).
use super::{Management, UnitRecord, WorldSnapshot};
use crate::game_world::visibility::resources::resource_tile;
use crate::game_world::wildlife::RANGE_TILES;
use aoe_core::{DiplomaticStance, EntityId, PlayerId, TileRect, WorldPosition};
use std::collections::BTreeSet;

/// How many a record stands for: a file of soldiers is one record.
fn people(record: &UnitRecord) -> usize {
    if record.unit.kind == crate::UnitKind::King || record.unit.task == crate::UnitTask::Deserting {
        return 0;
    }
    match &record.management {
        Some(Management::Ranks { soldiers, .. }) => 1 + soldiers.len(),
        _ => 1,
    }
}

impl UnitRecord {
    /// Every soldier in this record, starting with the head of a marching file.
    pub fn file_ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        let followers = match &self.management {
            Some(Management::Ranks { soldiers, .. }) => soldiers.as_slice(),
            _ => &[],
        };
        std::iter::once(self.unit.id).chain(followers.iter().map(|s| s.id))
    }
}

impl WorldSnapshot {
    /// The civilisation actually played in a saved game, when it had a catalogue.
    pub fn civilisation_id(&self, player: PlayerId) -> Option<u16> {
        self.civilisations
            .iter()
            .find(|(seat, _)| *seat == player)
            .map(|(_, rules)| rules.id())
    }

    /// What stands inside `place`; everything else is gone as if it had never stood there. A
    /// realm keeps the room for more people it had. Fleet orders and the realms' memory of what
    /// they once saw are not kept.
    pub fn cut(mut self, place: TileRect) -> Self {
        let inside = |at: WorldPosition| place.contains(at.tile_floor());
        self.buildings.retain(|building| {
            let ground = building.footprint;
            ground.min.x >= place.min.x
                && ground.min.y >= place.min.y
                && ground.max.x <= place.max.x
                && ground.max.y <= place.max.y
        });
        let buildings: BTreeSet<EntityId> = self.buildings.iter().map(|b| b.id).collect();
        let outdoors: BTreeSet<EntityId> = self
            .units
            .iter()
            .filter(|u| u.garrison_in.is_none() && u.embarked_in.is_none())
            .filter(|u| inside(u.unit.position))
            .map(|u| u.unit.id)
            .collect();
        self.units.retain(|u| match (u.garrison_in, u.embarked_in) {
            (Some(shelter), _) => buildings.contains(&shelter),
            (None, Some(ship)) => outdoors.contains(&ship),
            (None, None) => outdoors.contains(&u.unit.id),
        });
        let units: BTreeSet<EntityId> = self.units.iter().map(|u| u.unit.id).collect();
        let here = |id: &EntityId| units.contains(id) || buildings.contains(id);

        for player in &mut self.players {
            let left = self.units.iter().filter(|u| u.unit.player == player.player);
            let left = left.map(people).sum::<usize>();
            let left = u32::try_from(left).unwrap_or(u32::MAX);
            let room = player.population_cap.saturating_sub(player.population_used);
            player.population_used = left;
            player.population_cap = left.saturating_add(room);
        }
        self.farm_progress.retain(|id, _| buildings.contains(id));
        for group in &mut self.formations {
            group.members.retain(|id| units.contains(id));
        }
        self.formations.retain(|group| !group.members.is_empty());
        if !self.waiting_armies.is_empty() {
            // A company can still include the men behind a file head.
            // Its key is the fallen Captain, who need not be in the cut.
            let people = self.units.iter().flat_map(UnitRecord::file_ids).collect();
            self.waiting_armies
                .retain(|_, army| army.cut(&people, &buildings));
        }

        // A Steward's district hangs on no building or man, only on its ground.
        self.offices.retain(|office| {
            let stands = if office.id.is_district() {
                place.contains(office.territory.seat)
            } else {
                here(&office.id.anchor)
            };
            stands && office.holder.is_none_or(|holder| here(&holder))
        });
        let offices: BTreeSet<_> = self.offices.iter().map(|office| office.id).collect();
        for office in &mut self.offices {
            office.parent = office.parent.filter(|parent| offices.contains(parent));
        }
        self.dispatch_sites
            .retain(|(site, vassal)| here(site) && vassal.as_ref().is_none_or(here));
        self.dispatch_cursor = self.dispatch_cursor.filter(here);
        self.shelters.bells.retain(|id| buildings.contains(id));
        self.shelters
            .healing
            .retain(|(site, unit, _)| buildings.contains(site) && units.contains(unit));
        self.steward_idle_since
            .retain(|(_, id, ..)| units.contains(id));
        self.navy = Default::default();
        self.conquests.cut(&units);
        self.intelligence.cut(&self.buildings, place);
        self.relics.cut(&units, &buildings);

        if let Some(resources) = &mut self.resources {
            let near = |id: u64| place.contains(resource_tile(id));
            resources.changes.retain(|change| near(change.id));
            resources.recovery.retain(|&(_, id)| near(id));
            // Counters of a match that only ever took from these.
            resources.replenished = resources.changes.len() as u64;
            resources.revision = 2 * resources.replenished;
        }

        self.animals.retain(|animal| inside(animal.position));
        self.carcasses.retain(|dead| inside(dead.animal.position));
        self.trades.retain(|run| units.contains(&run.unit));
        self.castle_guards
            .retain(|(soldier, vassal, _)| units.contains(soldier) && units.contains(vassal));
        self.vassal_released.retain(|id| units.contains(id));
        self.labour.cut(|id| units.contains(id));
        self.transport_trips
            .retain(|(ship, _)| units.contains(ship));
        for (_, trip) in &mut self.transport_trips {
            trip.passengers.retain(|id| units.contains(id));
        }
        // Squares of land the place touches keep their numbers, awake or not.
        self.wildlife_ranges.retain(|((x, y), _)| {
            x * RANGE_TILES < place.max.x
                && (x + 1) * RANGE_TILES > place.min.x
                && y * RANGE_TILES < place.max.y
                && (y + 1) * RANGE_TILES > place.min.y
        });
        self.projectiles
            .retain(|shot| inside(shot.from) && inside(shot.to));

        let realms: BTreeSet<PlayerId> = self
            .units
            .iter()
            .map(|u| u.unit.player)
            .chain(self.buildings.iter().map(|b| b.player))
            .collect();
        self.explored.retain(|(player, _)| realms.contains(player));
        self.building_memory.clear();
        self.resource_memory.clear();
        // Many cuts stay alive together while the next late game loads. A fresh copy of the
        // small cut releases all the original vector capacities, including nested records (#3025).
        self.compact_cut()
    }

    fn compact_cut(&self) -> Self {
        self.clone()
    }

    /// The same moment, hardly different: everybody outdoors stands up to an eighth of a tile
    /// elsewhere on the same tile, as `draw` says, and plans the way again from there. Two games
    /// that start so differ by chance alone.
    pub fn nudge(&mut self, mut draw: impl FnMut() -> [i32; 2]) {
        const FARTHEST: i32 = aoe_core::FIXED_SUBUNITS_PER_TILE / 8;
        for record in &mut self.units {
            if record.garrison_in.is_some() || record.embarked_in.is_some() {
                continue;
            }
            let [dx, dy] = draw().map(|n| n.rem_euclid(2 * FARTHEST + 1) - FARTHEST);
            let at = record.unit.position;
            let moved = WorldPosition::new(at.x + dx, at.y + dy);
            if moved.tile_floor() == at.tile_floor() {
                record.unit.position = moved;
                record.unit.previous_position = moved;
            }
            record.route = None;
        }
        for group in &mut self.formations {
            group.route = None;
        }
    }

    /// Whether `a` and `b` are at war: one of them calls the other an enemy.
    pub fn at_war(&self, a: PlayerId, b: PlayerId) -> bool {
        let calls = |from, to| {
            self.stances
                .iter()
                .find(|&&(one, other, _)| (one, other) == (from, to))
                .is_none_or(|&(.., stance)| stance == DiplomaticStance::Enemy)
        };
        let truce = self.peace.until(a, b, self.tick).is_some();
        a != b && !truce && (calls(a, b) || calls(b, a))
    }
}
