//! Everything a marching host does.
use super::super::volley::arrows;
use super::super::{Ai, Known, Turn, gap, near, toward};
use super::{Host, blade, fort, mean, nearest, trains};
use aoe_sdk::{BuildingKind as B, EntityId, TileCoord, Unit, distance_squared};

impl Ai {
    /// Everything a marching host does. Returns where it is.
    pub(super) fn campaign(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        host: &mut Host,
        others: &[u64],
        front: &[Unit],
        enemies: &[Unit],
    ) -> TileCoord {
        let world = turn.world;
        let from = host.place.unwrap_or_else(|| mean(front));
        self.keep_victim(turn, host, others, from, home);
        let aim = host
            .target
            .and_then(|id| self.known.get(&id))
            .map(Known::center)
            .or_else(|| self.goal(mean(front)))
            .unwrap_or(mean(front));
        // The head is the soldier with most company near him, closest to the aim.
        let step = front.len().div_ceil(60).max(1);
        let sample: Vec<TileCoord> = front.iter().step_by(step).map(Unit::tile).collect();
        let lonely =
            |at: TileCoord| sample.iter().filter(|o| near(**o, at, 12)).count() * 3 < sample.len();
        let leader = front
            .iter()
            .min_by_key(|u| (lonely(u.tile()), distance_squared(u.tile(), aim), u.id()))
            .map_or(home, Unit::tile);
        // Two hundred men cover more ground than fifty.
        let spread = (10.0 + 1.1 * (front.len() as f64).sqrt()).clamp(18.0, 30.0) as i32;
        let (group, late): (Vec<Unit>, Vec<Unit>) =
            front.iter().partition(|u| near(u.tile(), leader, spread));
        // The mean of a crowd round a lake lies in the lake: take the soldier nearest to it.
        let middle = mean(&group);
        let center = group
            .iter()
            .min_by_key(|u| (distance_squared(middle, u.tile()), u.id()))
            .map_or(leader, Unit::tile);

        let close: Vec<Unit> = enemies
            .iter()
            .filter(|e| near(e.tile(), center, spread + 1))
            .copied()
            .collect();
        let armed: Vec<Unit> = close.iter().filter(|e| e.is_military()).copied().collect();
        let theirs = self.worth(&armed);
        let ours = self.worth(&group);
        let late_worth = self.worth(&late);
        if front.len() < 7 || (theirs > 6.0 && (ours + late_worth * 0.5) < 0.8 * theirs) {
            let refuge = self.war.bases[nearest(&self.war.bases, center)];
            let hitter = armed
                .first()
                .map(|e| e.owner())
                .map(|o| self.owner_index(o));
            if let Some(owner) = hitter.or(host.victim) {
                let lesson = 1.3 * theirs.max(self.foe_strength(Some(owner))).max(60.0);
                self.war
                    .beaten
                    .insert(owner, (lesson, turn.now + 480 * turn.hz));
                self.war.feared.insert(owner, turn.now + 400 * turn.hz);
            }
            if let Some(victim) = host.victim.take() {
                self.war.feared.insert(victim, turn.now + 400 * turn.hz);
            }
            host.front.clear();
            for u in front {
                self.war.sent.remove(&u.id());
            }
            self.war.retreat_until = turn.now + 20 * turn.hz;
            let post = self.standable(world, toward(refuge, center, 7));
            self.march(turn, front, post, 5, false);
            return center;
        }

        // Standing for minutes on one spot, whatever the reason, is no war: another realm then.
        match host.halt {
            Some((tile, since)) if near(tile, center, 8) && host.mood != "siege" => {
                if turn.now > since + 140 * turn.hz {
                    if let Some(victim) = host.victim.take() {
                        self.war.feared.insert(victim, turn.now + 600 * turn.hz);
                    }
                    host.target = None;
                    host.halt = None;
                    // Walls and Houses may bar the way: for a while, tear down whatever is near.
                    host.storm = turn.now + 100 * turn.hz;
                    self.keep_victim(turn, host, others, center, home);
                }
            }
            _ => host.halt = Some((center, turn.now)),
        }
        // Who does not catch up in time comes with the next wave; the vanguard walks on.
        let mut straggling = late.len() * 3 > front.len();
        if straggling {
            let since = *host.waiting.get_or_insert(turn.now);
            if turn.now > since + 45 * turn.hz && group.len() >= 24 {
                straggling = false;
            }
        } else {
            host.waiting = None;
        }

        let mut rams: Vec<Unit> = Vec::new();
        let mut blades = 0;
        for u in &group {
            let p = self.profile(u.kind());
            if p.siege {
                rams.push(*u);
            }
            blades += usize::from(blade(&p));
        }
        // Twenty swords hack a Town Center down in a minute; a few bows only die under it.
        let breakers = blades + 8 * rams.len();
        let strong = blades >= 20 || group.len() >= 40 || (rams.len() >= 2 && group.len() >= 14);
        let engaged = self.fight(turn, &group, &close, 12);
        let mut free: Vec<Unit> = group
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();

        let mut target = self.choose(host, center, strong);
        if let Some((id, k)) = target
            && stuck(
                host,
                turn.now,
                turn.hz,
                id,
                gap(center, k.center()) as i64,
                !engaged.is_empty(),
            )
        {
            self.bad_targets.insert(id, turn.now + 240 * turn.hz);
            target = self.choose(host, center, strong);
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
        if !late.is_empty() {
            let meet = self.standable(world, center);
            self.march(turn, &late, meet, 6, true);
        }

        // Villagers who fled are the realm of tomorrow: a party always hunts them, and everybody
        // does once nothing is left that trains.
        let heart = target.is_some_and(|(_, k)| trains(k.kind));
        let around = self
            .pack
            .prey
            .values()
            .map(|p| p.0)
            .filter(|t| near(*t, center, 55))
            .min_by_key(|t| (distance_squared(*t, center), *t));
        let last = if heart {
            None
        } else {
            host.victim
                .and_then(|v| self.remnant(turn.now, turn.hz, v, center))
        };
        if let Some(tile) = last.or(around) {
            let to = self.standable(world, tile);
            let to = self.reach(turn, center, to, tile);
            if !heart {
                host.mood = "hunting";
                self.march(turn, &free, to, 3, true);
                return center;
            }
            // Bows are of little use against stone: a dozen of them goes after the workers.
            if group.len() >= 40 && theirs < ours * 0.4 {
                let mut party = Vec::new();
                for u in &free {
                    let p = self.profile(u.kind());
                    if party.len() < 12 && !p.siege && p.ranged {
                        party.push(*u);
                    }
                }
                free.retain(|u| !party.iter().any(|p| p.id() == u.id()));
                self.march(turn, &party, to, 3, true);
            }
        }

        let Some((id, k)) = target else {
            host.mood = "searching";
            self.search(
                turn,
                home,
                host,
                &free,
                center,
                late.len() * 2 > front.len(),
            );
            return center;
        };
        let post = self.standable(world, toward(k.center(), center, 6));
        let open = !world.land_known(center) || world.land_reachable(center, post);
        if !open {
            self.bridge(turn, center, k.center());
        }
        let shown = world.building(id).is_some_and(|b| b.visible);
        if shown && near(k.center(), center, spread) {
            host.mood = "siege";
            let mut hands = Vec::new();
            // Arrows hardly scratch a wall: while swords and rams break it the bows stand behind
            // them, out of its reach, and shoot whoever comes out.
            let mut behind: Vec<Unit> = Vec::new();
            if breakers >= 14 && fort(k.kind) {
                for u in &free {
                    if self.profile(u.kind()).ranged {
                        behind.push(*u);
                    }
                }
                free.retain(|u| !behind.iter().any(|b| b.id() == u.id()));
                let post = toward(k.center(), center, arrows(k.kind) + 1);
                let post = self.standable(world, post);
                self.march(turn, &behind, post, 4, true);
            }
            for u in &free {
                if u.state.attack_target != Some(id)
                    && self.fresh(u, k.center(), turn.now, 5 * turn.hz)
                {
                    hands.push(u.id());
                }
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
        host.mood = "marching";
        // Walk in legs, so that the fast do not leave the rams behind.
        let leg = if straggling {
            center
        } else if gap(center, k.center()) > 34.0 {
            let held = host.leg.filter(|(goal, leg, until)| {
                near(*goal, k.center(), 2) && turn.now < *until && !near(*leg, center, 9)
            });
            if let Some((_, leg, _)) = held {
                leg
            } else {
                let ahead = if rams.is_empty() { center } else { mean(&rams) };
                // A straight line can end in a cul-de-sac: the route knows the way round.
                let leg = self
                    .waypoint(turn, center, post, 28)
                    .unwrap_or_else(|| toward(ahead, k.center(), 24));
                host.leg = Some((k.center(), leg, turn.now + 9 * turn.hz));
                leg
            }
        } else {
            let side = k.area.width().max(k.area.height()) / 2 + 3;
            toward(k.center(), center, side)
        };
        let leg = self.standable(world, leg);
        let leg = self.reach(turn, center, leg, k.center());
        // Near the enemy the swords walk in front and the bows six tiles behind them.
        let (bows, front): (Vec<Unit>, Vec<Unit>) = if gap(center, k.center()) < 60.0 && blades >= 8
        {
            free.iter().partition(|u| self.profile(u.kind()).ranged)
        } else {
            (Vec::new(), free)
        };
        self.march(turn, &front, leg, 3, true);
        if !bows.is_empty() {
            let rear = self.standable(world, toward(leg, center, 6));
            let rear = self.reach(turn, center, rear, k.center());
            self.march(turn, &bows, rear, 3, true);
        }
        center
    }
}

/// Walking back and forth at a river is movement but no progress: only a new best distance counts.
fn stuck(host: &mut Host, now: u64, hz: u64, id: EntityId, distance: i64, fighting: bool) -> bool {
    if let Some((last, best, since)) = host.anchor
        && last == id
        && best <= distance + 3
        && !fighting
    {
        // A Castle takes rams some minutes.
        let patience = if host.mood == "siege" { 260 } else { 110 };
        if now > since + patience * hz {
            host.anchor = None;
            return true;
        }
    } else {
        host.anchor = Some((id, distance, now));
    }
    false
}
