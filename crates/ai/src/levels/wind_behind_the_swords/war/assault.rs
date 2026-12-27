//! A host before its target.
use super::super::{Ai, Turn, gap, near, toward};
use super::{Blow, fort, mean};
use aoe_sdk::{BuildingKind as B, TileCoord};

impl Ai {
    /// The last stretch to the building, and the blows at it.
    pub(super) fn assault(&mut self, turn: &mut Turn<'_>, home: TileCoord, blow: Blow<'_>) {
        let Blow {
            center,
            id,
            k,
            free,
            rams,
            hewers,
            waits,
        } = blow;
        let world = turn.world;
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
            // Arrows hardly scratch a wall and a fort shoots back: the bows stand outside its reach
            // and shoot whoever comes out at the swords.
            let shot = self.covered(k.center()) && hewers >= 8;
            let mut hands = Vec::new();
            let mut behind = Vec::new();
            for u in free {
                let p = self.profile(u.kind());
                if !p.siege && (!led || shot && p.ranged) {
                    behind.push(*u);
                } else if u.state.attack_target != Some(id)
                    && self.fresh(u, k.center(), turn.now, 5 * turn.hz)
                {
                    hands.push(u.id());
                }
            }
            if !behind.is_empty() {
                let side = if near(center, k.center(), 5) {
                    home
                } else {
                    center
                };
                let post = self.standable(world, toward(k.center(), side, 13));
                self.march(turn, &behind, post, 5, true);
            }
            // Rams never stop hitting the building.
            for u in rams {
                if u.state.attack_target != Some(id) && !hands.contains(&u.id()) && u.idle() {
                    hands.push(u.id());
                }
            }
            self.strike(turn, hands, id, true);
            return;
        }
        // Walk in legs, so that the swords do not leave the rams behind.
        let leg = if waits {
            center
        } else if gap(center, k.center()) > 34.0 {
            let ahead = if rams.is_empty() { center } else { mean(rams) };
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
        self.march(turn, free, leg, 3, true);
    }
}
