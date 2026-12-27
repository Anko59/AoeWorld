//! Everything one marching host does.
use super::super::{Ai, Known, Turn, gap, near, toward, trains};
use super::combat::stuck;
use super::{Host, Marching, fort, mean};
use aoe_sdk::{BuildingKind as B, TileCoord, Unit, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// Everything a marching host does. Returns where it is.
    pub(super) fn campaign(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        host: &mut Host,
        Marching {
            others,
            front,
            enemies,
            advanced,
        }: Marching<'_>,
    ) -> TileCoord {
        let world = turn.world;
        self.keep_victim(turn, host, others, mean(front), home);
        let aim = host
            .target
            .and_then(|id| self.known.get(&id))
            .map(Known::center)
            .or_else(|| self.goal(mean(front)))
            .unwrap_or(mean(front));
        // The head is the soldier with most company near him, closest to the aim.
        let step = front.len().div_ceil(60).max(1);
        let sample: Vec<TileCoord> = front.iter().step_by(step).map(Unit::tile).collect();
        // Five hundred men do not stand within 18 tiles of anybody.
        let spread = (13 + ((front.len() as f64).sqrt() * 0.8) as i32).max(18);
        let lonely = |at: TileCoord| {
            sample
                .iter()
                .filter(|o| near(**o, at, spread * 2 / 3))
                .count()
                * 3
                < sample.len()
        };
        let leader = front
            .iter()
            .min_by_key(|u| (lonely(u.tile()), distance_squared(u.tile(), aim), u.id()))
            .map_or(home, Unit::tile);
        let (group, late): (Vec<Unit>, Vec<Unit>) =
            front.iter().partition(|u| near(u.tile(), leader, spread));
        let middle = mean(&group);
        // A real soldier's tile: the mean of a group may lie in a forest or a river.
        let center = group
            .iter()
            .min_by_key(|u| (distance_squared(middle, u.tile()), u.id()))
            .map_or(leader, Unit::tile);
        if turn.now < host.rally {
            let post = self.standable(world, toward(home, center, 12));
            self.march(turn, front, post, 8, false);
            return center;
        }

        let close: Vec<Unit> = enemies
            .iter()
            .filter(|e| near(e.tile(), center, spread + 1))
            .copied()
            .collect();
        let armed: Vec<Unit> = close.iter().filter(|e| e.is_military()).copied().collect();
        // Town arrows are part of the matchup too.
        let mut rams: Vec<Unit> = Vec::new();
        for u in &group {
            if self.profile(u.kind()).siege {
                rams.push(*u);
            }
        }
        // Rams soon silence a fort.
        let arrows = self
            .known
            .values()
            .filter(|k| fort(k.kind) && near(k.center(), center, 11))
            .map(|k| if k.kind == B::WatchTower { 1.5 } else { 5.0 })
            .sum::<f64>()
            * if rams.len() >= 2 { 0.5 } else { 1.0 };
        let theirs = self.worth(&armed) + arrows;
        let ours = self.worth(&group);
        let late_worth = self.worth(&late);
        let few = if advanced { 7 } else { 3 };
        let whole = ours + late_worth;
        // Men on foot who turn their backs on riders die without a blow: an even fight is fought.
        let beaten = theirs > 6.0 && whole < theirs * 0.8;
        let owners: BTreeSet<aoe_sdk::PlayerId> = armed.iter().map(Unit::owner).collect();
        // Measured every eight seconds: a new measure in each decision would hide every loss.
        let old = host.measure;
        let due = turn.now >= old.1 + 8 * turn.hz;
        if due {
            host.measure = (whole, turn.now);
        }
        let bloody = due
            && turn.now < old.1 + 14 * turn.hz
            && old.0 > 20.0
            && whole < old.0 * 0.75
            && theirs > whole * 0.7;
        if (owners.len() >= 2 && theirs > ours * 0.75 && front.len() < 160) || bloody {
            // Winning one fight is not enough when a third realm arrives, or when the host
            // has just lost a quarter of itself. Keep the survivors together at home.
            host.rally = turn.now + 45 * turn.hz;
            host.target = None;
            if let Some(victim) = host.victim.take() {
                self.war.feared.insert(victim, turn.now + 180 * turn.hz);
            }
            self.war.retreat_until = turn.now + 30 * turn.hz;
            let post = self.standable(world, toward(home, center, 12));
            self.march(turn, front, post, 8, false);
            return center;
        }
        if beaten && group.len() * 2 < front.len() && !late.is_empty() {
            // A detached head falls back to its own tail. Clearing the whole host here would
            // turn every retreat into a fresh trickle of small, doomed waves.
            let body = self.standable(world, mean(&late));
            self.march(turn, &group, body, 6, false);
            return center;
        }
        if front.len() < few || beaten {
            if let Some(victim) = host.victim.take() {
                self.war.feared.insert(victim, turn.now + 400 * turn.hz);
            }
            host.rally = turn.now + 45 * turn.hz;
            host.target = None;
            self.war.retreat_until = turn.now + 30 * turn.hz;
            let post = self.standable(world, toward(home, center, 10));
            self.march(turn, front, post, 7, false);
            return center;
        }

        // The head waits half a minute for the tail, then goes on for two minutes: those who are
        // behind keep walking after it, nobody is sent home.
        let mut waits = late.len() * 3 > front.len() && turn.now >= host.hurry;
        if waits {
            let since = *host.waiting.get_or_insert(turn.now);
            if turn.now > since + 35 * turn.hz && group.len() >= 12 {
                host.waiting = None;
                host.hurry = turn.now + 120 * turn.hz;
                waits = false;
            }
        } else {
            host.waiting = None;
        }

        // Rams take a Town Center apart under the arrows; swords without them only when they are
        // many.
        let bare_hands = if self.war.ramless { 36 } else { 75 };
        let strong = advanced && rams.len() >= 2 && group.len() >= 14 || group.len() >= bare_hands;
        let covered = rams.len() >= 2 || self.war.ramless;
        let forts: Vec<TileCoord> = self
            .known
            .values()
            .filter(|k| fort(k.kind))
            .map(Known::center)
            .collect();
        // Without rams nobody follows an enemy under the arrows of his fort.
        let mut close = close;
        if !strong {
            close.retain(|e| !forts.iter().any(|f| near(*f, e.tile(), 9)));
        }
        let engaged = self.fight(turn, &group, &close, 12);
        let mut free: Vec<Unit> = group
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();

        let mut target = self.choose(host, center, strong, covered);
        if let Some((id, k)) = target
            && stuck(
                host,
                turn,
                id,
                gap(center, k.center()) as i64,
                !engaged.is_empty(),
            )
        {
            // Shuffling at a river or before a wall is no progress: tear down what is near for
            // a while, and take another realm.
            self.bad_targets.insert(id, turn.now + 240 * turn.hz);
            if let Some(victim) = host.victim.take() {
                self.war.feared.insert(victim, turn.now + 600 * turn.hz);
            }
            host.target = None;
            host.storm = turn.now + 60 * turn.hz;
            self.keep_victim(turn, host, others, center, home);
            target = self.choose(host, center, strong, covered);
        }
        if turn.now < host.storm {
            let close = self
                .known
                .iter()
                .filter(|(id, k)| {
                    near(k.center(), center, 17)
                        && !matches!(k.kind, B::Farm | B::Road | B::Bridge | B::FishTrap)
                        && !self.bad_target(**id)
                })
                .min_by_key(|(id, k)| (distance_squared(k.center(), center), **id))
                .map(|(id, k)| (*id, *k));
            target = close.or(target);
        }
        host.target = target.map(|(id, _)| id);

        // The stragglers walk to the group.
        let meet = self.standable(world, center);
        self.march(turn, &late, meet, 6, true);

        // Villagers who fled are the realm of tomorrow: a squad always hunts them, and everybody
        // does once nothing is left that trains. A small band hunts nobody else.
        let heart = target.is_some_and(|(_, k)| trains(k.kind));
        let victim = host.victim;
        let reach = if strong { 34 } else { 45 };
        let game = self
            .war
            .prey
            .values()
            .filter(|(owner, t, _)| near(*t, center, reach) || (!heart && Some(*owner) == victim))
            .filter(|(_, t, _)| !forts.iter().any(|s| near(*s, *t, 9)))
            .map(|(_, tile, _)| *tile)
            .min_by_key(|t| (distance_squared(*t, center), *t));
        if let Some(tile) = game {
            let to = self.standable(world, tile);
            let to = self.reach(turn, center, to, tile);
            if !heart || !strong {
                self.march(turn, &free, to, 3, true);
                return center;
            }
            if free.len() >= 30 {
                let mut party = Vec::new();
                for u in &free {
                    if party.len() < 8 && !self.profile(u.kind()).siege {
                        party.push(*u);
                    }
                }
                free.retain(|u| !party.iter().any(|p| p.id() == u.id()));
                self.march(turn, &party, to, 3, true);
            }
        }

        let Some((id, k)) = target else {
            if !strong && self.known.values().any(|k| Some(k.owner) == victim) {
                // Only the town itself is left: the band waits outside its arrows.
                let town = self.goal(center).unwrap_or(center);
                let post = self.standable(world, toward(town, center, 14));
                let post = self.reach(turn, center, post, town);
                self.march(turn, &free, post, 4, true);
                return center;
            }
            self.search(turn, home, host, &free, center, waits);
            return center;
        };
        if world.land_known(center)
            && !world.land_reachable(center, self.standable(world, toward(k.center(), center, 6)))
        {
            self.bridge(turn, center, k.center());
        }
        let shown = world.building(id).is_some_and(|b| b.visible);
        if shown && near(k.center(), center, 19) {
            // Before a fort the men follow the rams: whoever comes first gets all the arrows.
            let storm = fort(k.kind) && !rams.is_empty();
            // Four rams need no help against a Castle, only a guard outside its arrows.
            let alone = k.kind == B::Castle && rams.len() >= 4;
            let led = !storm || !alone && rams.iter().any(|u| near(u.tile(), k.center(), 7));
            let mut hands = Vec::new();
            let mut behind = Vec::new();
            for u in &free {
                if !led && !self.profile(u.kind()).siege {
                    behind.push(*u);
                } else if u.state.attack_target != Some(id)
                    && self.fresh(u, k.center(), turn.now, 5 * turn.hz)
                {
                    hands.push(u.id());
                }
            }
            if !behind.is_empty() {
                let post = self.standable(world, toward(k.center(), center, 13));
                self.march(turn, &behind, post, 5, true);
            }
            // Rams never stop hitting the building.
            for u in &rams {
                if u.state.attack_target != Some(id) && !hands.contains(&u.id()) && u.idle() {
                    hands.push(u.id());
                }
            }
            self.strike(turn, hands, id, true);
            return center;
        }
        // Walk in legs, so that the swords do not leave the rams behind.
        let leg = if waits {
            center
        } else if gap(center, k.center()) > 34.0 {
            let ahead = if rams.is_empty() { center } else { mean(&rams) };
            toward(ahead, k.center(), 24)
        } else {
            let side = if fort(k.kind) {
                12
            } else {
                k.area.width().max(k.area.height()) / 2 + 3
            };
            toward(k.center(), center, side)
        };
        let leg = self.standable(world, leg);
        // A straight leg may end in a cul-de-sac: then the known way to the goal itself is walked.
        let post = self.standable(world, k.center());
        let leg = if world.land_known(center)
            && !world.land_reachable(center, leg)
            && world.land_reachable(center, post)
        {
            post
        } else {
            self.reach(turn, center, leg, k.center())
        };
        self.march(turn, &free, leg, 3, true);
        center
    }
}
