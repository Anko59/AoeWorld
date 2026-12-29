//! An assault at a gate and a relief column called back to the Castle.
use super::super::moments::{AROUND, Cast, Found, Game, Moment};
use super::super::scene::Figures;
use super::BoxError;
use aoe_core::{EntityId, Formation, PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, ConstructionState, GameWorld};
use std::collections::{BTreeMap, BTreeSet};

fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl Game {
    pub fn strongholds(&self) -> Vec<Found> {
        let men = self.soldiers();
        let files: BTreeMap<_, _> = self.world.units.iter().map(|r| (r.unit.id, r)).collect();
        let mut found = Vec::new();
        for castle in &self.world.buildings {
            if castle.kind != BuildingKind::Castle || castle.state != ConstructionState::Complete {
                continue;
            }
            let realm = castle.player;
            let at = castle.footprint.min;
            let place = TileRect::from_xywh(at.x - AROUND, at.y - AROUND, 2 * AROUND, 2 * AROUND);
            let mut gate = false;
            let mut wall = false;
            let mut town = false;
            for b in &self.world.buildings {
                if b.player == realm
                    && b.state == ConstructionState::Complete
                    && place.contains(b.footprint.min)
                    && b.footprint.max.x <= place.max.x
                    && b.footprint.max.y <= place.max.y
                {
                    gate |= b.kind.is_gate();
                    wall |= b.kind.is_wall();
                    town |= b.kind == BuildingKind::TownCenter;
                }
            }
            if !(gate && wall && town) {
                continue;
            }
            let mut armies = [Vec::new(), Vec::new()];
            let mut reserves = 0;
            for man in men.iter().filter(|m| place.contains(m.tile)) {
                let own = man.player == realm;
                if own || self.world.at_war(realm, man.player) {
                    let file = files[&man.id].file_ids();
                    if own && distance(at, man.tile) >= 24 && super::line(man.kind) {
                        reserves += files[&man.id].file_ids().count();
                    }
                    armies[usize::from(own)].extend(file);
                }
            }
            if reserves >= 4 && (30..=5000).contains(&armies[0].len()) {
                found.push(Found {
                    place,
                    cast: Cast::Siege(realm, armies),
                    off: 1.0 / reserves as f64,
                });
            }
        }
        found
    }
}

pub(in super::super) struct Relief {
    realm: PlayerId,
    castle: EntityId,
    gate: EntityId,
    at: TileCoord,
    column: Vec<EntityId>,
    arrived: BTreeSet<EntityId>,
    called: usize,
    first: Option<u64>,
    attackers: Vec<EntityId>,
    assault: super::assault::Assault,
}

impl Relief {
    pub fn begin(world: &mut GameWorld, moment: &Moment) -> Result<Self, BoxError> {
        let Cast::Siege(realm, [attack, defend]) = &moment.cast else {
            return Err("missing siege".into());
        };
        world.deploy_view(moment.place);
        let corner = moment.place.min;
        let at = TileCoord::new(corner.x + AROUND, corner.y + AROUND);
        let castle = world
            .buildings()
            .filter(|b| b.player == *realm && b.is_complete())
            .find(|b| b.kind == BuildingKind::Castle && b.footprint.min == at)
            .ok_or("missing Castle")?
            .id;
        let gate = world
            .buildings()
            .filter(|b| b.player == *realm && b.is_complete() && b.kind.is_gate())
            .min_by_key(|b| (distance(b.footprint.min, at), b.id))
            .ok_or("missing gate")?
            .id;
        let column: Vec<_> = defend
            .iter()
            .copied()
            .filter(|&id| {
                world.unit(id).is_some_and(|u| {
                    super::line(u.kind) && distance(u.position.tile_floor(), at) >= 24
                })
            })
            .take(32)
            .collect();
        for &id in &column {
            let _ = world.issue_stop(*realm, id);
        }
        let assault = super::assault::Assault::begin(world, gate, attack)?;
        Ok(Self {
            assault,
            realm: *realm,
            castle,
            gate,
            at,
            column,
            arrived: BTreeSet::new(),
            called: 0,
            first: None,
            attackers: attack.clone(),
        })
    }

    pub fn observe(&mut self, world: &mut GameWorld, second: u64) {
        if second.is_multiple_of(5) {
            self.assault.retry(world);
        }
        if second == 60 {
            let ready: Vec<_> = self
                .column
                .iter()
                .copied()
                .filter(|&id| {
                    world.unit(id).is_some_and(|u| {
                        u.player == self.realm
                            && u.hp > 0
                            && distance(u.position.tile_floor(), self.at) > 12
                    })
                })
                .collect();
            let at = self.at;
            let rally = (-6..=6)
                .flat_map(|y| (-6..=6).map(move |x| TileCoord::new(at.x + x, at.y + y)))
                .filter(|&tile| world.tile_passable(tile))
                .min_by_key(|&tile| distance(tile, at));
            self.column = ready;
            if !self.column.is_empty()
                && let Some(tile) = rally
                && let Ok(goal) = aoe_core::WorldPosition::from_tile_center(tile)
                && world
                    .issue_formation_move(
                        self.realm,
                        &self.column,
                        Formation::Line,
                        goal,
                        false,
                        true,
                    )
                    .is_ok()
            {
                self.called = self.column.len();
            } else {
                self.column.clear();
            }
        }
        if second > 60 {
            for &id in &self.column {
                if world.unit(id).is_some_and(|u| {
                    u.hp > 0
                        && u.player == self.realm
                        && distance(u.position.tile_floor(), self.at) <= 12
                }) {
                    self.arrived.insert(id);
                    self.first.get_or_insert(second - 60);
                }
            }
        }
    }

    pub fn finish(self, world: &mut GameWorld, figures: &mut Figures) {
        let kept = |id| {
            world
                .building(id)
                .is_some_and(|b| b.hp > 0 && b.player == self.realm)
        };
        let disputed = world.field_units().any(|u| {
            u.hp > 0
                && u.player != self.realm
                && distance(u.position.tile_floor(), self.at) <= 12
                && self.attackers.contains(&u.id)
        });
        figures.insert(
            "held".into(),
            f64::from(u8::from(kept(self.castle) && !disputed)),
        );
        figures.insert("gate".into(), f64::from(u8::from(kept(self.gate))));
        figures.insert("castle".into(), f64::from(u8::from(kept(self.castle))));
        figures.insert("called".into(), self.called as f64);
        figures.insert("arrived".into(), self.arrived.len() as f64);
        if let Some(time) = self.first {
            figures.insert("relief".into(), time as f64);
        }
        let goods = world
            .take_match_statistics()
            .realms
            .iter()
            .filter(|r| r.player == self.realm)
            .flat_map(|r| r.deliveries)
            .map(|n| n as f64)
            .sum();
        figures.insert("goods".into(), goods);
    }
}
