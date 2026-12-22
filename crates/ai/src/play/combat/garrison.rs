//! The defenders of every town during one raid visit, read once for all the
//! raiders that come near a town other than the raided one.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use super::CombatManager;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::{dist, dist2};
use crate::view::{Tile, Unit};

/// One defender: a soldier, or a scout.
struct Post {
    id: u32,
    at: Tile,
    scout: bool,
}

pub(super) struct Garrison {
    /// Who has neither a target nor an order, by the square they stand in.
    free: BTreeMap<Tile, Vec<Post>>,
    /// Who attacks an enemy already, by that enemy.
    engaged: BTreeMap<u32, Vec<Post>>,
    /// Tiles along one side of a square: `intercept` shares its land checks in the same ones.
    side: i32,
    radius: f64,
}

impl Garrison {
    pub(super) fn read(ctx: &Context<'_>) -> Self {
        let side = ctx.config.combat_engage_tiles;
        let mut garrison = Self {
            free: BTreeMap::new(),
            engaged: BTreeMap::new(),
            side,
            radius: f64::from(ctx.config.defend_radius),
        };
        let soldiers = ctx.army.iter().map(|unit| (unit, false));
        let scouts = ctx.scouts.iter().map(|unit| (unit, true));
        for (unit, scout) in soldiers.chain(scouts).filter(|(unit, _)| unit.alive) {
            let post = Post {
                id: unit.id,
                at: unit.tile(),
                scout,
            };
            if let Some(enemy) = unit.attack_target {
                garrison.engaged.entry(enemy).or_default().push(post);
            } else if !ctx.busy.contains(&unit.id) {
                let square = (unit.x.div_euclid(side), unit.y.div_euclid(side));
                garrison.free.entry(square).or_default().push(post);
            }
        }
        garrison
    }

    /// Sends the nearest free defender of `town` who can reach `raider`,
    /// unless one of them attacks it already.
    ///
    /// The soldiers of a square share one land check, from where its nearest
    /// one stands. So only the nearest of each square is looked at, and the
    /// next one there only when that one may not attack this raider now.
    pub(super) fn send_one(
        &mut self,
        ctx: &mut Context<'_>,
        manager: &CombatManager,
        raider: &Unit,
        town: Tile,
        with_scouts: bool,
    ) -> Result<(), OrderBudgetExhausted> {
        let contact = raider.tile();
        let radius = self.radius;
        let serves = |post: &Post| {
            let close = dist(post.at, contact) <= radius;
            if post.scout {
                with_scouts && close
            } else {
                close || dist(post.at, town) <= radius
            }
        };
        let engaged = self.engaged.get(&raider.id);
        if engaged.is_some_and(|posts| posts.iter().any(serves)) {
            return Ok(());
        }
        // The nearest defender of a square who stands behind `last` in the order of distance.
        let next = |posts: &[Post], last: Option<(i64, u32)>| {
            posts
                .iter()
                .filter(|post| serves(post))
                .map(|post| ((dist2(post.at, contact), post.id), post.at))
                .filter(|&(key, _)| last.is_none_or(|last| key > last))
                .min()
        };
        let mut nearest: BinaryHeap<_> = self
            .free
            .iter()
            .filter(|&(&square, _)| {
                [contact, town]
                    .into_iter()
                    .any(|at| gap(square, self.side, at) <= radius)
            })
            .filter_map(|(&square, posts)| {
                next(posts, None).map(|(key, origin)| Reverse((key, square, origin)))
            })
            .collect();
        let mut sent = None;
        while let Some(Reverse((key, square, origin))) = nearest.pop() {
            if !manager.available_target(ctx, key.1, raider.id) {
                let posts = self.free.get(&square).map_or(&[][..], Vec::as_slice);
                if let Some((key, _)) = next(posts, Some(key)) {
                    nearest.push(Reverse((key, square, origin)));
                }
            } else if manager.may_reach(ctx, origin, contact) {
                manager.send(ctx, key.1, raider.id)?;
                sent = Some((square, key.1));
                break;
            }
        }
        if let Some((square, id)) = sent
            && let Some(posts) = self.free.get_mut(&square)
        {
            posts.retain(|post| post.id != id);
        }
        let sent = u64::from(sent.is_some());
        ctx.board.bump_by("interceptors_ordered", sent);
        Ok(())
    }
}

/// The distance from a tile to the nearest tile of a square.
fn gap(square: Tile, side: i32, at: Tile) -> f64 {
    let along = |square: i32, at: i32| {
        let first = square * side;
        (first - at).max(at - (first + side - 1)).max(0)
    };
    dist((along(square.0, at.0), along(square.1, at.1)), (0, 0))
}
