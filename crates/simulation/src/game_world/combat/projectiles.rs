//! Delayed hits with fixed launch and aim points and deterministic accuracy.
use crate::{BuildingKind, DamageKind, GameWorld, civilisation::NativeUnitStat};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, Tick, WorldPosition};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProjectileKind {
    Arrow,
    Javelin,
    Stone,
    Bolt,
    /// Fire streams and boarding hooks use the source's melee damage.
    Melee,
    /// A file sharing an aim point. Store the number of extra shafts
    /// here, before any losses, deployment or joining another file.
    Arrows(u8),
    Javelins(u8),
    Bolts(u8),
}

impl ProjectileKind {
    pub(crate) fn can_lead(self) -> bool {
        !matches!(self, Self::Stone | Self::Melee)
    }

    fn volley(self, extra: u8) -> Self {
        if extra == 0 {
            return self;
        }
        match self {
            Self::Arrow => Self::Arrows(extra),
            Self::Javelin => Self::Javelins(extra),
            Self::Bolt => Self::Bolts(extra),
            // Siege deploys before firing. Ships never form a file.
            _ => self,
        }
    }

    pub(super) fn shots(self) -> u16 {
        match self {
            Self::Arrows(n) | Self::Javelins(n) | Self::Bolts(n) => 1 + u16::from(n),
            _ => 1,
        }
    }

    pub(super) fn code(self) -> u8 {
        match self {
            Self::Arrow => 0,
            Self::Javelin => 1,
            Self::Stone => 2,
            Self::Bolt => 3,
            Self::Melee => 4,
            Self::Arrows(_) => 5,
            Self::Javelins(_) => 6,
            Self::Bolts(_) => 7,
        }
    }

    fn damage_kind(self) -> DamageKind {
        if self == Self::Melee {
            DamageKind::Melee
        } else {
            DamageKind::Pierce
        }
    }
}

mod sources;
mod volleys;
pub use sources::{DatProjectile, dat_projectile};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u64,
    pub player: PlayerId,
    pub attacker: EntityId,
    pub target: EntityId,
    pub from: WorldPosition,
    pub to: WorldPosition,
    pub launched: Tick,
    pub impact: Tick,
    pub kind: ProjectileKind,
    pub(crate) attack: u16,
    pub(crate) bonus: u16,
    pub(crate) secondary: bool,
    /// The launching unit's kind (`None` for buildings): blast, accuracy,
    /// pass-through and secondary-victim bonuses follow it.
    pub(crate) source: Option<crate::UnitKind>,
    pub(crate) building: Option<BuildingKind>,
    /// Native projectile ID, damage kind and launch research. ID zero uses the stock art.
    pub(super) native: Option<(u16, DamageKind, u128)>,
}
impl Projectile {
    pub fn source_kind(&self) -> Option<crate::UnitKind> {
        self.source
    }

    pub fn native_projectile_id(&self) -> Option<u16> {
        if let Some((id, _, _)) = self.native.filter(|(id, _, _)| *id != 0) {
            Some(id)
        } else if self.is_secondary_stone() {
            Some(369)
        } else {
            self.source_kind().and_then(dat_projectile).map(|p| p.id)
        }
    }

    pub(super) fn damage_kind(&self) -> DamageKind {
        self.native
            .map_or_else(|| self.kind.damage_kind(), |(_, kind, _)| kind)
    }

    pub(super) fn is_secondary_stone(&self) -> bool {
        self.kind == ProjectileKind::Stone && self.secondary
    }

    pub fn position(&self, tick: Tick) -> WorldPosition {
        let duration = self.impact.0.saturating_sub(self.launched.0).max(1);
        let elapsed = tick.0.saturating_sub(self.launched.0).min(duration);
        let axis = |a: i32, b: i32| {
            (i64::from(a) + (i64::from(b) - i64::from(a)) * elapsed as i64 / duration as i64) as i32
        };
        WorldPosition::new(axis(self.from.x, self.to.x), axis(self.from.y, self.to.y))
    }
}

