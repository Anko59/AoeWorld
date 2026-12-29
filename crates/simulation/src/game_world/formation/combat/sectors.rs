//! Which soldiers of the marching armies take on whom, asked by sector.
//! Contacts are stable during this pass: every soldier looks at the world as
//! the pass found it. Neighbours look on one worker, one after another, and
//! share what they learn.
use super::*;
use crate::game_world::combat::targeting::refusals::Refusals;

/// Side of the ground whose soldiers look on one worker: a multiple of the
/// four tiles that share one look of an unseen army.
const SECTOR_TILES: i32 = 8;

/// How far a soldier can follow a comrade's choice of building.
const HOUSE_SUPPORT: i64 = SECTOR_TILES as i64 * FIXED_SUBUNITS_PER_TILE as i64;

/// What the soldiers of one sector chose, each under his place in the pass.
#[derive(Default)]
struct Sector {
    released: Vec<((usize, usize), Release)>,
    looks: u64,
    reused: u64,
}

impl GameWorld {
    /// Everybody in these groups who takes on an enemy now, in the order of
    /// the groups and of their members.
    pub(super) fn releases(&mut self, leaders: &[EntityId]) -> Vec<Release> {
        let world = &*self;
        let armies: Vec<_> =
            crate::game_world::parallel::par_map_each(leaders, |&leader| world.lookout(leader))
                .into_iter()
                .flatten()
                .collect();
        let mut sectors = BTreeMap::<_, Vec<(usize, usize)>>::new();
        for (a, army) in armies.iter().enumerate() {
            for (s, soldier) in army.soldiers.iter().enumerate() {
                let (x, y) = (soldier.tile.x, soldier.tile.y);
                sectors
                    .entry((
                        army.player,
                        y.div_euclid(SECTOR_TILES),
                        x.div_euclid(SECTOR_TILES),
                    ))
                    .or_default()
                    .push((a, s));
            }
        }
        let mut units = Sightings::new();
        for (&(player, y, x), soldiers) in &sectors {
            let reach = soldiers
                .iter()
                .map(|&(a, s)| armies[a].soldiers[s].reach)
                .fold(LOOK_MARGIN_TILES, i32::max);
            let side = SECTOR_TILES + 2 * reach;
            let area = TileRect::from_xywh(
                x * SECTOR_TILES - reach,
                y * SECTOR_TILES - reach,
                side,
                side,
            )
            .clamp(self.config.width_tiles, self.config.height_tiles);
            for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
                units.entry((player, chunk)).or_default();
            }
        }
        let sectors: Vec<_> = sectors.into_values().collect();
        let looks = crate::game_world::parallel::par_map_each(&sectors, |soldiers| {
            world.look_in_sector(&armies, soldiers, &units)
        });
        let mut released = Vec::new();
        for sector in looks {
            self.route_metrics.sector_looks += sector.looks;
            self.route_metrics.sector_support += sector.reused;
            released.extend(sector.released);
        }
        released.sort_unstable_by_key(|&(place, _)| place);
        released.into_iter().map(|(_, release)| release).collect()
    }

    fn lookout(&self, leader: EntityId) -> Option<Lookout> {
        let group = self.formations.get(&leader)?;
        let player = self.units[self.lookup[&leader]].state.player;
        let captain = self
            .captain_controller(leader)
            .and_then(|id| self.unit(id))
            .and_then(|unit| {
                let (_, _, sight) = self.unit_observer(&unit)?;
                Some(CaptainSight {
                    id: unit.id,
                    position: unit.position,
                    radius: i64::from(sight) * i64::from(FIXED_SUBUNITS_PER_TILE),
                })
            });
        let breach = group
            .breach
            .filter(|&id| self.breach_still_blocks(player, id))
            .and_then(|id| {
                let b = self.building(id)?;
                self.building_visible_to(player, b.footprint)
                    .then_some((id, Goal::Building(b.footprint)))
            });
        let soldiers = group
            .members
            .iter()
            .filter_map(|m| self.looker(m.id, group.resume_at(m.goal), captain))
            .collect();
        Some(Lookout {
            player,
            strategic: self.marches_unseen(group, player),
            after_building: group.continuing_after_building,
            marker: group.marker.position,
            captain,
            breach,
            soldiers,
        })
    }

    fn looker(
        &self,
        id: EntityId,
        resume: Resume,
        captain: Option<CaptainSight>,
    ) -> Option<Looker> {
        let unit = self.unit(id)?;
        if unit.hp == 0
            || unit.stance == CombatStance::NoAttack
            || unit.holds_relic
            || self.embarked(id)
            || (!self.armed(unit.player, unit.kind) && unit.kind != UnitKind::Monk)
        {
            return None;
        }
        let (_, tile, los) = self.unit_observer(&unit)?;
        let led = captain.is_some_and(|g| self.captain_controller(id) == Some(g.id));
        let sight = i64::from(los) * i64::from(FIXED_SUBUNITS_PER_TILE);
        let reach = sight.max(if led { CAPTAIN_CONTACT_RANGE } else { 0 });
        Some(Looker {
            id,
            resume,
            tile,
            sight,
            led,
            reach: (reach / i64::from(FIXED_SUBUNITS_PER_TILE)) as i32 + 1,
        })
    }

    fn look_in_sector(
        &self,
        armies: &[Lookout],
        soldiers: &[(usize, usize)],
        units: &Sightings,
    ) -> Sector {
        let mut out = Sector::default();
        let mut picks = BTreeMap::<(i32, i32, bool), Option<EntityId>>::new();
        let mut buildings = BuildingContacts::new();
        let mut begun = None;
        let mut refusals = Refusals::default();
        let mut seen = Vec::new();
        for &place in soldiers {
            let army = &armies[place.0];
            let looker = &army.soldiers[place.1];
            let id = looker.id;
            let Some(unit) = self.unit(id) else {
                continue;
            };
            refusals.next_asker();
            let key = (
                looker.tile.x.div_euclid(4),
                looker.tile.y.div_euclid(4),
                army.after_building,
            );
            let shares = army.strategic
                && unit.stance == CombatStance::Aggressive
                && crate::game_world::combat::office::plain_weapon(unit.kind);
            let shared = if shares {
                // A shared house can be within reach of the first man
                // but too far from the next. Give that man his own look.
                picks.get(&key).copied().filter(|pick| {
                    pick.is_none_or(|target| {
                        self.building(target).is_none_or(|house| {
                            Goal::Building(house.footprint).distance_squared(unit.position)
                                <= HOUSE_SUPPORT.pow(2)
                        })
                    })
                })
            } else {
                None
            };
            let mut target = shared
                .flatten()
                .filter(|&target| self.attack_spot_among(&mut refusals, id, target));
            if shared.is_some() {
                // A miss by the first soldier must not silence an exposed
                // flank. Only the pursued soldier needs another look.
                if target.is_some() || !self.combat.chased.contains(id) {
                    out.reused += 1;
                } else {
                    seen.clear();
                    self.see_units(army, looker, unit.position, units, true, &mut seen);
                    target = self.reachable_group_contact(&mut refusals, id, &mut seen);
                }
            } else {
                target = self.first_contact(
                    army,
                    looker,
                    (units, &mut buildings, &mut begun),
                    &mut refusals,
                    &mut seen,
                );
                if shares {
                    picks.insert(key, target);
                }
            }
            if let Some(target) = target {
                out.released.push((
                    place,
                    Release {
                        id,
                        origin: unit.position,
                        target,
                        resume: looker.resume,
                        queue: self.detached_waypoints(id),
                    },
                ));
            }
        }
        out.looks = picks.len() as u64;
        out
    }

    /// The nearest enemy he sees and can fight: the wall his army must open,
    /// then units, then buildings.
    fn first_contact(
        &self,
        army: &Lookout,
        looker: &Looker,
        (units, buildings, begun): (
            &Sightings,
            &mut BuildingContacts,
            &mut Option<Vec<EntityId>>,
        ),
        refusals: &mut Refusals,
        seen: &mut Vec<(bool, i64, EntityId)>,
    ) -> Option<EntityId> {
        let unit = self.unit(looker.id)?;
        seen.clear();
        if let Some((enemy, goal)) = army.breach
            && let Some(d) = army.sees(looker, unit.position, goal)
        {
            seen.push((true, d, enemy));
        }
        let razes = unit.kind.targets_buildings_only();
        if !razes {
            self.see_units(army, looker, unit.position, units, false, seen);
        }
        let target = self.reachable_group_contact(refusals, looker.id, seen);
        let bounds = self.look_bounds(looker);
        // A resumed march has fresh sight, even on the same waypoint.
        if target.is_some()
            || !self.enemy_buildings_near(bounds, army.player)
            || (army.after_building
                && !razes
                && self.defenders_ahead(army.player, unit.position, army.marker, units))
        {
            return target;
        }
        seen.clear();
        for cell in look_chunks(bounds, PRESENCE_CELL_TILES) {
            let contacts = buildings
                .entry(cell)
                .or_insert_with(|| self.formation_building_contacts(army.player, cell));
            seen.extend(contacts.iter().filter_map(|&(obstacle, enemy, goal)| {
                // Use the opening after a breach. A wall still
                // blocking the route is handled by breach above.
                if obstacle && army.after_building {
                    return None;
                }
                army.sees(looker, unit.position, goal)
                    .map(|d| (obstacle, d, enemy))
            }));
        }
        // A rank can share a house just beyond one soldier's sight, but
        // a neighbour's distant attack order must not turn the march around.
        // Measure from each marcher, even when the sector shares its list.
        let begun = begun.get_or_insert_with(|| self.houses_begun(army.player, looker.tile));
        let mut together = if seen.is_empty() {
            Vec::new()
        } else {
            begun
                .iter()
                .filter_map(|&house| {
                    let goal = Goal::Building(self.building(house)?.footprint);
                    let distance = goal.distance_squared(unit.position);
                    (distance <= HOUSE_SUPPORT.pow(2)).then_some((false, distance, house))
                })
                .collect()
        };
        let target = self
            .reachable_group_contact(refusals, looker.id, &mut together)
            .or_else(|| self.reachable_group_contact(refusals, looker.id, seen))?;
        let house = self.building(target);
        if house.is_some_and(|b| !b.kind.is_obstacle_target()) && !begun.contains(&target) {
            begun.push(target);
        }
        Some(target)
    }

    /// The buildings which soldiers of `player` in and around the sector of
    /// `tile` attack already.
    fn houses_begun(&self, player: PlayerId, tile: TileCoord) -> Vec<EntityId> {
        let corner = |v: i32| (v.div_euclid(SECTOR_TILES) - 1) * SECTOR_TILES;
        let side = 3 * SECTOR_TILES;
        let area = TileRect::from_xywh(corner(tile.x), corner(tile.y), side, side)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut begun = Vec::new();
        for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
            for &id in self.chunks.get(&chunk).into_iter().flatten() {
                if self.lookup.bucket_owner(id) != player {
                    continue;
                }
                let unit = &self.units[self.lookup[&id]].state;
                if let Some(target) = unit.attack_target
                    && let Some(house) = self.building(target)
                    && !house.kind.is_obstacle_target()
                    && area.contains(unit.position.tile_floor())
                    && !begun.contains(&target)
                {
                    begun.push(target);
                }
            }
        }
        begun
    }

    /// The enemy units he sees; only his own attackers when `answering`: on a
    /// shared miss not a bystander closer to him.
    fn see_units(
        &self,
        army: &Lookout,
        looker: &Looker,
        at: WorldPosition,
        units: &Sightings,
        answering: bool,
        seen: &mut Vec<(bool, i64, EntityId)>,
    ) {
        let bounds = self.look_bounds(looker);
        for chunk in look_chunks(bounds, SPATIAL_CHUNK_TILES) {
            let Some((cells, contacts)) = self.sighting(units, army.player, chunk) else {
                continue;
            };
            if *cells & cell_mask(chunk, bounds) == 0 {
                continue;
            }
            seen.extend(contacts.iter().filter_map(|&(enemy, goal)| {
                let d = army.sees(looker, at, goal)?;
                (!answering
                    || self.units[self.lookup[&enemy]].state.attack_target == Some(looker.id))
                .then_some((false, d, enemy))
            }));
        }
    }

    fn look_bounds(&self, looker: &Looker) -> TileRect {
        let (tile, r) = (looker.tile, looker.reach);
        TileRect::from_xywh(tile.x - r, tile.y - r, 2 * r + 1, 2 * r + 1)
            .clamp(self.config.width_tiles, self.config.height_tiles)
    }
}

impl Lookout {
    /// How far off, squared, `goal` is when this soldier of the army sees it.
    fn sees(&self, looker: &Looker, at: WorldPosition, goal: Goal) -> Option<i64> {
        let d = goal.distance_squared(at);
        (d <= looker.sight * looker.sight
            || self.captain.is_some_and(|g| {
                looker.led
                    && d <= CAPTAIN_CONTACT_RANGE.pow(2)
                    && goal.distance_squared(g.position) <= g.radius * g.radius
            }))
        .then_some(d)
    }
}
