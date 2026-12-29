//! Controlled orders on top of a real position. Keep the two armies, the tower, the
//! intervening ground and every bystander. Add the same medical support on both sides.
mod assault;
pub(super) mod crowns;
pub(super) mod field;
pub(super) mod raid;
pub(super) mod relief;
use super::BoxError;
use super::moments::{Cast, Found, Game, Moment};
use super::scene::Figures;
use aoe_core::{EntityId, Formation, PlayerId, TileRect};
use aoe_simulation::{ConstructionState, GameWorld, UnitKind, WorldSnapshot, army_class};
use std::collections::{BTreeMap, BTreeSet};

type Company = Vec<(EntityId, UnitKind)>;
const RADIUS: i32 = 32;

fn line(kind: UnitKind) -> bool {
    matches!(army_class(kind), Some(0..=2))
}

fn mixed(men: &[(EntityId, UnitKind)]) -> bool {
    let kinds: BTreeSet<_> = men
        .iter()
        .filter(|(_, k)| line(*k))
        .filter_map(|(_, k)| army_class(*k))
        .collect();
    let count = men.iter().filter(|(_, k)| line(*k)).count();
    kinds.len() >= 2 && (24..=aoe_core::MAX_FORMATION_MEMBERS).contains(&count)
}

impl Game {
    pub fn mixed(&self) -> Vec<Found> {
        let soldiers = self.soldiers();
        let files: BTreeMap<_, _> = self.world.units.iter().map(|r| (r.unit.id, r)).collect();
        let mut found = Vec::new();
        for tower in &self.world.buildings {
            if !tower.kind.is_tower() || tower.state != ConstructionState::Complete {
                continue;
            }
            let at = tower.footprint.min;
            let place = TileRect::from_xywh(at.x - RADIUS, at.y - RADIUS, 2 * RADIUS, 2 * RADIUS);
            let mut here = BTreeMap::<PlayerId, Company>::new();
            for man in soldiers.iter().filter(|m| place.contains(m.tile)) {
                here.entry(man.player)
                    .or_default()
                    .extend(files[&man.id].file_ids().map(|id| (id, man.kind)));
            }
            let Some(own) = here.remove(&tower.player).filter(|men| mixed(men)) else {
                continue;
            };
            for (enemy, other) in here {
                if !mixed(&other) || !self.world.at_war(enemy, tower.player) {
                    continue;
                }
                let siege = own
                    .iter()
                    .chain(&other)
                    .any(|(_, k)| army_class(*k) == Some(3));
                if !siege {
                    continue;
                }
                let mut sides = [own.clone(), other];
                sides.sort_by_key(|army| std::cmp::Reverse(army.len()));
                let off = (sides[0].len().abs_diff(100) + sides[1].len().abs_diff(100)) as f64;
                found.push(Found {
                    place,
                    cast: Cast::Battle(sides),
                    off,
                });
            }
        }
        found
    }
}

/// A few wounded men on each side so the healers have work even before contact.
pub(super) fn wound(start: &mut WorldSnapshot, cast: &Cast) {
    let Cast::Battle(armies) = cast else { return };
    let heads: BTreeSet<_> = start.units.iter().map(|r| r.unit.id).collect();
    let patients: BTreeSet<_> = armies
        .iter()
        .flat_map(|army| {
            army.iter()
                .filter(|(id, k)| heads.contains(id) && line(*k))
                .take(4)
                .map(|p| p.0)
        })
        .collect();
    for record in &mut start.units {
        if patients.contains(&record.unit.id) {
            record.unit.hp = record.unit.hp.div_ceil(2);
        }
    }
}

pub(super) struct Contact {
    sides: [PlayerId; 2],
    objective: TileRect,
    health: Vec<(EntityId, u16)>,
    recovered: u64,
    towers: Vec<EntityId>,
}

impl Contact {
    pub fn begin(world: &mut GameWorld, moment: &Moment) -> Result<Self, BoxError> {
        let Cast::Battle(armies) = &moment.cast else {
            return Err("missing armies".into());
        };
        world.deploy_view(moment.place);
        let ranks = armies.each_ref().map(|men| {
            men.iter()
                .filter(|(_, k)| line(*k))
                .map(|p| p.0)
                .collect::<Vec<_>>()
        });
        let first = |side: usize| world.unit(ranks[side][0]).ok_or("missing front rank");
        let leaders = [first(0)?, first(1)?];
        for (i, ids) in ranks.iter().enumerate() {
            let player = leaders[i].player;
            let mut monks = 0;
            for id in ids {
                if let Some(unit) = world.unit(*id)
                    && world
                        .spawn_kind(player, UnitKind::Monk, unit.position)
                        .is_ok()
                {
                    monks += 1;
                    if monks == 2 {
                        break;
                    }
                }
            }
            if monks != 2 {
                return Err("no ground for the monks".into());
            }
            world
                .issue_formation_move(
                    player,
                    ids,
                    Formation::Line,
                    leaders[1 - i].position,
                    false,
                    true,
                )
                .map_err(|why| format!("mixed battle: {why:?}"))?;
        }
        let at = moment.place.min;
        let objective = TileRect::from_xywh(at.x + RADIUS - 12, at.y + RADIUS - 12, 25, 25);
        let sides = leaders.map(|u| u.player);
        let towers = world
            .buildings()
            .filter(|b| b.is_complete() && b.kind.is_tower() && sides.contains(&b.player))
            .map(|b| b.id)
            .collect();
        let health = ranks
            .iter()
            .flatten()
            .filter_map(|id| world.unit(*id).map(|u| (*id, u.hp)))
            .collect();
        Ok(Self {
            sides,
            objective,
            health,
            recovered: 0,
            towers,
        })
    }

    pub fn observe(&mut self, world: &GameWorld) {
        for (id, hp) in &mut self.health {
            if let Some(unit) = world.unit(*id) {
                self.recovered += u64::from(unit.hp.saturating_sub(*hp));
                *hp = unit.hp;
            }
        }
    }

    pub fn finish(self, world: &mut GameWorld, figures: &mut Figures) {
        let counts = self.sides.map(|player| {
            world
                .field_units()
                .filter(|u| {
                    u.player == player
                        && u.hp > 0
                        && line(u.kind)
                        && self.objective.contains(u.position.tile_floor())
                })
                .count()
        });
        for (side, name) in ["large", "small"].iter().enumerate() {
            figures.insert(
                format!("holds_{name}"),
                f64::from(u8::from(counts[side] > counts[1 - side])),
            );
        }
        let towers = self
            .towers
            .iter()
            .filter(|id| world.building(**id).is_some())
            .count();
        figures.insert("towers".into(), towers as f64);
        figures.insert("recovered".into(), self.recovered as f64);
        let totals = world.take_match_statistics();
        for (side, name) in ["large", "small"].iter().enumerate() {
            let delivered = totals
                .realms
                .iter()
                .filter(|r| r.player == self.sides[side])
                .flat_map(|r| r.villager_deliveries)
                .map(|n| n as f64)
                .sum();
            figures.insert(format!("goods_{name}"), delivered);
        }
    }
}
