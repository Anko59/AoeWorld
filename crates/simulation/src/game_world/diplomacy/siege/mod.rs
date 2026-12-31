//! Taking a town. Hits only damage; a seat at zero health is gone. One side's
//! soldiers standing at a weak seat, with no defender near, take it instead.
//! Only seats at half health or less are looked at, each once a second.
mod burn;
use super::capture::{Fall, manager};
use super::*;
use crate::{EconomyError, GameUnit, UnitKind, game_world::parallel};
use aoe_core::TileRect;
use serde::{Deserialize, Serialize};

/// Soldiers this close to a seat's footprint occupy it, or defend it.
pub const OCCUPY_TILES: i32 = 10;
/// Seconds of unopposed presence that take a seat.
pub const OCCUPY_SECONDS: u8 = 20;
/// Seconds a seat below a quarter may stay untaken before soldiers shoot
/// again, and the quiet seconds after which they hold their fire anew.
pub const PATIENCE_SECONDS: u8 = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Siege {
    side: Option<PlayerId>,
    progress: u8,
    /// The last look found one side occupying.
    occupying: bool,
    /// Seconds below a quarter with attackers about and nobody occupying.
    stall: u8,
    quiet: u8,
    /// A hostile blow came at it since the last look.
    pressed: bool,
    /// Health at the last look, to tell a repair.
    seen: u16,
    /// At the last look below a quarter: a defender and one soldier of each attacker.
    foes: Vec<EntityId>,
    /// Whose seat it was then: the count does not follow it to a new owner.
    owner: Option<PlayerId>,
    razers: BTreeSet<PlayerId>,
}

impl Siege {
    pub(crate) fn valid(&self, players: &BTreeSet<PlayerId>) -> bool {
        self.side.is_none_or(|p| players.contains(&p)) && self.razers.is_subset(players)
    }
}

/// Who stands at a seat.
#[derive(Default)]
struct Presence {
    /// The attacking side and one of its soldiers.
    side: Option<(PlayerId, EntityId)>,
    /// Attackers who are not allies of one another: nobody takes it.
    rivals: bool,
    /// Soldiers of the owner or of his allies.
    defended: bool,
    /// A soldier or Monk of the owner's side, then one soldier per attacker.
    foes: Vec<EntityId>,
}

/// Within [`OCCUPY_TILES`] of the footprint.
fn beside(footprint: TileRect, tile: aoe_core::TileCoord) -> bool {
    let x = tile.x - tile.x.clamp(footprint.min.x, footprint.max.x - 1);
    let y = tile.y - tile.y.clamp(footprint.min.y, footprint.max.y - 1);
    x * x + y * y <= OCCUPY_TILES * OCCUPY_TILES
}

fn at_most_half(hp: u16, max_hp: u16) -> bool {
    u32::from(hp) * 2 <= u32::from(max_hp)
}

fn below_quarter(hp: u16, max_hp: u16) -> bool {
    u32::from(hp) * 4 < u32::from(max_hp)
}

fn officer_inside(site: &crate::GameBuilding) -> bool {
    site.garrison
        .iter()
        .any(|g| manager(g.unit.kind) || g.unit.kind == UnitKind::King)
}

impl GameWorld {
    /// Starts following a seat at half health or less: nothing else can be taken.
    pub(crate) fn watch_seat(&mut self, id: EntityId) {
        if self.economy.buildings.get(&id).is_some_and(|b| {
            b.kind.is_domain_seat() && b.is_complete() && at_most_half(b.hp, b.max_hp)
        }) {
            self.diplomacy.conquests.sieges.entry(id).or_default();
        }
    }

    /// A save keeps every siege. A converted one gets its damaged seats back.
    pub(crate) fn restore_sieges(&mut self) {
        let damaged: Vec<_> = self
            .economy
            .buildings
            .values()
            .filter(|b| at_most_half(b.hp, b.max_hp))
            .map(|b| b.id)
            .collect();
        for id in damaged {
            self.watch_seat(id);
        }
        let watched: Vec<_> = self.diplomacy.conquests.sieges.keys().copied().collect();
        for id in watched {
            self.publish_siege(id);
        }
    }

