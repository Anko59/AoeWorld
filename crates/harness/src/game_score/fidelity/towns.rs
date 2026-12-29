//! The search for towns: quiet ones of a size, late ones that live on Farms, raided ones,
//! fortified ones under attack, and Docks whose boats fish.
use super::moments::{AROUND, Cast, Found, Game, Man, is_warship};
use super::scenarios::Size;
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, ConstructionState, UnitKind, UnitRecord};
use std::collections::BTreeMap;

/// Villagers of a late town; of a raided one also fewer.
const LATE: std::ops::RangeInclusive<usize> = 35..=400;
const RAIDED: std::ops::RangeInclusive<usize> = 11..=400;
/// Enemies of a raid: more are an attack on the town.
const RAIDERS: std::ops::RangeInclusive<usize> = 3..=60;

/// Men who attack a fortified town, and the walls, Towers and Castles that make it one.
const ATTACKERS: std::ops::RangeInclusive<usize> = 30..=5_000;
const WORKS: usize = 3;

/// Boats that make a fishery.
const BOATS: usize = 3;

/// The ground around the corner of a Town Center or a Dock.
fn around(at: TileCoord) -> TileRect {
    TileRect::new(
        TileCoord::new(at.x - AROUND, at.y - AROUND),
        TileCoord::new(at.x + AROUND, at.y + AROUND),
    )
}

/// What an attacker has to break: a wall, a gate, a Tower or a Castle.
pub(super) fn is_work(kind: BuildingKind) -> bool {
    kind.is_barrier() || kind.is_tower() || kind == BuildingKind::Castle
}

/// A Town Center with a Steward, and who stands around it.
struct Town<'a> {
    realm: PlayerId,
    place: TileRect,
    villagers: usize,
    enemies: Vec<&'a Man>,
}

impl Town<'_> {
    fn found(&self, off: f64) -> Found {
        let raiders = self.enemies.iter().map(|man| man.id).collect();
        Found {
            place: self.place,
            cast: Cast::Town(self.realm, raiders),
            off,
        }
    }
}