impl GameWorld {
    /// Art identity comes from the launch record even if the actor has died.
    pub fn projectile_launcher(&self, shot: &Projectile) -> Option<u16> {
        use crate::UnitKind;
        const STOCK: [Option<u16>; UnitKind::ALL.len()] = {
            let bindings: &[(UnitKind, u16)] = aoe_core::unit_roster!(bindings UnitKind);
            let mut ids = [None; UnitKind::ALL.len()];
            let mut i = 0;
            while i < bindings.len() {
                let (kind, id) = bindings[i];
                ids[kind as usize] = Some(aoe_core::unit_roster!(stats UnitKind kind id));
                i += 1;
            }
            ids
        };
        if let Some(kind) = shot.source {
            if let Some(row) = self.imported_unit_stats(shot.player, kind) {
                return Some(row.native_id);
            }
            return STOCK.get(kind as usize).copied().flatten();
        }
        let kind = self.site_actor(shot.player, shot.building?);
        self.imported_building_stats(shot.player, kind)
            .map(|row| row.native_id)
            .or_else(|| kind.identity()?.1)
    }

    pub fn projectiles(&self) -> impl Iterator<Item = &Projectile> {
        self.combat.projectiles.values()
    }
    pub fn visible_projectiles(&self, player: PlayerId) -> impl Iterator<Item = &Projectile> {
        self.projectiles().filter(move |p| {
            self.visibility(player, p.position(self.tick).tile_floor())
                == crate::TileVisibility::Visible
        })
    }
    pub(in crate::game_world) fn launch_projectile(
        &mut self,
        attacker: EntityId,
        target: EntityId,
        damage: (u16, u16),
        kind: ProjectileKind,
        secondary: bool,
    ) {
        if self.combat.projectiles.len() >= self.economy.limits.projectiles {
            return;
        }
        let source = self.unit(attacker).map(|u| u.kind);
        let Some((player, from)) =
            self.unit(attacker)
                .map(|u| (u.player, u.position))
                .or_else(|| {
                    self.building(attacker).map(|b| {
                        (
                            b.player,
                            WorldPosition::new(
                                (b.footprint.min.x + b.footprint.max.x) * FIXED_SUBUNITS_PER_TILE
                                    / 2,
                                (b.footprint.min.y + b.footprint.max.y) * FIXED_SUBUNITS_PER_TILE
                                    / 2,
                            ),
                        )
                    })
                })
        else {
            return;
        };
        if !self.firing_target_visible(player, attacker, target) {
            return;
        }
        let Some(mut to) = self.attack_goal(target, player).map(|g| g.centre()) else {
            return;
        };
        // Licensed DE projectiles 363, 365 and 504 all move at 7 tiles/s.
        let building = source
            .is_none()
            .then(|| self.building(attacker).map(|b| b.kind))
            .flatten();
        let native = source
            .and_then(|kind| self.unit_projectile(player, kind))
            .or_else(|| self.building_projectile(player, building?));
        let speed = native.map_or_else(
            || {
                source.and_then(dat_projectile).map_or(
                    if kind == ProjectileKind::Stone {
                        350
                    } else {
                        700
                    },
                    |p| p.speed_hundredths,
                )
            },
            |(shot, _)| shot.speed_hundredths,
        );
        let ticks = flight_ticks(from, to, speed, self.config.tick_hz);
        if kind.can_lead()
            && self.has_ability(player, crate::Tech::Ballistics, source, building)
            && let Some(u) = self.unit(target).filter(|u| u.moving)
        {
            let lead = |now: i32, previous: i32, limit: i32| {
                (i64::from(now) + (i64::from(now) - i64::from(previous)) * ticks as i64)
                    .clamp(0, i64::from(limit) * i64::from(FIXED_SUBUNITS_PER_TILE) - 1)
                    as i32
            };
            to = WorldPosition::new(
                lead(u.position.x, u.previous_position.x, self.config.width_tiles),
                lead(
                    u.position.y,
                    u.previous_position.y,
                    self.config.height_tiles,
                ),
            );
        }
        let researched = if source.is_some() {
            self.player_economy(player).map_or(0, |p| p.researched)
        } else {
            0
        };
        let launch = native
            .map(|(projectile, kind)| (projectile.id, kind, researched))
            .or_else(|| {
                let source = source?;
                let terms = self.damage_effects(player, source, researched);
                let (effects, researched) = (terms.changes, terms.researched);
                effects
                    .iter()
                    .any(|effect| {
                        researched & effect.tech.bit() != 0
                            && (effect.stat.changes_blast()
                                || matches!(
                                    effect.stat,
                                    NativeUnitStat::Attack(_) | NativeUnitStat::Accuracy
                                ))
                    })
                    .then_some((0, kind.damage_kind(), researched))
            });
        let shot = Projectile {
            id: self.combat.next_projectile,
            player,
            attacker,
            target,
            from,
            to,
            launched: self.tick,
            impact: Tick(self.tick.0.saturating_add(ticks)),
            kind: kind.volley(self.ranks.count(attacker) as u8),
            attack: damage.0,
            bonus: damage.1,
            secondary,
            source,
            building,
            native: launch,
        };
        if self.insert_projectile(shot) && !secondary {
            self.launch_volley(shot, speed);
            self.launch_bonus_projectiles(shot);
        }
    }

