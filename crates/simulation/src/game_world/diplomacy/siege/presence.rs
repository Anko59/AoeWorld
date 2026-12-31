//! Who stands at a seat: its defenders and those who could take it.
use super::*;

/// Who stands at a seat.
#[derive(Default)]
pub(super) struct Presence {
    /// The attacking side and one of its soldiers.
    pub(super) side: Option<(PlayerId, EntityId)>,
    /// Attackers who are not allies of one another: nobody takes it.
    pub(super) rivals: bool,
    /// Soldiers of the owner or of his allies.
    pub(super) defended: bool,
    /// A soldier or Monk of the owner's side, then one soldier per attacker.
    pub(super) foes: Vec<EntityId>,
}

impl GameWorld {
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

    /// Health left after a blow that folds a whole file's strikes into one: an
    /// army that would hold its fire does not carry a seat past that point.
    pub(in crate::game_world) fn held_back(
        &self,
        attacker: PlayerId,
        seat: EntityId,
        after: u16,
    ) -> u16 {
        let Some(site) = self.economy.buildings.get(&seat) else {
            return after;
        };
        let razing = self
            .diplomacy
            .conquests
            .sieges
            .get(&seat)
            .is_some_and(|siege| siege.razers.contains(&attacker));
        if !site.kind.is_domain_seat()
            || !site.is_complete()
            || below_quarter(site.hp, site.max_hp)
            || razing
            || !self.is_enemy(attacker, site.player)
        {
            return after;
        }
        after.max(site.max_hp.saturating_sub(1) / 4)
    }

    /// Whom a soldier holding his fire at `seat` turns on: someone found beside
    /// it at its last look who could keep him from the town.
    pub(in crate::game_world) fn seat_foe(
        &self,
        holder: &GameUnit,
        seat: EntityId,
    ) -> Option<EntityId> {
        let kind = holder.kind;
        // What batters walls or blows itself up does not turn on men.
        if kind.targets_buildings_only()
            || kind.is_ram()
            || kind.is_trebuchet()
            || kind == UnitKind::Petard
        {
            return None;
        }
        let siege = self.diplomacy.conquests.sieges.get(&seat)?;
        siege.foes.iter().copied().find(|&id| {
            self.unit(id)
                .is_some_and(|x| x.hp > 0 && self.is_enemy(holder.player, x.player))
                && self.unit_visible_to(holder.player, id)
        })
    }

    /// Whether `target` is a soldier `holder` can strike from where he stands.
    pub(in crate::game_world) fn soldier_in_reach(
        &self,
        holder: &GameUnit,
        target: EntityId,
    ) -> bool {
        let stats = self.unit_state_stats(holder);
        let (_, range) = self.native_attack_ranges(holder.player, &stats);
        self.unit(target).is_some_and(|u| self.soldier(&u))
            && self
                .attack_order_goal(target, holder.player, true)
                .is_some_and(|goal| goal.distance_squared(holder.position) <= range * range)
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

    pub(super) fn presence_at(&self, site: &crate::GameBuilding) -> Presence {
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
        // A soldier before a Monk, then the lower id.
        let mut keeper = None::<(bool, EntityId)>;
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
                let key = (!soldier, unit.id);
                keeper = Some(keeper.map_or(key, |best| best.min(key)));
            } else if soldier && self.is_enemy(unit.player, owner) {
                let entry = attackers.entry(unit.player).or_insert((0, unit.id));
                // A close file is one head for all its soldiers.
                entry.0 += 1 + self.ranks.count(unit.id);
                entry.1 = entry.1.min(unit.id);
            }
        });
        presence.foes = keeper.into_iter().map(|(_, id)| id).collect();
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
}
