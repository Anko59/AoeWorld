use crate::{GameWorld, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId};

/// Index the public research table once. The same edges drive order
/// resolution, prerequisites, tooltips and field upgrades. Each project
/// line is a chain. Additional seat edges can branch or cross chains.
#[derive(Clone, Copy)]
struct Rank {
    required: Option<Tech>,
    next: Option<UnitKind>,
    previous: Option<UnitKind>,
}

const fn ranks() -> [Rank; UnitKind::COUNT] {
    let mut rows = [Rank {
        required: None,
        next: None,
        previous: None,
    }; UnitKind::COUNT];
    let mut n = 0;
    while n < crate::TECH_RULES.len() {
        let tech = &crate::TECH_RULES[n];
        if let crate::TechEffect::UpgradeUnits(pairs) = tech.effect {
            let mut j = 0;
            while j < pairs.len() {
                let (from, to) = pairs[j];
                assert!(rows[from as usize].next.is_none());
                assert!(rows[to as usize].required.is_none());
                rows[from as usize].next = Some(to);
                rows[to as usize].previous = Some(from);
                rows[to as usize].required = Some(tech.tech);
                j += 1;
            }
        }
        n += 1;
    }
    // Unlocks without replacing an earlier type.
    rows[UnitKind::HandCannoneer as usize].required = Some(Tech::Chemistry);
    rows[UnitKind::BombardCannon as usize].required = Some(Tech::Chemistry);
    // Packing changes the actor, while the production line stays the same.
    rows[UnitKind::TrebuchetUnpacked as usize].previous = Some(UnitKind::Trebuchet);
    let mut i = 0;
    while i < rows.len() {
        let mut cursor = rows[i].previous;
        let mut links = 0;
        while let Some(previous) = cursor {
            links += 1;
            assert!(links < UnitKind::COUNT);
            cursor = rows[previous as usize].previous;
        }
        i += 1;
    }
    rows
}

static RANKS: [Rank; UnitKind::COUNT] = ranks();

impl UnitKind {
    /// A later rank may be granted directly, even without the intervening
    /// research. Always use the furthest researched successor.
    pub fn upgraded(self, researched: u128) -> Self {
        let mut current = self;
        let mut next = RANKS[self as usize].next;
        while let Some(kind) = next {
            let rank = RANKS[kind as usize];
            if rank
                .required
                .is_some_and(|tech| researched & tech.bit() != 0)
            {
                current = kind;
            }
            next = rank.next;
        }
        current
    }

    pub(crate) fn next_rank(self) -> Option<Self> {
        RANKS[self as usize].next
    }

    pub fn required_tech(self) -> Option<Tech> {
        RANKS[self as usize].required
    }

    pub fn production_line(mut self) -> Self {
        while let Some(previous) = RANKS[self as usize].previous {
            self = previous;
        }
        self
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
impl GameWorld {
    pub(crate) fn upgrade_units(
        &mut self,
        player: PlayerId,
        from: UnitKind,
        to: UnitKind,
        changed: &mut Vec<EntityId>,
    ) {
        if self
            .civilisation_rules(player)
            .is_some_and(|rules| !rules.unit_available(to))
        {
            return;
        }
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let mut upgraded = 0;
        let maximum = self.unit_max_hit_points(player, to);
        let training = self.player_unit_training(player, to);
        let mut vision = Vec::new();
        let touched = self.units.matching(player, |s| s.kind == from && s.hp > 0);
        for at in touched {
            if self.units[at].deserting {
                continue;
            }
            let s = &mut self.units[at].state;
            s.kind = to;
            upgraded += 1 + self.ranks.count(s.id);
            crate::civilisation::set_unit_max_hp(s, maximum);
            changed.push(s.id);
            vision.push(s.id);
        }
        self.refresh_sheltered_units(player, |unit| {
            if unit.kind == from {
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
                .is_some_and(|head| head.kind.unit() == Some(from))
                && let Some(captain) = self.economy.captains.recruits.get(&id)
                && let Some(army) = self.economy.captains.armies.get_mut(captain)
            {
                army.pending.insert(id, to);
            }
            for e in &mut b.production_queue {
                if e.kind.unit() == Some(from) {
                    e.kind = crate::ProductionKind::Unit(to);
                    if let Some(training) = training {
                        let seconds = crate::civilisation::Catalogue(profile)
                            .unit(to)
                            .filter(|entry| entry.sites.len() > 1)
                            .and_then(|entry| entry.site(b.kind))
                            .map_or(training.seconds, |site| site.seconds);
                        let total = u64::from(seconds) * u64::from(self.config.tick_hz) * 100
                            / crate::training_speed_percent(b.kind, researched);
                        let total =
                            team.map_or(total, |team| team.training_ticks(to, b.kind, total));
                        let total = profile.map_or(total, |rules| {
                            crate::civilisation::scale_creation_time(
                                total,
                                rules.personal_queue_factor(b.kind, Some(to), researched),
                            )
                        });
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
        let pairs = match crate::TECH_RULES.get(tech as usize).map(|row| row.effect) {
            Some(crate::TechEffect::UpgradeUnits(pairs)) => pairs,
            _ => &[],
        };
        let mut sources: Vec<_> = pairs.iter().map(|&(from, _)| from).collect();
        if let Some(profile) = self.civilisation_rules(player) {
            for step in profile.replacements() {
                if step.requirement.met(new)
                    && !step.requirement.met(old)
                    && !sources.contains(&step.upgrade.from)
                {
                    sources.push(step.upgrade.from);
                }
            }
        }
        for from in sources {
            let to = self.upgrade_unit_kind(player, from, new);
            if from != to {
                self.upgrade_units(player, from, to, changed);
            }
        }
    }
}