    fn insert_projectile(&mut self, shot: Projectile) -> bool {
        let Some(next) = shot.id.checked_add(1) else {
            return false;
        };
        self.combat.next_projectile = next;
        self.combat.projectiles.insert(shot.id, shot);
        self.combat.impacts.insert((shot.impact, shot.id));
        self.combat.records.launch((shot.attacker, shot.player));
        true
    }
    pub(super) fn advance_projectiles(&mut self, changed: &mut Vec<EntityId>) {
        let _span = self.part_span("combat_projectiles");
        debug_assert_eq!(self.combat.impacts.len(), self.combat.projectiles.len());
        let mut due = Vec::new();
        while let Some(&(impact, id)) = self.combat.impacts.first()
            && impact <= self.tick
        {
            self.combat.impacts.pop_first();
            due.push(id);
        }
        // In identity order, as a scan of `projectiles` takes them.
        due.sort_unstable();
        for id in due {
            if let Some(p) = self.combat.projectiles.remove(&id) {
                if self.resolve_native_projectile_blast(p, changed) {
                    // This shot resolved its main and surrounding impacts.
                } else if p.kind == ProjectileKind::Stone {
                    self.resolve_splash(p, changed);
                } else if p.source.is_some_and(crate::UnitKind::is_scorpion) {
                    self.resolve_pass_through(p, changed);
                } else if self.projectile_misses(&p) {
                    // A miss lands harmlessly; DE's stray-hit rule is not modelled.
                } else if p.kind == ProjectileKind::Melee
                    || self.unit(p.target).is_none_or(|u| {
                        let dx = i64::from(u.position.x) - i64::from(p.to.x);
                        let dy = i64::from(u.position.y) - i64::from(p.to.y);
                        dx * dx + dy * dy <= i64::from(FIXED_SUBUNITS_PER_TILE / 2).pow(2)
                    })
                {
                    self.resolve_projectile_hit(p, changed);
                }
                self.combat
                    .records
                    .finish_attack((p.attacker, p.player), self.statistics_tick());
            }
        }
    }
}

fn flight_ticks(from: WorldPosition, to: WorldPosition, speed: u16, hz: u32) -> u64 {
    let dx = i64::from(to.x) - i64::from(from.x);
    let dy = i64::from(to.y) - i64::from(from.y);
    let square = (dx * dx + dy * dy) as u64;
    let floor = square.isqrt();
    let distance = floor + u64::from(floor * floor < square);
    (distance * u64::from(hz) * 100)
        .div_ceil(u64::from(speed) * FIXED_SUBUNITS_PER_TILE as u64)
        .max(1)
}

pub(super) fn projectile_roll(id: u64, attacker: EntityId) -> u64 {
    // SplitMix64 keyed by identity, independent of worker order.
    let mut z = (id ^ (u64::from(attacker.0) << 32)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests;