    /// Whether soldiers of `attacker` leave this seat standing: it is below a
    /// quarter, they were not told to raze it, and it can still be occupied.
    pub fn holds_fire(&self, attacker: PlayerId, target: EntityId) -> bool {
        let Some(site) = self.economy.buildings.get(&target) else {
            return false;
        };
        if !site.kind.is_domain_seat()
            || !site.is_complete()
            || !below_quarter(site.hp, site.max_hp)
            || !self.is_enemy(attacker, site.player)
        {
            return false;
        }
        self.diplomacy
            .conquests
            .sieges
            .get(&target)
            .is_none_or(|siege| {
                !siege.razers.contains(&attacker)
                    && (siege.stall < PATIENCE_SECONDS
                        || siege.occupying
                            && siege.side.is_some_and(|side| {
                                side == attacker || self.allied_seats(side, attacker)
                            }))
            })
    }

    /// `holds_fire` for a blow about to fall, which the seat remembers.
    pub(crate) fn hold_fire(&mut self, attacker: PlayerId, target: EntityId) -> bool {
        // A seat damaged without a blow is followed from the first one held back.
        self.watch_seat(target);
        let held = self.holds_fire(attacker, target);
        if let Some(siege) = self.diplomacy.conquests.sieges.get_mut(&target)
            && self
                .economy
                .buildings
                .get(&target)
                .is_some_and(|b| below_quarter(b.hp, b.max_hp))
        {
            siege.pressed = true;
        }
        held
    }

    /// Order a seat razed to the ground, or go back to occupying it.
    pub fn issue_raze(
        &mut self,
        player: PlayerId,
        building: EntityId,
        raze: bool,
    ) -> Result<(), EconomyError> {
        let site = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        if !site.kind.is_domain_seat()
            || !site.is_complete()
            || !self.is_enemy(player, site.player)
            || self.validate_realms(site.player, player).is_err()
            || !self.building_visible_to(player, site.footprint)
        {
            return Err(EconomyError::InvalidTarget);
        }
        let siege = self.diplomacy.conquests.sieges.entry(building).or_default();
        if raze {
            siege.razers.insert(player);
        } else {
            siege.razers.remove(&player);
        }
        self.publish_siege(building);
        Ok(())
    }

    /// The fall a finished occupation commits, for tests of what follows it.
    #[cfg(test)]
    pub(crate) fn take_seat(&mut self, seat: EntityId, winner: PlayerId, soldier: EntityId) {
        let site = self.economy.buildings.get(&seat).expect("a seat");
        let fall = Fall::seat(site.player, winner, seat, soldier, site.footprint.min);
        self.diplomacy.conquests.pending.push(fall);
    }

    /// Occupation progress of a seat, in seconds of [`OCCUPY_SECONDS`], and by whom.
    pub fn occupation(&self, id: EntityId) -> Option<(PlayerId, u8)> {
        let siege = self.diplomacy.conquests.sieges.get(&id)?;
        siege.side.map(|side| (side, siege.progress))
    }

    /// Writes what players see onto the building, when it changed.
    pub(crate) fn publish_siege(&mut self, id: EntityId) {
        let Some(site) = self.economy.buildings.get(&id) else {
            return;
        };
        let siege = self.diplomacy.conquests.sieges.get(&id);
        let progress = siege.map_or(0, |s| {
            (u16::from(s.progress) * 15).div_ceil(u16::from(OCCUPY_SECONDS)) as u8
        });
        let held = below_quarter(site.hp, site.max_hp)
            && siege.is_none_or(|s| s.stall < PATIENCE_SECONDS || s.occupying);
        let mark = crate::SeatMark {
            progress,
            held,
            razers: siege.map_or_else(Vec::new, |s| s.razers.iter().copied().collect()),
        };
        if site.seat == mark {
            return;
        }
        if let Some(site) = self.economy.buildings.get_mut(&id) {
            site.seat = mark;
        }
        self.mark_building_changed(id);
    }

    pub(in crate::game_world) fn soldier(&self, unit: &GameUnit) -> bool {
        unit.hp > 0
            && !unit.kind.is_naval()
            && !matches!(
                unit.kind,
                UnitKind::Villager
                    | UnitKind::Engineer
                    | UnitKind::Monk
                    | UnitKind::King
                    | UnitKind::Governor
                    | UnitKind::Steward
                    | UnitKind::Vassal
                    | UnitKind::Abbot
                    | UnitKind::Ranger
                    | UnitKind::Spy
                    | UnitKind::TradeCart
            )
            && self.armed(unit.player, unit.kind)
    }

