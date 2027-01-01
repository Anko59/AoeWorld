use crate::{GameWorld, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId};

use crate::civilisation::CivilisationRules;

impl UnitKind {
    pub fn upgraded(self, researched: u128) -> Self {
        CivilisationRules::public().upgrade_unit(self, researched)
    }

    pub fn required_tech(self) -> Option<Tech> {
        CivilisationRules::public()
            .unit_binding(self)
            .and_then(|row| row.required)
    }

    pub fn production_line(self) -> Self {
        static ROOTS: std::sync::LazyLock<[UnitKind; UnitKind::COUNT]> =
            std::sync::LazyLock::new(|| CivilisationRules::public().production_lines());
        ROOTS[self as usize]
    }

    pub fn required_age(self) -> crate::Age {
        if matches!(self, Self::TradeCart | Self::TradeCog) {
            // Market and Dock trade units open in the Feudal Age.
            return crate::Age::Feudal;
        }
        if self == Self::Ranger {
            return crate::Age::Feudal;
        }
        if self.is_naval() && self != Self::FishingShip {
            return match self {
                Self::TransportShip => crate::Age::Dark,
                Self::Galley | Self::FireGalley | Self::DemolitionRaft | Self::Hulk => {
                    crate::Age::Feudal
                }
                Self::WarGalley | Self::FireShip | Self::WarHulk | Self::DemolitionShip => {
                    crate::Age::Castle
                }
                _ => crate::Age::Imperial,
            };
        }
        if matches!(
            self,
            Self::Steward
                | Self::Governor
                | Self::General
                | Self::Abbot
                | Self::Admiral
                | Self::Merchant
                | Self::King
                | Self::Pioneer
                | Self::Chancellor
                | Self::Marshal
                | Self::HighAdmiral
                | Self::Spymaster
                | Self::HighChaplain
                | Self::MasterOfCoin
                | Self::Engineer
                | Self::Spy
                | Self::CavalryArcher
                | Self::CamelRider
                | Self::Scorpion
                | Self::Trebuchet
                | Self::TrebuchetUnpacked
                | Self::Petard
        ) {
            crate::Age::Castle
        } else if self as u8 >= Self::TwoHandedSwordsman as u8 {
            crate::Age::Imperial
        } else if self as u8 >= Self::LongSwordsman as u8 {
            crate::Age::Castle
        } else if matches!(self, Self::Villager | Self::Militia | Self::FishingShip) {
            crate::Age::Dark
        } else {
            crate::Age::Feudal
        }
    }
}
impl CivilisationRules {
    // A prepaid order can still hold an earlier branch if the winning
    // rank trains elsewhere. Validate its ancestry across all active paths.
    pub(crate) fn active_rank_path(
        &self,
        origin: UnitKind,
        current: UnitKind,
        researched: u128,
    ) -> bool {
        let mut reached = [false; UnitKind::COUNT];
        reached[origin as usize] = true;
        loop {
            let mut changed = false;
            for step in self.replacements() {
                let to = step.upgrade.to as usize;
                if reached[step.upgrade.from as usize]
                    && !reached[to]
                    && step.requirement.met(researched)
                {
                    reached[to] = true;
                    changed = true;
                }
            }
            if reached[current as usize] || !changed {
                return reached[current as usize];
            }
        }
    }

    /// Keep the first branching identity even if a single completion
    /// traverses several already researched ranks.
    pub(crate) fn fork_origin(&self, mut source: UnitKind, researched: u128) -> Option<UnitKind> {
        for _ in 0..UnitKind::COUNT {
            let next = self
                .replacements()
                .find(|step| step.upgrade.from == source && step.requirement.met(researched))?;
            if self.has_fork(source) {
                return Some(source);
            }
            source = next.upgrade.to;
        }
        None
    }

    pub(crate) fn has_fork(&self, source: UnitKind) -> bool {
        let mut targets = self
            .replacements()
            .filter(|step| step.upgrade.from == source)
            .map(|step| step.upgrade.to);
        targets
            .next()
            .is_some_and(|first| targets.any(|to| to != first))
    }
}
impl GameWorld {
    pub(crate) fn upgrade_units(
        &mut self,
        player: PlayerId,
        from: UnitKind,
        to: UnitKind,
        changed: &mut Vec<EntityId>,
    ) {
        self.replace_rank(player, from, to, None, changed);
    }

