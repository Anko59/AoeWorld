//! What the view showed: the kinds of soldiers, the foes and the prey.
use super::super::{Ai, Turn, dangerous, near};
use super::Profile;
use aoe_sdk::{Unit, UnitKind, rules};
use std::collections::BTreeMap;

impl Ai {
    /// The public tables are searched on every question, so the answers are kept.
    pub fn enemy_profile(&mut self, kind: UnitKind) -> Profile {
        *self.war.profiles.entry(kind as u16).or_insert_with(|| {
            let cost = rules::unit_cost(kind);
            let rider = rules::unit_counter_bonus(UnitKind::Spearman, kind) > 5;
            assess(
                rules::unit_profile(kind),
                cost.food + cost.wood + cost.gold,
                rider,
            )
        })
    }

    pub fn profile(&mut self, kind: UnitKind) -> Profile {
        self.own_profiles
            .get(&(kind as u16))
            .copied()
            .unwrap_or_else(|| self.enemy_profile(kind))
    }

    /// Keep observations of our army separate from estimates for other seats.
    pub(super) fn introduce(&mut self, turn: &Turn<'_>, soldiers: &[Unit]) {
        let Some(civ) = turn.world.civilisation() else {
            return;
        };
        for u in soldiers {
            let kind = u.kind();
            if self.own_profiles.contains_key(&(kind as u16)) {
                continue;
            }
            let Some(p) = civ.unit_profile(kind) else {
                continue;
            };
            let cost = civ.unit_cost(kind, &[]);
            let rider = rules::unit_counter_bonus(UnitKind::Spearman, kind) > 5
                || (u.state.can_auto_scout && u.state.kind.default_class() != Some(6));
            let profile = assess(p, cost.food + cost.wood + cost.gold, rider);
            self.own_profiles.insert(kind as u16, profile);
        }
    }

    pub fn worth(&mut self, units: &[Unit]) -> f64 {
        Self::group_worth(units, |kind| self.profile(kind))
    }

    pub(super) fn enemy_worth(&mut self, units: &[Unit]) -> f64 {
        Self::group_worth(units, |kind| self.enemy_profile(kind))
    }

    fn group_worth(units: &[Unit], mut profile: impl FnMut(UnitKind) -> Profile) -> f64 {
        units
            .iter()
            .map(|u| profile(u.kind()).worth * (0.3 + 0.7 * f64::from(u.health())))
            .sum()
    }

    /// Remembers whom the view showed: Villagers to hunt, soldiers to reckon with.
    pub(super) fn watch(&mut self, turn: &Turn<'_>, soldiers: &[Unit], enemies: &[Unit]) {
        for e in enemies {
            let owner = self.owner_index(e.owner());
            if e.kind() == UnitKind::Villager {
                self.war.prey.insert(e.id(), (owner, e.tile(), turn.now));
            } else if dangerous(turn.world, e) {
                let p = self.enemy_profile(e.kind());
                if p.rider {
                    self.war.riders.insert(e.id(), turn.now);
                }
                self.war
                    .foes
                    .insert(e.id(), (owner, turn.now, p.worth, e.kind()));
            }
        }
        let (now, hz) = (turn.now, turn.hz);
        let dead = &self.fallen;
        self.war
            .foes
            .retain(|id, f| now < f.1 + 240 * hz && !dead.contains(id));
        self.war
            .riders
            .retain(|id, at| now < *at + 450 * hz && !dead.contains(id));
        self.war.prey.retain(|id, (_, tile, at)| {
            now < *at + 200 * hz
                && !dead.contains(id)
                && (now < *at + 2 * hz || !soldiers.iter().any(|s| near(s.tile(), *tile, 4)))
        });
        self.fallen.clear();
    }

    /// Enemy riders, bowmen and blades on foot seen in the last minutes.
    pub fn foes_seen(&mut self) -> (usize, usize, usize) {
        let kinds: Vec<UnitKind> = self.war.foes.values().map(|f| f.3).collect();
        let (mut bows, mut blades) = (0, 0);
        for kind in kinds {
            let p = self.enemy_profile(kind);
            if p.rider || p.siege {
                continue;
            } else if p.ranged {
                bows += 1;
            } else {
                blades += 1;
            }
        }
        (self.war.riders.len(), bows, blades)
    }

    /// The army of one realm, or of the strongest one, as far as it was seen lately.
    pub fn foe_strength(&self, owner: Option<u64>) -> f64 {
        let mut sums: BTreeMap<u64, f64> = BTreeMap::new();
        for (who, _, worth, _) in self.war.foes.values() {
            *sums.entry(*who).or_default() += worth;
        }
        match owner {
            Some(owner) => sums.get(&owner).copied().unwrap_or(0.0),
            None => sums.into_values().fold(0.0, f64::max),
        }
    }
}

fn assess(p: rules::UnitProfile, price: u32, rider: bool) -> Profile {
    let ranged = p.range >= 3;
    // A Knight rides down more men than his price says; a ram fights nobody.
    let edge = if p.siege {
        0.3
    } else if rider && !ranged && price > 90 {
        1.6
    } else {
        1.0
    };
    Profile {
        line: p.line,
        siege: p.siege,
        naval: p.naval,
        // The table says 1 for every blade.
        ranged,
        rider,
        worth: if price > 0 {
            f64::from(price) / 70.0 * edge
        } else {
            1.0
        },
    }
}