    /// Whom a soldier holding his fire at `seat` turns on: someone found beside
    /// it at its last look who could keep him from the town.
    pub(in crate::game_world) fn seat_foe(
        &self,
        holder: &GameUnit,
        seat: EntityId,
    ) -> Option<EntityId> {
        let siege = self.diplomacy.conquests.sieges.get(&seat)?;
        siege.foes.iter().copied().find(|&id| {
            self.unit(id)
                .is_some_and(|x| x.hp > 0 && self.is_enemy(holder.player, x.player))
                && self.unit_visible_to(holder.player, id)
        })
    }

    /// Whether a fighter stood here would be too far to occupy or defend a seat
    /// that can be taken. Such a man is not held in a battle: he walks up.
    pub(in crate::game_world) fn too_far_to_occupy(
        &self,
        seat: EntityId,
        position: aoe_core::WorldPosition,
    ) -> bool {
        self.economy.buildings.get(&seat).is_some_and(|b| {
            b.kind.is_domain_seat()
                && b.is_complete()
                && at_most_half(b.hp, b.max_hp)
                && !beside(b.footprint, position.tile_floor())
        })
    }

    /// The seats this realm has ordered razed.
    pub fn razed_seats(&self, player: PlayerId) -> impl Iterator<Item = EntityId> {
        self.diplomacy
            .conquests
            .sieges
            .iter()
            .filter(move |(_, siege)| siege.razers.contains(&player))
            .map(|(&id, _)| id)
    }

    fn presence_at(&self, site: &crate::GameBuilding) -> Presence {
        let owner = site.player;
        let footprint = site.footprint;
        let r = OCCUPY_TILES;
        let area = TileRect::from_xywh(
            footprint.min.x - r,
            footprint.min.y - r,
            footprint.width() + r * 2,
            footprint.height() + r * 2,
        );
        let mut presence = Presence {
            defended: site.garrison.iter().any(|g| self.soldier(&g.unit)),
            ..Presence::default()
        };
        // Nobody else's unit in any chunk about: only the burning cares who is home.
        if self.quiet_region(owner, area) && !below_quarter(site.hp, site.max_hp) {
            return presence;
        }
        let mut attackers = BTreeMap::<PlayerId, (u32, EntityId)>::new();
        let mut keeper = None::<EntityId>;
        self.visit_units_in_rect(area, |unit| {
            let soldier = self.soldier(unit);
            if !soldier && !(unit.kind == UnitKind::Monk && unit.hp > 0) {
                return;
            }
            if !beside(footprint, unit.position.tile_floor()) {
                return;
            }
            if unit.player == owner || self.allied_seats(owner, unit.player) {
                presence.defended |= soldier;
                keeper = Some(keeper.map_or(unit.id, |id| id.min(unit.id)));
            } else if soldier && self.is_enemy(unit.player, owner) {
                let entry = attackers.entry(unit.player).or_insert((0, unit.id));
                // A close file is one head for all its soldiers.
                entry.0 += 1 + self.ranks.count(unit.id);
                entry.1 = entry.1.min(unit.id);
            }
        });
        presence.foes = keeper.into_iter().collect();
        presence
            .foes
            .extend(attackers.values().map(|&(_, unit)| unit));
        // The side with the most soldiers there, the lower seat on a tie.
        presence.side = attackers
            .iter()
            .max_by_key(|&(&player, &(count, _))| (count, std::cmp::Reverse(player)))
            .map(|(&player, &(_, unit))| (player, unit));
        if let Some((side, _)) = presence.side {
            presence.rivals = attackers
                .keys()
                .any(|&other| other != side && !self.allied_seats(side, other));
        }
        presence
    }