    fn replace_rank(
        &mut self,
        player: PlayerId,
        from: UnitKind,
        to: UnitKind,
        branch: Option<UnitKind>,
        changed: &mut Vec<EntityId>,
    ) {
        if self
            .civilisation_rules(player)
            .is_some_and(|rules| !rules.unit_available(to))
        {
            return;
        }
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let remember = self.research_rules(player).fork_origin(from, researched);
        let matches = |origin: Option<UnitKind>| branch == origin;
        let mut upgraded = 0;
        let maximum = self.unit_max_hit_points(player, to);
        let training = self.player_unit_training(player, to);
        let mut vision = Vec::new();
        let touched = self.units.matching(player, |s| {
            s.kind == from && s.hp > 0 && matches(s.upgrade_origin)
        });
        for at in touched {
            if self.units[at].deserting {
                continue;
            }
            let s = &mut self.units[at].state;
            s.upgrade_origin = s.upgrade_origin.or(remember);
            s.kind = to;
            upgraded += 1 + self.ranks.count(s.id);
            crate::civilisation::set_unit_max_hp(s, maximum);
            changed.push(s.id);
            vision.push(s.id);
        }
        self.refresh_sheltered_units(player, |unit| {
            if unit.kind == from && matches(unit.upgrade_origin) {
                unit.upgrade_origin = unit.upgrade_origin.or(remember);
                unit.kind = to;
                crate::civilisation::set_unit_max_hp(unit, maximum);
                upgraded += 1;
            }
        });
        self.change_unit_census(player, Some(from), Some(to), upgraded);
        let own = self.player_building_ids(player);
        let team = self.economy.team_bonuses.get(&player);
        let profile = self
            .economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map(|seat| &seat.rules);
        for id in own {
            let Some(b) = self.economy.buildings.get_mut(&id) else {
                continue;
            };
            self.vision.dirty_buildings.insert(id);
            // The first item may be a Captain's prepaid recruit. The army
            // indexes its current kind for admission and ratio checks.
            if b.training_head()
                .is_some_and(|head| head.kind.unit() == Some(from) && matches(head.kind.origin()))
                && let Some(captain) = self.economy.captains.recruits.get(&id)
                && let Some(army) = self.economy.captains.armies.get_mut(captain)
            {
                army.pending.insert(id, to);
            }
            for e in &mut b.production_queue {
                if e.kind.unit() == Some(from) && matches(e.kind.origin()) {
                    // Preserve the prepaid order and its timing when the new
                    // actor is made elsewhere. Delivery resolves the rank.
                    let Some(site) = crate::civilisation::Catalogue(profile)
                        .unit(to)
                        .and_then(|row| row.site(b.kind))
                    else {
                        continue;
                    };
                    e.kind = crate::ProductionKind::trained(e.kind.origin().or(remember), to);
                    if training.is_some() {
                        let seconds = site.seconds;
                        let total = u64::from(seconds) * u64::from(self.config.tick_hz);
                        let total =
                            team.map_or(total, |team| team.training_ticks(to, b.kind, total));
                        let total = {
                            let rules = profile.unwrap_or_else(|| CivilisationRules::public());
                            crate::civilisation::scale_creation_time(
                                total,
                                rules.personal_queue_factor(b.kind, Some(to), researched),
                            )
                        };
                        e.progress_ticks = (u128::from(e.progress_ticks) * u128::from(total)
                            / u128::from(e.total_ticks.max(1)))
                            as u64;
                        e.total_ticks = total;
                    }
                }
            }
        }
        for id in vision {
            self.update_unit_vision(id);
        }
    }
}

impl GameWorld {
    pub(super) fn apply_unit_replacements(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let new = self.player_economy(player).map_or(0, |p| p.researched);
        let old = new & !tech.bit();
        let mut sources = Vec::new();
        {
            let profile = self.research_rules(player);
            if !profile
                .replacements()
                .any(|step| step.requirement.met(new) && !step.requirement.met(old))
            {
                return;
            }
            for step in profile.replacements() {
                if step.requirement.met(new) && !sources.contains(&step.upgrade.from) {
                    sources.push(step.upgrade.from);
                }
            }
        }
        for from in sources {
            let previous = self.research_rules(player).resolve_rank(from, old);
            let to = self.research_rules(player).resolve_rank(from, new);
            // Another branch may already have converted the field and the
            // queue. Keep both in step with orders issued after this choice.
            if previous != from && previous != to {
                self.replace_rank(player, previous, to, Some(from), changed);
            }
            if previous == from && from != to {
                self.upgrade_units(player, from, to, changed);
            }
        }
    }
}
