//! A late AI frontier with three to five realms. Keep the actual towns and armies,
//! seat the missing offices, and contest the town at the centre.
use super::super::moments::{Cast, Found, Game, Moment};
use super::super::scene::{Figures, everybody, share};
use super::BoxError;
use aoe_core::{ConquestKind, EntityId, PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, ConstructionState, GameWorld, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

impl Game {
    pub fn frontiers(&self) -> Vec<Found> {
        if !self.public || !self.late {
            return Vec::new();
        }
        let men = self.soldiers();
        let files: BTreeMap<_, _> = self.world.units.iter().map(|r| (r.unit.id, r)).collect();
        let towns: Vec<_> = self
            .world
            .buildings
            .iter()
            .filter(|b| {
                b.kind == BuildingKind::TownCenter
                    && b.state == ConstructionState::Complete
                    && b.hp > 0
            })
            .collect();
        let mut found = Vec::new();
        for centre in &towns {
            let at = centre.footprint.min;
            for r in [80, 144] {
                let place = TileRect::from_xywh(at.x - r, at.y - r, r * 2, r * 2);
                let fits = |b: TileRect| {
                    place.contains(b.min) && b.max.x <= place.max.x && b.max.y <= place.max.y
                };
                let owners: BTreeSet<_> = towns
                    .iter()
                    .filter(|b| fits(b.footprint))
                    .map(|b| b.player)
                    .collect();
                if !(3..=5).contains(&owners.len()) {
                    continue;
                }
                let mut present = owners.clone();
                present.extend(
                    self.world
                        .buildings
                        .iter()
                        .filter(|b| fits(b.footprint))
                        .map(|b| b.player),
                );
                present.extend(
                    self.world
                        .units
                        .iter()
                        .filter(|u| {
                            u.garrison_in.is_none()
                                && u.embarked_in.is_none()
                                && place.contains(u.unit.position.tile_floor())
                        })
                        .map(|u| u.unit.player),
                );
                if present.len() > 5 {
                    continue;
                }
                let mut armies = [Vec::new(), Vec::new()];
                for man in men.iter().filter(|m| place.contains(m.tile)) {
                    let own = man.player == centre.player;
                    if own
                        || (owners.contains(&man.player)
                            && self.world.at_war(centre.player, man.player))
                    {
                        armies[usize::from(own)].extend(files[&man.id].file_ids());
                    }
                }
                if armies[0].len() < 12 {
                    continue;
                }
                found.push(Found {
                    place,
                    off: r as f64 + 1.0 / armies[0].len() as f64,
                    cast: Cast::Siege(centre.player, armies),
                });
                break;
            }
        }
        found
    }
}

pub(in super::super) struct Frontier {
    towns: Vec<(EntityId, PlayerId)>,
    target: EntityId,
    owner: PlayerId,
    realms: BTreeSet<PlayerId>,
    first: Option<u64>,
    changed: BTreeSet<EntityId>,
    officers: [usize; 3],
    assault: super::assault::Assault,
    events: usize,
}

impl Frontier {
    pub fn begin(world: &mut GameWorld, moment: &Moment) -> Result<Self, BoxError> {
        let Cast::Siege(owner, [attack, _]) = &moment.cast else {
            return Err("missing frontier".into());
        };
        world.deploy_view(moment.place);
        let p = moment.place;
        let at = TileCoord::new((p.min.x + p.max.x) / 2, (p.min.y + p.max.y) / 2);
        let mut target = None;
        let mut towns = Vec::new();
        let mut capitals = BTreeMap::new();
        for b in world
            .buildings()
            .filter(|b| b.kind == BuildingKind::TownCenter && b.hp > 0 && b.is_complete())
        {
            towns.push((b.id, b.player));
            capitals.entry(b.player).or_insert(b.id);
            if b.footprint.min == at && b.player == *owner {
                target = Some(b.id);
            }
        }
        let target = target.ok_or("missing frontier town")?;
        capitals.insert(*owner, target);
        let realms = capitals.keys().copied().collect();
        for (realm, town) in capitals {
            world
                .stage_court(realm, town)
                .map_err(|why| format!("frontier court: {why:?}"))?;
        }
        let assault = super::assault::Assault::begin(world, target, attack)?;
        let mut scene = Self {
            events: world.conquest_events().len(),
            assault,
            towns,
            target,
            owner: *owner,
            realms,
            first: None,
            changed: BTreeSet::new(),
            officers: [0; 3],
        };
        scene.observe(world, 0);
        Ok(scene)
    }
    pub fn observe(&mut self, world: &mut GameWorld, second: u64) {
        if second > 0 && second.is_multiple_of(5) {
            self.assault.retry(world);
        }
        // Preserve a capture and recapture between two observations.
        for event in world.conquest_events().iter().skip(self.events) {
            if event.kind == ConquestKind::SeatCaptured
                && self.towns.iter().any(|&(id, _)| id == event.entity)
            {
                self.changed.insert(event.entity);
                self.first.get_or_insert(second);
            }
        }
        self.events = world.conquest_events().len();
        for &(town, owner) in &self.towns {
            if world.building(town).is_some_and(|b| b.player != owner) {
                self.changed.insert(town);
                self.first.get_or_insert(second);
            }
        }
        if second == 0 {
            for u in everybody(world)
                .into_iter()
                .filter(|u| self.realms.contains(&u.player))
            {
                match u.kind {
                    UnitKind::King => self.officers[0] += 1,
                    UnitKind::Governor if world.governor_card(u.id).is_some() => {
                        self.officers[1] += 1
                    }
                    UnitKind::Steward => self.officers[2] += 1,
                    _ => {}
                }
            }
        }
    }
    pub fn finish(self, world: &mut GameWorld, figures: &mut Figures) {
        let kept = self
            .towns
            .iter()
            .filter(|&&(id, owner)| world.building(id).is_some_and(|b| b.player == owner))
            .count();
        let held = world
            .building(self.target)
            .is_some_and(|b| b.player == self.owner);
        let lost = self.realms.iter().filter(|&&p| world.defeated(p)).count();
        let goods = world
            .take_match_statistics()
            .realms
            .iter()
            .filter(|r| self.realms.contains(&r.player))
            .flat_map(|r| r.deliveries)
            .map(|n| n as f64)
            .sum();
        figures.insert("held".into(), f64::from(u8::from(held)));
        figures.insert("kept".into(), share(kept, self.towns.len()));
        figures.insert("captured".into(), self.changed.len() as f64);
        figures.insert("defeated".into(), lost as f64);
        figures.insert("goods".into(), goods);
        for (key, n) in ["kings", "governors", "stewards"]
            .into_iter()
            .zip(self.officers)
        {
            figures.insert(key.into(), n as f64);
        }
        if let Some(t) = self.first {
            figures.insert("capture".into(), t as f64);
        }
    }
}
