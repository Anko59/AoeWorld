//! Team bonuses that change unit stats (DAT team attack and armour
//! commands): every mutual ally of the provider gets them, once per
//! distinct civilisation, recomputed with the other team bonuses.
use super::{CivilisationRules, GameWorld, NativeStatChange, NativeUnitStat, UnitKind};
use aoe_core::{DiplomaticStance, PlayerId};
use std::collections::BTreeMap;

pub(crate) type TeamStats = BTreeMap<UnitKind, Vec<(NativeUnitStat, NativeStatChange)>>;

impl CivilisationRules {
    pub fn set_team_unit_stats(
        &mut self,
        kind: UnitKind,
        changes: Vec<(NativeUnitStat, NativeStatChange)>,
    ) {
        if changes.is_empty() {
            self.team_unit_stats.remove(&kind);
        } else {
            self.team_unit_stats.insert(kind, changes);
        }
    }

    pub fn team_unit_stats(&self, kind: UnitKind) -> &[(NativeUnitStat, NativeStatChange)] {
        self.team_unit_stats.get(&kind).map_or(&[], Vec::as_slice)
    }

    pub(super) fn team_stats_valid(&self) -> bool {
        self.team_unit_stats.len() <= 256
            && self.team_unit_stats.values().all(|changes| {
                changes.len() <= 64
                    && changes.iter().all(|(stat, _)| {
                        matches!(
                            stat,
                            NativeUnitStat::Attack(_)
                                | NativeUnitStat::Armour(_)
                                | NativeUnitStat::Range
                        )
                    })
            })
    }
}

impl GameWorld {
    pub(super) fn refresh_team_stats(&mut self, player: PlayerId) {
        let sources = self
            .diplomatic_overrides(player)
            .filter(|&(ally, stance)| {
                stance == DiplomaticStance::Ally && self.allied_seats(ally, player)
            })
            .map(|(ally, _)| ally);
        let mut distinct = BTreeMap::new();
        for source in std::iter::once(player).chain(sources) {
            if let Some(rules) = self.civilisation_rules(source) {
                distinct.entry(rules.id()).or_insert(&rules.team_unit_stats);
            }
        }
        let mut next = TeamStats::new();
        for stats in distinct.into_values() {
            for (&kind, changes) in stats {
                next.entry(kind)
                    .or_default()
                    .extend(changes.iter().copied());
            }
        }
        if next.is_empty() {
            self.economy.team_stats.remove(&player);
        } else {
            self.economy.team_stats.insert(player, next);
        }
    }

    /// A class attack or armour of `kind` in whole points, with the team
    /// bonuses of the seat's allies applied to `base`.
    pub(crate) fn team_stat(
        &self,
        player: PlayerId,
        kind: UnitKind,
        stat: NativeUnitStat,
        base: i32,
    ) -> i32 {
        let Some(changes) = self
            .economy
            .team_stats
            .get(&player)
            .and_then(|stats| stats.get(&kind))
        else {
            return base;
        };
        let value = changes
            .iter()
            .filter(|(row, _)| *row == stat)
            .fold(i64::from(base) * 100, |value, (_, change)| {
                change.apply(value)
            });
        (value / 100).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }

    /// Attack classes a team bonus gives `kind` beyond its own list.
    pub(crate) fn team_attack_classes(&self, player: PlayerId, kind: UnitKind) -> Vec<i16> {
        let mut classes: Vec<_> = self
            .economy
            .team_stats
            .get(&player)
            .and_then(|stats| stats.get(&kind))
            .into_iter()
            .flatten()
            .filter_map(|(stat, _)| match stat {
                NativeUnitStat::Attack(class) => Some(*class),
                _ => None,
            })
            .collect();
        classes.sort_unstable();
        classes.dedup();
        classes
    }
}
