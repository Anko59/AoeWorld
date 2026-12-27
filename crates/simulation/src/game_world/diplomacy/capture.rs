//! Settlement of hostile blows, in the order combat resolved them.
use super::*;
use crate::{GameUnit, UnitKind, game_world::match_statistics::Death};
use aoe_core::{AlertKind, ConquestEvent, ConquestKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Fall {
    pub(super) loser: PlayerId,
    pub(super) winner: PlayerId,
    pub(super) seat: bool,
    entity: EntityId,
    attacker: EntityId,
    at: TileCoord,
}

impl Fall {
    pub(super) fn event(self, kind: ConquestKind, tick: u64) -> ConquestEvent {
        ConquestEvent {
            tick,
            kind,
            winner: self.winner,
            loser: self.loser,
            entity: self.entity,
            attacker: Some(self.attacker),
            at: self.at,
        }
    }
}

pub(super) fn manager(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::Governor | UnitKind::Steward | UnitKind::Vassal
    )
}

impl GameWorld {
    /// The crossing blow has already settled this seat. No later hit
    /// in this combat pass can earn damage or razing credit for it.
    pub(crate) fn claimed_seat(&self, id: EntityId) -> bool {
        self.diplomacy
            .conquests
            .pending
            .iter()
            .any(|fall| fall.seat && fall.entity == id)
    }

    /// Complete seats alone have a capture threshold. At less than half
    /// health a newly vacant town falls to the next enemy hit.
    pub(crate) fn claim_seat(&mut self, id: EntityId, source: (EntityId, PlayerId)) -> bool {
        let Some(site) = self.economy.buildings.get(&id) else {
            return false;
        };
        if !site.kind.is_domain_seat() || !site.is_complete() {
            return false;
        }
        let loser = site.player;
        let (attacker, winner) = source;
        if !self.is_enemy(winner, loser) || self.validate_diplomacy_pair(loser, winner).is_err() {
            return false;
        }
        if site.hp != 0
            && (u32::from(site.hp) * 4 + u32::from(self.combat.hp_quarters[id.0 as usize])
                > u32::from(site.max_hp) * 2
                || !self.king_in_exile(loser)
                    && site
                        .garrison
                        .iter()
                        .any(|g| manager(g.unit.kind) || g.unit.kind == UnitKind::King))
        {
            return false;
        }
        let at = site.footprint.min;
        let standing = (site.max_hp / 4).max(1);
        // Keep a valid standing building even if a different kingdom
        // changes hands first during this same combat pass.
        if let Some(site) = self.building_mut(id) {
            site.hp = standing;
        }
        self.combat.hp_quarters[id.0 as usize] = 0;
        self.diplomacy.conquests.pending.push(Fall {
            loser,
            winner,
            seat: true,
            attacker,
            entity: id,
            at,
        });
        true
    }

    /// The victim can be a passenger. Cargo deaths retain the ship's killer.
    pub(crate) fn officer_fell(&mut self, unit: GameUnit, cause: Death) {
        let loser = unit.player;
        let king = unit.kind == UnitKind::King;
        let reigned = king && self.diplomacy.conquests.crowns.remove(&loser).is_some();
        let at = self
            .economy
            .embarked
            .get(&unit.id)
            .and_then(|&id| self.unit(id))
            .unwrap_or(unit)
            .position
            .tile_floor();
        let Some((attacker, winner)) = cause
            .source()
            .filter(|&(_, p)| self.validate_diplomacy_pair(loser, p).is_ok())
        else {
            if reigned {
                // A wild animal or accident defeats the player but has no realm.
                self.invalidate_deals(loser);
                self.diplomacy.conquests.unclaimed.insert(loser);
                self.raise_alert(
                    loser,
                    AlertKind::KingKilled,
                    Some(unit.id),
                    None,
                    (at, None),
                    "Your King has died. Your reign is over.".into(),
                );
            }
            return;
        };
        let fall = Fall {
            loser,
            winner,
            seat: false,
            entity: unit.id,
            attacker,
            at,
        };
        let kind = if king {
            ConquestKind::KingKilled
        } else {
            ConquestKind::ManagerKilled
        };
        self.report_conquest(fall.event(kind, self.statistics_tick()));
        if reigned {
            self.diplomacy.conquests.pending.push(fall);
        }
    }