    /// Looks at each watched seat once a second, spread over its ticks.
    pub(crate) fn advance_sieges(&mut self, changed: &mut Vec<EntityId>) {
        if self.diplomacy.conquests.sieges.is_empty() {
            return;
        }
        let _span = self.part_span("combat_sieges");
        let second = u64::from(self.config.tick_hz).max(1);
        let now = self.tick.0;
        let due: Vec<_> = self
            .diplomacy
            .conquests
            .sieges
            .keys()
            .copied()
            .filter(|id| (now + u64::from(id.0)).is_multiple_of(second))
            .collect();
        let world = &*self;
        let seen = parallel::map_with_grain(&due, 8, |&id| {
            world
                .economy
                .buildings
                .get(&id)
                .filter(|b| b.kind.is_domain_seat() && b.is_complete() && b.hp > 0)
                .map(|b| world.presence_at(b))
        });
        for (id, presence) in due.into_iter().zip(seen) {
            match presence {
                Some(presence) => self.siege_turn(id, presence, changed),
                None => {
                    self.diplomacy.conquests.sieges.remove(&id);
                }
            }
        }
    }

    /// One second of one seat.
    fn siege_turn(&mut self, id: EntityId, presence: Presence, changed: &mut Vec<EntityId>) {
        let Some(site) = self.economy.buildings.get(&id) else {
            return;
        };
        let (owner, at) = (site.player, site.footprint.min);
        let (hp, max_hp) = (site.hp, site.max_hp);
        let half = at_most_half(hp, max_hp);
        // A King or manager inside holds it down to a quarter, unless the King is in exile.
        let weak = half
            && (u32::from(hp) * 4 <= u32::from(max_hp)
                || !officer_inside(site)
                || self.king_in_exile(owner));
        let occupier = presence.side.filter(|&(side, _)| {
            weak && !presence.rivals
                && self
                    .diplomacy
                    .conquests
                    .sieges
                    .get(&id)
                    .is_none_or(|s| !s.razers.contains(&side))
                && !presence.defended
                && self.validate_realms(owner, side).is_ok()
        });
        // An ally who now has more soldiers there takes over the count.
        let joined = occupier.is_some_and(|(side, _)| {
            self.diplomacy
                .conquests
                .sieges
                .get(&id)
                .and_then(|s| s.side)
                .is_some_and(|before| self.allied_seats(before, side))
        });
        // A truce or an alliance ends an order to raze.
        let gone: Vec<_> = self
            .diplomacy
            .conquests
            .sieges
            .get(&id)
            .into_iter()
            .flat_map(|s| s.razers.iter().copied())
            .filter(|&p| !self.economy.players.contains_key(&p) || !self.is_enemy(p, owner))
            .collect();
        let Some(siege) = self.diplomacy.conquests.sieges.get_mut(&id) else {
            return;
        };
        if siege.owner.is_some_and(|before| before != owner) {
            (siege.side, siege.progress) = (None, 0);
        }
        siege.owner = Some(owner);
        siege.foes = if below_quarter(hp, max_hp) {
            presence.foes
        } else {
            Vec::new()
        };
        siege.occupying = occupier.is_some();
        if let Some((side, _)) = occupier {
            if siege.side != Some(side) {
                siege.side = Some(side);
                if !joined {
                    siege.progress = 0;
                }
            }
            siege.progress += 1;
        } else {
            siege.progress = siege.progress.saturating_sub(1);
            if siege.progress == 0 {
                siege.side = None;
            }
        }
        let pressed = std::mem::take(&mut siege.pressed);
        if !below_quarter(hp, max_hp) {
            (siege.stall, siege.quiet) = (0, 0);
        } else if presence.side.is_some() || pressed {
            siege.quiet = 0;
            if occupier.is_none() {
                siege.stall = (siege.stall + 1).min(PATIENCE_SECONDS);
            }
        } else {
            siege.quiet += 1;
            if siege.quiet >= PATIENCE_SECONDS {
                (siege.stall, siege.quiet) = (0, 0);
            }
        }
        siege.razers.retain(|p| !gone.contains(p));
        let mut taken = false;
        if !half && siege.progress == 0 && siege.razers.is_empty() {
            self.diplomacy.conquests.sieges.remove(&id);
        } else if let Some((winner, soldier)) = occupier
            && siege.progress >= OCCUPY_SECONDS
        {
            siege.progress = 0;
            taken = true;
            self.diplomacy
                .conquests
                .pending
                .push(Fall::seat(owner, winner, id, soldier, at));
        }
        if !taken {
            self.burn_seat(id, presence.defended, changed);
        }
        self.publish_siege(id);
    }
}