impl Game {
    /// Every town with a Steward that no person owns.
    fn towns<'a>(&self, men: &'a [Man]) -> Vec<Town<'a>> {
        let mut folk: BTreeMap<PlayerId, Vec<&UnitRecord>> = BTreeMap::new();
        for unit in &self.world.units {
            if matches!(unit.unit.kind, UnitKind::Villager | UnitKind::Steward) {
                folk.entry(unit.unit.player).or_default().push(unit);
            }
        }
        let mut towns = Vec::new();
        for center in &self.world.buildings {
            if center.kind != BuildingKind::TownCenter
                || center.state != ConstructionState::Complete
                || self.people.contains(&center.player)
            {
                continue;
            }
            let place = around(center.footprint.min);
            let lives = |kind: UnitKind| {
                let own = folk.get(&center.player).into_iter().flatten();
                own.filter(|u| u.unit.kind == kind)
                    .filter(|u| {
                        u.garrison_in == Some(center.id)
                            || place.contains(u.unit.position.tile_floor())
                    })
                    .count()
            };
            if lives(UnitKind::Steward) > 0 {
                towns.push(Town {
                    realm: center.player,
                    place,
                    villagers: lives(UnitKind::Villager),
                    enemies: men
                        .iter()
                        .filter(|man| place.contains(man.tile))
                        .filter(|man| self.world.at_war(center.player, man.player))
                        .collect(),
                });
            }
        }
        towns
    }

    /// Finished buildings of a town of the kinds asked for.
    fn standing(&self, town: &Town, wanted: impl Fn(BuildingKind) -> bool) -> usize {
        let all = self.world.buildings.iter();
        all.filter(|b| b.player == town.realm && wanted(b.kind))
            .filter(|b| b.state == ConstructionState::Complete)
            .filter(|b| town.place.contains(b.footprint.min))
            .count()
    }

    /// Towns of `size` with no enemy in sight.
    pub fn quiet_towns(&self, size: Size) -> Vec<Found> {
        let men = self.soldiers();
        let towns = self.towns(&men).into_iter();
        towns
            .filter(|town| town.enemies.is_empty())
            .filter_map(|town| Some(town.found(size.off(town.villagers)?)))
            .collect()
    }

    /// Towns with no enemy in sight and a Farm for every other villager, those with the most first.
    pub fn late_towns(&self) -> Vec<Found> {
        let men = self.soldiers();
        let towns = self.towns(&men).into_iter();
        towns
            .filter(|town| town.enemies.is_empty() && LATE.contains(&town.villagers))
            .filter_map(|town| {
                let farms = self.standing(&town, |kind| kind == BuildingKind::Farm);
                (farms * 2 >= town.villagers).then(|| town.found(1.0 / farms as f64))
            })
            .collect()
    }

    /// Towns with a few enemies in them who strike, those with the most of them first.
    pub fn raids(&self) -> Vec<Found> {
        let men = self.soldiers();
        let towns = self.towns(&men).into_iter();
        towns
            .filter(|town| RAIDED.contains(&town.villagers))
            .filter(|town| RAIDERS.contains(&town.enemies.len()))
            .filter_map(|town| {
                let strike = town.enemies.iter().filter(|man| man.fights).count();
                (strike > 0).then(|| town.found(1.0 / strike as f64))
            })
            .collect()
    }

    /// A working community already within reach of a raiding party.
    pub fn alarms(&self) -> Vec<Found> {
        let soldiers = self.soldiers();
        let files: BTreeMap<_, _> = self.world.units.iter().map(|r| (r.unit.id, r)).collect();
        let working = self.outdoors(|kind| kind == UnitKind::Villager);
        self.towns(&soldiers)
            .into_iter()
            .filter_map(|town| {
                let jobs = working
                    .iter()
                    .filter(|v| {
                        v.player == town.realm
                            && town.place.contains(v.tile)
                            && super::encounters::raid::working(files[&v.id].unit.task)
                    })
                    .count();
                if jobs < 3 {
                    return None;
                }
                let enemies: Vec<_> = town
                    .enemies
                    .iter()
                    .flat_map(|man| files[&man.id].file_ids())
                    .collect();
                RAIDERS.contains(&enemies.len()).then_some(Found {
                    place: town.place,
                    cast: Cast::Town(town.realm, enemies),
                    off: 1.0 / jobs as f64,
                })
            })
            .collect()
    }

    /// Docks with fishing boats of their realm around and no enemy ship in sight, those with the
    /// most boats first.
    pub fn fisheries(&self) -> Vec<Found> {
        let boats = self.outdoors(|kind| kind == UnitKind::FishingShip);
        let warships = self.outdoors(is_warship);
        let docks = self.world.buildings.iter().filter(|b| {
            b.kind == BuildingKind::Dock
                && b.state == ConstructionState::Complete
                && !self.people.contains(&b.player)
        });
        docks
            .filter_map(|dock| {
                let place = around(dock.footprint.min);
                let own = boats.iter().filter(|boat| boat.player == dock.player);
                let own = own.filter(|boat| place.contains(boat.tile)).count();
                let quiet = !warships.iter().any(|ship| {
                    place.contains(ship.tile) && self.world.at_war(dock.player, ship.player)
                });
                (own >= BOATS && quiet).then(|| Found {
                    place,
                    cast: Cast::Fishery(dock.player),
                    off: 1.0 / own as f64,
                })
            })
            .collect()
    }

    /// Fortified towns with an enemy army in them of which a tenth strikes at least; where more
    /// strike and more is to be broken comes first.
    pub fn sieges(&self) -> Vec<Found> {
        self.assaults(*ATTACKERS.start(), WORKS)
    }

    /// Attacks on towns by at least `attackers` men, on towns with at least `works` works.
    pub(super) fn assaults(&self, attackers: usize, works: usize) -> Vec<Found> {
        let men = self.soldiers();
        let mut found = Vec::new();
        for town in self.towns(&men) {
            let strike = town.enemies.iter().filter(|man| man.fights).count();
            let standing = self.standing(&town, is_work);
            if !(attackers..=*ATTACKERS.end()).contains(&town.enemies.len())
                || strike * 10 < town.enemies.len()
                || standing < works
            {
                continue;
            }
            let attack = town.enemies.iter().map(|man| man.id).collect();
            let own = men.iter().filter(|man| man.player == town.realm);
            let defend = own.filter(|man| town.place.contains(man.tile));
            let armies = [attack, defend.map(|man| man.id).collect()];
            found.push(Found {
                place: town.place,
                cast: Cast::Siege(town.realm, armies),
                off: 1.0 / (strike * standing.max(1)) as f64,
            });
        }
        found
    }
}
