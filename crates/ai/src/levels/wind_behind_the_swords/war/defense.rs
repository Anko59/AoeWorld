//! The reserve at home.
use super::super::{Ai, Turn, near, toward};
use super::Threat;
use aoe_sdk::{TileCoord, Unit, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// The reserve: together under the arrows against more, out in the fields against fewer.
    /// Whoever is far away walks home in every case.
    pub(super) fn defend(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        reserve: &[Unit],
        raiders: &[Unit],
        threat: Threat,
    ) {
        let Threat {
            alarm,
            guard,
            danger,
        } = threat;
        let world = turn.world;
        let (engaged, at, fight) = if let Some(alarm) = alarm.filter(|_| danger > guard * 1.15) {
            let close: Vec<Unit> = raiders
                .iter()
                .filter(|e| near(e.tile(), home, 11))
                .copied()
                .collect();
            (
                self.fight(turn, reserve, &close, 10),
                toward(home, alarm, 4),
                false,
            )
        } else if let Some(alarm) = alarm.filter(|a| {
            // Whoever runs first into a real raid dies alone: 33 fell so for 24. Unless Villagers
            // are dying or the enemy is upon them, they draw up out of reach and charge together.
            let post = toward(*a, home, 15);
            let up = reserve.iter().filter(|u| near(u.tile(), *a, 19)).count();
            let struck = reserve.iter().filter(|u| near(u.tile(), *a, 7)).count();
            danger > 7.0
                && self.worker_losses.len() < 3
                && !near(*a, home, 17)
                && struck < 4
                && up * 2 < reserve.iter().filter(|u| near(u.tile(), post, 60)).count()
        }) {
            let close: Vec<Unit> = raiders
                .iter()
                .filter(|e| near(e.tile(), home, 12))
                .copied()
                .collect();
            (
                self.fight(turn, reserve, &close, 10),
                toward(alarm, home, 15),
                false,
            )
        } else if !raiders.is_empty() || alarm.is_some() {
            let engaged = self.fight(turn, reserve, raiders, 18);
            let at = raiders
                .iter()
                .min_by_key(|e| (!e.is_military(), distance_squared(e.tile(), home), e.id()))
                .map(Unit::tile)
                .or(alarm)
                .unwrap_or(home);
            (engaged, at, true)
        } else {
            let to = self.goal(home).unwrap_or_else(|| {
                let (w, h) = world.map_size();
                TileCoord::new(w / 2, h / 2)
            });
            (BTreeSet::new(), toward(home, to, 9), true)
        };
        let free: Vec<Unit> = reserve
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();
        let mut at = self.standable(world, at);
        if world.land_known(home) && !world.land_reachable(home, at) {
            at = self.standable(world, home);
        }
        self.march(turn, &free, at, 6, fight);
    }
}
