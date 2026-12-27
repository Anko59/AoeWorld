//! What the war knows: the worth of soldiers, whom to attack and what of his to break.
use super::super::{Ai, Known, Turn, gap, near};
use super::{Host, Profile, fort, harmless, trains};
use aoe_sdk::{BuildingKind as B, EntityId, TileCoord, Unit, UnitKind, distance_squared, rules};
use std::collections::BTreeMap;

impl Ai {
    /// The public tables are searched on every question, so the answers are kept.
    pub(in crate::levels::storm_and_tide) fn profile(&mut self, kind: UnitKind) -> Profile {
        *self.war.profiles.entry(kind as u16).or_insert_with(|| {
            let p = rules::unit_profile(kind);
            let cost = rules::unit_cost(kind);
            let price = cost.food + cost.wood + cost.gold;
            let rider = rules::unit_counter_bonus(UnitKind::Spearman, kind) > 5;
            // A Knight rides down more Archers than his price says; a ram fights nobody.
            let edge = if p.siege {
                0.3
            } else if rider && price > 90 {
                1.8
            } else {
                1.0
            };
            Profile {
                line: p.line,
                siege: p.siege,
                naval: p.naval,
                // Every blade has a range of 1 in these tables.
                ranged: p.range >= 3,
                rider,
                worth: if price > 0 {
                    f64::from(price) / 70.0 * edge
                } else {
                    1.0
                },
            }
        })
    }

    pub(in crate::levels::storm_and_tide) fn worth(&mut self, units: &[Unit]) -> f64 {
        units
            .iter()
            .map(|u| self.profile(u.kind()).worth * (0.3 + 0.7 * f64::from(u.health())))
            .sum()
    }

    /// The victims of all hosts but one.
    pub(super) fn taken(&self, but: usize) -> Vec<u64> {
        self.war
            .hosts
            .iter()
            .enumerate()
            .filter(|(i, h)| *i != but && !h.front.is_empty())
            .filter_map(|(_, h)| h.victim)
            .collect()
    }

    /// The nearest thing to conquer, seen from `from`.
    pub(super) fn goal(&self, from: TileCoord) -> Option<TileCoord> {
        self.known
            .values()
            .filter(|k| !harmless(k.kind))
            .map(Known::center)
            .min_by_key(|c| (distance_squared(*c, from), *c))
    }

    /// Whom to attack: near, able to train, weak, not feared, not another host's.
    pub(super) fn next_victim(
        &self,
        from: TileCoord,
        base: TileCoord,
        others: &[u64],
    ) -> Option<u64> {
        let mut burden: BTreeMap<u64, f64> = BTreeMap::new();
        for k in self.known.values().filter(|k| k.kind == B::Castle) {
            *burden.entry(k.owner).or_default() += 25.0;
        }
        for f in self.pack.foes.values() {
            *burden.entry(f.owner).or_default() += f.worth * 0.35;
        }
        self.known
            .iter()
            .filter(|(id, k)| !harmless(k.kind) && !self.bad_target(**id))
            .map(|(_, k)| {
                let mut score = gap(k.center(), from) + 0.3 * gap(k.center(), base);
                score += burden.get(&k.owner).copied().unwrap_or(0.0).min(90.0);
                if self.war.fears(k.owner) {
                    score += 250.0;
                }
                // Each host its own realm, as long as there is another one.
                if others.contains(&k.owner) {
                    score += 500.0;
                }
                if !trains(k.kind) {
                    score += 150.0;
                }
                (score, k.owner)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, owner)| owner)
    }

    /// Whoever of this realm was seen lately: Villagers for four minutes, soldiers for two.
    pub(super) fn remnant(
        &self,
        now: u64,
        hz: u64,
        owner: u64,
        from: TileCoord,
    ) -> Option<TileCoord> {
        let people = self
            .pack
            .prey
            .values()
            .filter(|p| p.2 == owner && now < p.1 + 240 * hz)
            .map(|p| p.0);
        let arms = self
            .pack
            .foes
            .values()
            .filter(|f| f.owner == owner && now < f.at + 120 * hz && !near(f.tile, from, 5))
            .map(|f| f.tile);
        people
            .chain(arms)
            .filter(|t| near(*t, from, 110))
            .min_by_key(|t| (distance_squared(*t, from), *t))
    }

    /// The realm under attack stays the same until nobody of it is left that we know of.
    pub(super) fn keep_victim(
        &self,
        turn: &Turn<'_>,
        host: &mut Host,
        others: &[u64],
        from: TileCoord,
        home: TileCoord,
    ) {
        if let Some(victim) = host.victim {
            let rest = |heart: bool| {
                self.known.iter().any(|(id, k)| {
                    k.owner == victim
                        && !harmless(k.kind)
                        && !self.bad_target(*id)
                        && (!heart || trains(k.kind))
                })
            };
            if rest(true) {
                host.heart = turn.now;
                return;
            }
            // Houses and camps: his last people are near them, but not for ever.
            let left = self.remnant(turn.now, turn.hz, victim, from).is_some();
            let patience = if left { 240 } else { 60 };
            if (left || rest(false)) && turn.now < host.heart + patience * turn.hz {
                return;
            }
        }
        host.victim = self.next_victim(from, home, others);
        host.heart = turn.now;
    }

    /// The victim's next building: what trains units long before houses.
    pub(super) fn choose(
        &self,
        host: &Host,
        from: TileCoord,
        strong: bool,
    ) -> Option<(EntityId, Known)> {
        let shooters: Vec<TileCoord> = if strong {
            Vec::new()
        } else {
            self.known
                .values()
                .filter(|k| fort(k.kind))
                .map(Known::center)
                .collect()
        };
        self.known
            .iter()
            .filter(|(id, k)| {
                Some(k.owner) == host.victim && !harmless(k.kind) && !self.bad_target(**id)
            })
            .filter(|(_, k)| !shooters.iter().any(|s| near(*s, k.center(), 11)))
            .min_by_key(|(id, k)| {
                let mut score = gap(k.center(), from) as i64;
                score += match k.kind {
                    B::TownCenter => -20,
                    B::Castle => 20,
                    B::Dock => 25,
                    B::Barracks | B::ArcheryRange | B::Stable | B::SiegeWorkshop => -6,
                    B::Monastery | B::Market | B::Wonder => 6,
                    B::House => 90,
                    _ => 70,
                };
                if host.target == Some(**id) {
                    score -= 10;
                }
                (score, **id)
            })
            .map(|(id, k)| (*id, *k))
    }

    /// How strong whoever attacks this realm has to be: what was seen lately, or what beat us.
    pub(super) fn demand(&self, owner: u64) -> f64 {
        let lesson = self.war.beaten.get(&owner).map_or(0.0, |(worth, _)| *worth);
        self.foe_strength(Some(owner)).max(lesson)
    }
}
