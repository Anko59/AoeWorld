//! What is looked at while a fortified town is attacked.
use super::scene::{Buildings, CALM_SECONDS, dead, finished, share, villagers};
use super::towns::is_work;
use aoe_core::{EntityId, PlayerId};
use aoe_simulation::{BuildingKind, GameWorld};

const SIEGE_SECONDS: u64 = 20 * 60;

pub(super) struct Siege {
    /// The men who attack, and those who defend.
    pub armies: [Vec<EntityId>; 2],
    folk: Vec<EntityId>,
    /// The town's finished buildings without its Farms: at the start, and what is left.
    stood: Buildings,
    stand: Buildings,
    breach: Option<u64>,
    last_fall: Option<u64>,
    alive: usize,
    /// The last second somebody or something fell.
    stirred: u64,
}

fn works(of: &Buildings) -> usize {
    of.iter().filter(|(_, kind)| is_work(*kind)).count()
}

impl Siege {
    pub fn new(world: &GameWorld, realm: PlayerId, armies: &[Vec<EntityId>; 2]) -> Self {
        let mut stood = finished(world, realm);
        stood.retain(|(_, kind)| *kind != BuildingKind::Farm);
        Self {
            armies: armies.clone(),
            folk: villagers(world, realm),
            stand: stood.clone(),
            stood,
            breach: None,
            last_fall: None,
            alive: armies.iter().map(Vec::len).sum(),
            stirred: 0,
        }
    }

    /// True when the attack is over: no attacker lives, or nobody and nothing falls any more.
    pub fn look(&mut self, world: &GameWorld, second: u64) -> bool {
        let before = self.stand.len();
        let breach = &mut self.breach;
        self.stand.retain(|&(id, kind)| {
            let stands = world.building(id).is_some();
            if !stands && is_work(kind) {
                breach.get_or_insert(second);
            }
            stands
        });
        if self.stand.len() < before {
            self.last_fall = Some(second);
            self.stirred = second;
        }
        let [attack, defend] = [0, 1].map(|side| {
            let army = &self.armies[side];
            army.len() - dead(world, army)
        });
        if attack + defend < self.alive {
            self.alive = attack + defend;
            self.stirred = second;
        }
        // A wall takes longer to fall than a man.
        attack == 0 || second >= SIEGE_SECONDS.min(self.stirred + 2 * CALM_SECONDS)
    }

    pub fn figures(&self, world: &GameWorld, mut put: impl FnMut(&str, f64)) {
        let (all, left) = (works(&self.stood), works(&self.stand));
        put("works", share(all - left, all));
        let razed = self.stood.len() - self.stand.len();
        put("razed", share(razed, self.stood.len()));
        let groups = [
            ("lost_attackers", &self.armies[0]),
            ("lost_defenders", &self.armies[1]),
            ("killed", &self.folk),
        ];
        for (id, men) in groups {
            if !men.is_empty() {
                put(id, share(dead(world, men), men.len()));
            }
        }
        let center = |(_, kind): &(EntityId, BuildingKind)| *kind == BuildingKind::TownCenter;
        put("taken", f64::from(u8::from(!self.stand.iter().any(center))));
        for (id, second) in [("breach", self.breach), ("last", self.last_fall)] {
            if let Some(second) = second {
                put(id, second as f64);
            }
        }
    }
}