    pub(super) fn has_other_seat(&self, player: PlayerId, except: EntityId) -> bool {
        [BuildingKind::TownCenter, BuildingKind::Castle]
            .into_iter()
            .any(|kind| {
                self.player_buildings_of(player, kind)
                    .any(|b| b.id != except && b.is_complete())
            })
    }

    /// Returns true when the whole kingdom must be transferred instead.
    pub(super) fn capture_seat(&mut self, fall: Fall, changed: &mut Vec<EntityId>) -> bool {
        let Fall {
            loser,
            winner,
            entity,
            attacker,
            ..
        } = fall;
        let source = (attacker, winner);
        let Some(site) = self.economy.buildings.get_mut(&entity) else {
            return false;
        };
        if site.player != loser {
            return false;
        }
        let holders: Vec<_> = site
            .garrison
            .iter()
            .filter(|g| manager(g.unit.kind))
            .map(|g| g.unit.id)
            .collect();
        for holder in holders {
            self.kill_holder(entity, holder, source, changed);
        }
        let capital = self.king(loser).and_then(|(_, home)| home);
        let whole = capital == Some(entity) || !self.has_other_seat(loser, entity);
        if whole {
            // The realm is already falling. Count the death, but do not
            // schedule a second transfer when it passes through kill_unit.
            if let Some(crown) = self.diplomacy.conquests.crowns.remove(&loser) {
                if let Some(home) = crown.capital {
                    self.kill_holder(home, crown.king, source, changed);
                } else if let Some(&index) = self.lookup.get(&crown.king) {
                    if let Some(ship) = self.economy.embarked.get(&crown.king)
                        && let Some(cargo) = self.economy.cargo.get_mut(ship)
                    {
                        cargo.retain(|&id| id != crown.king);
                    }
                    self.kill_unit_with_cause(index, Death::Weapon(attacker, winner));
                    changed.push(crown.king);
                }
            }
        } else if let Err(reason) = self.transfer_domain(entity, winner, changed) {
            // Recover from a failed terrain page read without falling back
            // to a guessed border or awarding the seat to the next attacker.
            if reason == HandoverError::GroundUnavailable {
                self.diplomacy.conquests.pending.push(fall);
            }
            return false;
        }
        self.diplomacy.domains_captured += 1;
        self.report_conquest(fall.event(ConquestKind::SeatCaptured, self.statistics_tick()));
        whole
    }

    /// Full administrative history. Player views get only their two-party logs.
    pub fn conquest_events(&self) -> &[ConquestEvent] {
        &self.diplomacy.conquests.history
    }

    pub(super) fn report_conquest(&mut self, event: ConquestEvent) {
        let (kind, lost, won) = match event.kind {
            ConquestKind::SeatCaptured => (
                AlertKind::SeatCaptured,
                "An enemy captured your seat and its domain.",
                "Your army captured a seat and its domain. Send a new manager.",
            ),
            ConquestKind::ManagerKilled => (
                AlertKind::ManagerKilled,
                "",
                "Your army killed an enemy manager.",
            ),
            ConquestKind::KingKilled => (
                AlertKind::KingKilled,
                "Your King was killed. Your reign is over.",
                "Your army killed the enemy King.",
            ),
            ConquestKind::KingdomTaken => (
                AlertKind::KingdomTaken,
                "Your kingdom has fallen.",
                "You conquered a kingdom. Its lands and people are yours.",
            ),
        };
        let place = (event.at, self.economy.provinces.at(event.at));
        // A manager's owner already gets the role-specific death alert.
        for (player, text) in [(event.loser, lost), (event.winner, won)] {
            if !text.is_empty() {
                self.raise_alert(player, kind, Some(event.entity), None, place, text.into());
            }
        }
        self.log_diplomacy(
            event.loser,
            event.winner,
            DiplomacyMessage::Conquest(ConquestEvent {
                attacker: None,
                ..event
            }),
        );
        self.diplomacy.conquests.history.push(event);
    }
}
