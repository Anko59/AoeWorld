//! The land-query budget and caches, and the build-site budget of one decision.
use aoe_sdk::BuildingKind;

use super::Context;
use crate::blackboard::Blackboard;
use crate::geometry::dist;
use crate::view::{Tile, View};

pub(super) fn refresh_memory(board: &mut Blackboard, world: &dyn View, tick: u64) {
    let revision = world.land_revision();
    if board.land_revision != revision {
        board.land_revision = revision;
        board.unreachable_timber.clear();
        board.land_failures.clear();
        // A remembered route was proven on the land as it was known then.
        board.march_routes.clear();
    } else {
        board.land_failures.retain(|_, until| *until > tick);
    }
}

impl Context<'_> {
    /// The view cannot change during one decision. Hundreds of defenders may
    /// ask about the same two tiles after the route budget runs out.
    pub fn knows_land(&self, at: Tile) -> bool {
        *self
            .known_land
            .borrow_mut()
            .entry(at)
            .or_insert_with(|| self.world.land_known(at))
    }

    pub fn land_budget_exhausted(&self) -> bool {
        self.land_queries >= self.land_query_limit
    }

    pub fn land_route(&mut self, origin: Tile, target: Tile) -> Option<Vec<Tile>> {
        let key = (origin, target);
        if let Some(route) = self.land_routes.get(&key) {
            return route.clone();
        }
        let checked = self.land_checks.get(&key).copied();
        if self.board.land_failures.contains_key(&key)
            || checked == Some(false)
            || (checked.is_none() && self.land_budget_exhausted())
        {
            return None;
        }
        if self.late_economy && !(self.knows_land(origin) && self.knows_land(target)) {
            self.land_routes.insert(key, None);
            return None;
        }
        if checked.is_none() {
            self.land_queries += 1;
        }
        let route = self.world.land_route(origin, target);
        if route.is_none() {
            self.remember_land_failure(key);
        }
        self.land_routes.insert(key, route.clone());
        route
    }

    pub fn land_reachable(&mut self, origin: Tile, target: Tile) -> bool {
        self.land_access(origin, target).unwrap_or(false)
    }

    /// None means the decision did not admit another query.
    pub fn land_access(&mut self, origin: Tile, target: Tile) -> Option<bool> {
        let key = (origin, target);
        if let Some(&answer) = self.land_checks.get(&key) {
            return Some(answer);
        }
        if self.land_routes.get(&key).is_some_and(Option::is_some) {
            return Some(true);
        }
        if self.board.land_failures.contains_key(&key) {
            return Some(false);
        }
        if self.land_budget_exhausted() {
            return None;
        }
        if self.late_economy && !(self.knows_land(origin) && self.knows_land(target)) {
            self.land_checks.insert(key, false);
            return Some(false);
        }
        self.land_queries += 1;
        let answer = self.world.land_reachable(origin, target);
        if !answer {
            self.remember_land_failure(key);
        }
        self.land_checks.insert(key, answer);
        Some(answer)
    }

    fn remember_land_failure(&mut self, key: (Tile, Tile)) {
        if self.board.land_failures.len() >= self.config.land_cache_entries {
            self.board.land_failures.clear();
        }
        let wait = self.config.land_retry_seconds * u64::from(self.world.tick_hz());
        self.board.land_failures.insert(key, self.tick + wait);
    }

    /// True when `land_route` returned `None` only because no query was made.
    #[cfg(test)]
    pub fn land_unanswered(&self, origin: Tile, target: Tile) -> bool {
        let key = (origin, target);
        !self.land_routes.contains_key(&key) && !self.board.land_failures.contains_key(&key)
    }

    /// A proven land route from `origin` to `target` for a march that goes
    /// there hop by hop.
    ///
    /// The first hop searches the whole way and the route is remembered. The
    /// group then stands on that route, or a few tiles off it, and asks for
    /// the way to the same target again: the rest of the remembered route is
    /// still proven, so only the short link onto it is searched (a link at
    /// most twice the straight way; a longer one means an obstacle). Every hop
    /// used to search from its new origin to the far target, and those long
    /// searches were a fifth of a late seat's decisions.
    pub fn march_route(&mut self, origin: Tile, target: Tile) -> Option<Vec<Tile>> {
        if let Some(route) = self.land_routes.get(&(origin, target)) {
            return route.clone();
        }
        let join = self.config.march_route_join_tiles;
        // The nearest tile of a remembered route to this target; of equally
        // near ones the farthest along the route used last.
        let mut nearest: Option<(i32, usize, usize)> = None;
        for (index, (goal, path)) in self.board.march_routes.iter().enumerate() {
            if *goal != target {
                continue;
            }
            for (step, tile) in path.iter().enumerate() {
                let apart = (tile.0 - origin.0).abs().max((tile.1 - origin.1).abs());
                if apart <= join && nearest.is_none_or(|(best, _, _)| apart <= best) {
                    nearest = Some((apart, index, step));
                }
            }
        }
        if let Some((apart, index, step)) = nearest {
            let onto = self.board.march_routes[index].1[step];
            let link = if apart == 0 {
                Some(vec![origin])
            } else {
                self.land_route(origin, onto)
            };
            // A link that winds far around something (a river with the route
            // on its other bank) is no shortcut: the whole way is searched, as
            // it always was, and may well cross elsewhere.
            let short = |link: &Vec<Tile>| link.len() <= 2 * apart as usize + 2;
            if let Some(mut route) = link.filter(short) {
                let remembered = self.board.march_routes.remove(index);
                route.extend_from_slice(&remembered.1[step + 1..]);
                self.board.march_routes.push(remembered);
                self.board.bump("march_routes_continued");
                return Some(route);
            }
        }
        let route = self.land_route(origin, target)?;
        // A route of one hop is walked at once: nothing will ask for its rest.
        let memory = self.config.march_route_memory;
        if memory > 0 && route.len() > self.config.march_hop_tiles as usize {
            let routes = &mut self.board.march_routes;
            if routes.len() >= memory {
                routes.remove(0);
            }
            routes.push((target, route.clone()));
        }
        Some(route)
    }

    /// A short proven land hop, shared by marching and rallying soldiers.
    pub fn land_hop(&mut self, origin: Tile, target: Tile) -> Tile {
        let Some(path) = self.march_route(origin, target) else {
            return origin;
        };
        let (mut length, mut last) = (0.0, 0);
        for (step, pair) in path.windows(2).enumerate() {
            length += dist(pair[0], pair[1]);
            if length > f64::from(self.config.march_hop_tiles) {
                break;
            }
            last = step + 1;
        }
        // A stop the server refused although this way is proven: something
        // stands there, or closed the way, since it was seen. The middle of the
        // hop is asked for once; refused too, this way is no way now.
        [last, last / 2]
            .into_iter()
            .map(|step| path.get(step).copied().unwrap_or(origin))
            .find(|stop| !self.board.bad_moves.contains(stop))
            .unwrap_or(origin)
    }

    pub fn land_frontier(&mut self, origin: Tile, target: Tile) -> Option<Tile> {
        if self.land_budget_exhausted() || (self.late_economy && !self.knows_land(origin)) {
            return None;
        }
        self.land_queries += 1;
        self.world.land_frontier(origin, target)
    }

    pub fn find_build_site(
        &mut self,
        kind: BuildingKind,
        near: Tile,
        max_radius: i32,
        gap: i32,
    ) -> Option<Tile> {
        if self.site_queries >= self.config.site_queries_per_decision {
            return None;
        }
        self.site_queries += 1;
        // A site the server refused stays refused: ask for the next nearest,
        // or the one nearest refused site would answer every search.
        let name = format!("{kind:?}");
        // Only this kind's refusals: a range of the ordered set, not a scan.
        let first = (name.clone(), i32::MIN, i32::MIN);
        let last = (name, i32::MAX, i32::MAX);
        let mut avoid: Vec<Tile> = self
            .board
            .bad_sites
            .range(first..=last)
            .map(|&(_, x, y)| (x, y))
            .collect();
        // The street rule cannot see a building ordered a moment ago.
        for plan in &self.board.plans {
            if kind.keeps_street() && plan.kind.keeps_street() {
                let (x, y) = plan.tile;
                let (right, down) = (x + plan.kind.side(), y + plan.kind.depth());
                for y in y - kind.depth()..=down {
                    avoid.extend((x - kind.side()..=right).map(|x| (x, y)));
                }
            }
        }
        self.world
            .find_build_site(kind, near, max_radius, gap, &avoid)
    }
}
