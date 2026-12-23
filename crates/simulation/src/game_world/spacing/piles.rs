//! Soldiers nobody sees may stand on one another: a riding column, a muster or
//! a crowded fight keeps no distance there. More than 32 bodies on a tile
//! refuse every step around them, so a pile that comes into view would stay a
//! pile for ever. It is laid out over the free ground around it instead, on
//! tiles no screen shows yet.
use crate::game_world::combat::in_building_contact;
use crate::game_world::visibility::{HumanView, WATCH_MARGIN_TILES};
use crate::{GameWorld, MovementOrder};
use aoe_core::{ChunkCoord, EntityId, TileCoord, TileRect, WorldPosition};

/// Bodies a tile holds without being a pile, on land and on water: what fits
/// without overlap, and some more for a crowd that presses.
const CROWD: [usize; 2] = [9, 3];
/// Of a pile, the bodies that stay where they are.
const STAY: [usize; 2] = [4, 1];
/// Tiles around a pile its bodies are laid out on.
const REACH_TILES: u32 = 16;
/// Ticks in which every tile around a view is looked at once.
const LOOK_TICKS: i32 = 10;

/// Places within a tile that a pile fills in turn.
struct Layout {
    /// Which of `Ground::next` counts them.
    cursor: usize,
    places: &'static [(i32, i32)],
    /// Steps over open ground from the pile.
    steps: usize,
    /// Shoulder to shoulder, where there is no room to stand apart.
    tight: bool,
}

static LARGE: [Layout; 1] = [Layout {
    cursor: 0,
    places: &[(512, 512)],
    steps: 32,
    tight: false,
}];
/// Foot soldiers stand apart near the pile, then close up, then fill the seams.
static SMALL: [Layout; 3] = [
    Layout {
        cursor: 1,
        places: &[(256, 256), (768, 256), (256, 768), (768, 768)],
        steps: 12,
        tight: false,
    },
    Layout {
        cursor: 2,
        places: &[
            (512, 512),
            (171, 171),
            (853, 171),
            (171, 853),
            (853, 853),
            (512, 171),
            (171, 512),
            (853, 512),
            (512, 853),
        ],
        steps: 32,
        tight: true,
    },
    Layout {
        cursor: 3,
        places: &[
            (341, 341),
            (683, 341),
            (341, 683),
            (683, 683),
            (341, 512),
            (683, 512),
            (512, 341),
            (512, 683),
            (171, 341),
            (853, 341),
            (171, 683),
            (853, 683),
            (341, 171),
            (683, 171),
            (341, 853),
            (683, 853),
        ],
        steps: 32,
        tight: true,
    },
];

/// The ground around one pile, nearest first, found as it is needed.
struct Ground {
    /// The tiles found, and the steps each is from the pile.
    tiles: Vec<(TileCoord, usize)>,
    found: aoe_map::FastMap<(i32, i32), ()>,
    /// The next tile to grow from.
    grown: usize,
    /// The next place to try of each layout: one that a body could not take is
    /// not offered again.
    next: [usize; 4],
}

impl Ground {
    fn under(pile: TileCoord) -> Self {
        Self {
            tiles: vec![(pile, 0)],
            found: std::iter::once(((pile.x, pile.y), ())).collect(),
            grown: 0,
            next: [0; 4],
        }
    }
}

fn on_screen(seen: &[HumanView], tile: TileCoord) -> bool {
    seen.iter().any(|view| view.region.contains(tile))
}

impl GameWorld {
    /// Lays out the piles of `area`, where a view has just opened. Nobody on
    /// ground of `seen`, on somebody's screen already, is moved by hand.
    pub(crate) fn spread_piles(&mut self, area: TileRect, seen: &[HumanView]) {
        for y in area.min.y..area.max.y {
            self.spread_piles_of_row(area, y, seen);
        }
    }

    /// Looks at a tenth of the ground around the open views `seen` for piles
    /// about to walk into one.
    pub(crate) fn spread_arriving_piles(&mut self, seen: &[HumanView]) {
        const M: i32 = WATCH_MARGIN_TILES;
        let phase = (self.tick.0 % LOOK_TICKS as u64) as i32;
        for TileRect { min, max } in seen.iter().map(|view| view.region) {
            let around = TileRect::new(
                TileCoord::new(min.x - M, min.y - M),
                TileCoord::new(max.x + M, max.y + M),
            );
            for y in around.min.y..around.max.y {
                if y.rem_euclid(LOOK_TICKS) == phase {
                    self.spread_piles_of_row(around, y, seen);
                }
            }
        }
    }

    fn spread_piles_of_row(&mut self, area: TileRect, y: i32, seen: &[HumanView]) {
        for tile in (area.min.x..area.max.x).map(|x| TileCoord::new(x, y)) {
            for naval in [false, true] {
                if self.collisions.crowd(tile, naval).len() > CROWD[usize::from(naval)]
                    && !on_screen(seen, tile)
                {
                    self.spread_pile(tile, naval, seen);
                }
            }
        }
    }

