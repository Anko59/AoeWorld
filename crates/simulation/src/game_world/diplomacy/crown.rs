//! A crown travels with a real, non-replaceable unit. Only arrivals and
//! departures change the clock. No scan of the realms on ordinary ticks.
use super::*;
use crate::{GameBuilding, GameUnit, UnitKind};
use aoe_core::TileRect;
use serde::{Deserialize, Serialize};

const SIEGE_TILES: i32 = 30;
const EXILE_SECONDS: u64 = 3 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Crown {
    pub(super) king: EntityId,
    pub(super) capital: Option<EntityId>,
    pub(super) since: u64,
}

impl Conquests {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        for crown in self.crowns.values_mut() {
            crown.since = at(crown.since);
        }
    }

    /// Reject a restore that lost a King or his capital during placement.
    pub(crate) fn restored_kings(&self, world: &GameWorld) -> bool {
        self.crowns
            .iter()
            .all(|(&owner, crown)| world.king(owner) == Some((crown.king, crown.capital)))
    }

    pub(crate) fn valid_crowns(&self, save: &crate::WorldSnapshot) -> bool {
        let seats = save
            .buildings
            .iter()
            .filter(|b| {
                b.kind.admits(UnitKind::King)
                    && b.state == crate::ConstructionState::Complete
                    && b.hp > 0
            })
            .map(|b| (b.id, b.player))
            .collect::<BTreeMap<_, _>>();
        let ships: BTreeMap<_, _> = save
            .units
            .iter()
            .filter(|r| r.unit.kind == UnitKind::TransportShip && r.unit.hp > 0)
            .map(|r| (r.unit.id, r.unit.player))
            .collect();
        let mut seen = BTreeSet::new();
        for record in save.units.iter().filter(|r| r.unit.kind == UnitKind::King) {
            let owner = record.unit.player;
            let Some(crown) = self.crowns.get(&owner) else {
                return false;
            };
            if !seen.insert(owner)
                || record.unit.id != crown.king
                || record.unit.hp == 0
                || record.garrison_in != crown.capital
                || record
                    .embarked_in
                    .is_some_and(|id| ships.get(&id) != Some(&owner))
                || crown.since > save.tick
                || self.surrendered.contains_key(&owner)
                || self.unclaimed.contains(&owner)
                || crown.capital.is_some_and(|id| {
                    seats.get(&id) != Some(&owner) || record.embarked_in.is_some()
                })
            {
                return false;
            }
        }
        seen.len() == self.crowns.len()
    }
}

impl GameWorld {
    /// Living King and capital. A travelling King has no capital.
    pub fn king(&self, player: PlayerId) -> Option<(EntityId, Option<EntityId>)> {
        self.diplomacy
            .conquests
            .crowns
            .get(&player)
            .map(|c| (c.king, c.capital))
    }

    pub fn crown_state(&self, player: PlayerId) -> Option<aoe_core::CrownState> {
        use aoe_core::CrownState;
        let &Crown {
            king,
            capital,
            since,
        } = self.diplomacy.conquests.crowns.get(&player)?;
        Some(match capital {
            Some(capital) => CrownState::Seated { king, capital },
            None => CrownState::Away {
                king,
                exile_at: since.saturating_add(EXILE_SECONDS * u64::from(self.config.tick_hz)),
            },
        })
    }

    pub fn king_in_exile(&self, player: PlayerId) -> bool {
        matches!(self.crown_state(player), Some(aoe_core::CrownState::Away { exile_at, .. }) if self.tick.0 >= exile_at)
    }

    pub(crate) fn crown_at(&mut self, player: PlayerId, king: EntityId, capital: Option<EntityId>) {
        self.diplomacy.conquests.crowns.insert(
            player,
            Crown {
                king,
                capital,
                since: if capital.is_none() { self.tick.0 } else { 0 },
            },
        );
    }

    fn besieged(&self, player: PlayerId, site: TileRect) -> bool {
        let r = SIEGE_TILES;
        let area = TileRect::from_xywh(
            site.min.x - r,
            site.min.y - r,
            site.width() + r * 2,
            site.height() + r * 2,
        );
        let mut close = false;
        self.visit_units_in_rect(area, |unit| {
            if close
                || unit.hp == 0
                || self.is_deserter(unit.id)
                || !self.is_enemy(unit.player, player)
            {
                return;
            }
            let tile = unit.position.tile_floor();
            let x = tile.x - tile.x.clamp(site.min.x, site.max.x - 1);
            let y = tile.y - tile.y.clamp(site.min.y, site.max.y - 1);
            close = x * x + y * y <= r * r;
        });
        close
    }

    pub(crate) fn protected_unit(&self, unit: &GameUnit) -> bool {
        if unit.kind == UnitKind::King {
            return true;
        }
        let at = unit.position.tile_floor();
        let shelter = TileRect::from_xywh(at.x, at.y, 1, 1);
        use super::capture::manager;
        if manager(unit.kind) {
            return self.besieged(unit.player, shelter);
        }
        unit.kind == UnitKind::TransportShip
            && self
                .transport_cargo(unit.id)
                .iter()
                .filter_map(|&id| self.unit(id))
                .any(|passenger| {
                    passenger.kind == UnitKind::King
                        || manager(passenger.kind) && self.besieged(unit.player, shelter)
                })
    }

    /// A mass deletion cannot leave a fleeing King without any seat to take.
    pub(crate) fn deletes_last_seat(&self, player: PlayerId, sorted: &[EntityId]) -> bool {
        self.king(player).is_some()
            && sorted.iter().any(|id| {
                self.economy
                    .buildings
                    .get(id)
                    .is_some_and(|b| b.kind.is_domain_seat() && b.is_complete())
            })
            && ![BuildingKind::TownCenter, BuildingKind::Castle]
                .into_iter()
                .any(|kind| {
                    self.player_buildings_of(player, kind)
                        .any(|b| b.is_complete() && sorted.binary_search(&b.id).is_err())
                })
    }

    pub(crate) fn protected_seat(&self, site: &GameBuilding) -> bool {
        site.is_complete()
            && (site.garrison.iter().any(|g| g.unit.kind == UnitKind::King)
                || site.kind.is_domain_seat() && self.besieged(site.player, site.footprint)
                || site.bridge_span.is_some_and(|span| {
                    self.king(site.player)
                        .and_then(|(id, _)| self.unit(id))
                        .is_some_and(|king| span.contains(king.position.tile_floor()))
                }))
    }
}