    fn spread_pile(&mut self, tile: TileCoord, naval: bool, seen: &[HumanView]) {
        let mut pile = self
            .collisions
            .crowd(tile, naval)
            .filter_map(|id| {
                let unit = &self.units[*self.lookup.get(&id)?].state;
                // Attackers of one building share its wall, seen or not: laid
                // out, they would strike less wherever a camera looks.
                let besieges = self
                    .melee_building_assault(unit)
                    .is_some_and(|goal| in_building_contact(goal, unit.position));
                // Workers stand where their work is.
                let bound = besieges || self.has_work_task(id) || self.trebuchet_anchored(unit);
                // A striker stands where its enemy is: the last to leave.
                let strikes = self
                    .combat
                    .attackers
                    .get(&id)
                    .is_some_and(|attacker| attacker.in_reach_since.is_some());
                (unit.hp > 0 && !bound).then_some((!strikes, unit.kind.collision_radius(), id))
            })
            .collect::<Vec<_>>();
        pile.sort_unstable();
        let mut leave = pile.split_off(STAY[usize::from(naval)].min(pile.len()));
        // The large ones first: they need the space the small would take.
        leave.sort_unstable_by_key(|&(free, radius, id)| (std::cmp::Reverse(radius), free, id));
        let mut ground = Ground::under(tile);
        for (_, radius, id) in leave {
            let layouts = match (radius > 256, naval) {
                (true, _) => &LARGE[..],
                (false, true) => &SMALL[..1],
                (false, false) => &SMALL[..],
            };
            if let Some(at) = layouts
                .iter()
                .find_map(|layout| self.place_off_pile(id, layout, &mut ground, seen))
            {
                self.lay_out(id, at);
                self.idle_spacing.laid_out += 1;
            }
        }
    }

    /// The nearest free place of `layout` for `id` on ground joined to its pile.
    fn place_off_pile(
        &self,
        id: EntityId,
        layout: &Layout,
        ground: &mut Ground,
        seen: &[HumanView],
    ) -> Option<WorldPosition> {
        let index = *self.lookup.get(&id)?;
        let kind = self.units[index].state.kind;
        let places = layout.places.len();
        loop {
            let next = ground.next[layout.cursor];
            while next / places >= ground.tiles.len() {
                self.grow_ground(kind, layout.steps, ground, seen)?;
            }
            let (tile, steps) = ground.tiles[next / places];
            if steps > layout.steps {
                return None;
            }
            if layout.tight && self.collisions.crowd(tile, false).len() >= CROWD[0] {
                ground.next[layout.cursor] = (next / places + 1) * places;
                continue;
            }
            ground.next[layout.cursor] += 1;
            let (x, y) = layout.places[next % places];
            let at = WorldPosition::new(tile.x * 1024 + x, tile.y * 1024 + y);
            let free = if layout.tight {
                self.shoulder_room(tile, at)
            } else {
                !self.local_position_occupied(index, at)
            };
            if free && self.interaction_static_clear(kind, at) {
                return Some(at);
            }
        }
    }

    /// Adds the tiles next to the nearest one not grown from yet; nothing when
    /// the ground ends or lies more than `steps` away.
    fn grow_ground(
        &self,
        kind: crate::UnitKind,
        steps: usize,
        ground: &mut Ground,
        seen: &[HumanView],
    ) -> Option<()> {
        let pile = ground.tiles[0].0;
        let &(from, taken) = ground.tiles.get(ground.grown)?;
        if taken >= steps {
            return None;
        }
        ground.grown += 1;
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let to = TileCoord::new(from.x + dx, from.y + dy);
            let near = to.x.abs_diff(pile.x).max(to.y.abs_diff(pile.y)) <= REACH_TILES;
            // A cliff may bar only this edge: a tile not entered here may be
            // entered from another side.
            if near
                && !ground.found.contains_key(&(to.x, to.y))
                && (0..self.config.width_tiles).contains(&to.x)
                && (0..self.config.height_tiles).contains(&to.y)
                && !on_screen(seen, to)
                && self.unit_step_clear(kind, from, to).unwrap_or(false)
                && self.building_step_clear(from, to)
            {
                ground.found.insert((to.x, to.y), ());
                ground.tiles.push((to, taken + 1));
            }
        }
        Some(())
    }

    /// Whether nobody in `tile` stands on `at` itself. The places of the next
    /// tiles are at least a shoulder away.
    fn shoulder_room(&self, tile: TileCoord, at: WorldPosition) -> bool {
        self.collisions.crowd(tile, false).all(|other| {
            let unit = &self.units[self.collisions.unit_index(other)].state;
            let (dx, dy) = (unit.position.x - at.x, unit.position.y - at.y);
            dx * dx + dy * dy >= (unit.kind.collision_radius() + 8).pow(2)
        })
    }

    /// Puts the body down at `at`; it walks on from there.
    fn lay_out(&mut self, id: EntityId, at: WorldPosition) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let before = self.units[index].state.position.tile_floor();
        let stored = &mut self.units[index];
        stored.state.position = at;
        stored.state.previous_position = at;
        stored.obstruction = None;
        let state = stored.state;
        self.track_unit_step(id, before, &state);
        self.update_unit_vision(id);
        let bucket = ChunkCoord::from_position(at);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        // A member that left its place walks an order of its own, like a lone walker.
        let alone = self.units[index].formation.is_none() || self.is_detached_member(index);
        if alone && let Some(order) = self.units[index].order {
            self.clear_planner(index);
            let since = self.tick.0;
            let stored = &mut self.units[index];
            stored.route.clear();
            stored.state.moving = false;
            stored.state.planning = true;
            stored.planning_since = since;
            stored.fast_route_tried = false;
            stored.order = Some(MovementOrder {
                origin: at,
                waypoint: at,
                segment_length: 1,
                travelled: 0,
                speed_carry: 0,
                ..order
            });
            self.active_movers.insert(id);
        }
    }
}
