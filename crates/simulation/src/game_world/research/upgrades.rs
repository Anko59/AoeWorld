use crate::{GameWorld, Tech, UnitKind};
use aoe_core::{EntityId, PlayerId};

impl UnitKind {
    /// The single current identity of each production line.
    pub fn upgraded(self, researched: u128) -> Self {
        let has = |t: Tech| researched & t.bit() != 0;
        match self {
            Self::Galley | Self::WarGalley if has(Tech::HeavyWarships) => Self::Galleon,
            Self::Galley if has(Tech::WarGalley) => Self::WarGalley,
            Self::FireGalley | Self::FireShip if has(Tech::HeavyWarships) => Self::FastFireShip,
            Self::FireGalley if has(Tech::WarGalley) => Self::FireShip,
            Self::Hulk | Self::WarHulk if has(Tech::HeavyWarships) => Self::Carrack,
            Self::Hulk if has(Tech::WarGalley) => Self::WarHulk,
            Self::DemolitionRaft | Self::DemolitionShip if has(Tech::HeavyDemolitionShip) => {
                Self::HeavyDemolitionShip
            }
            Self::DemolitionRaft if has(Tech::DemolitionShip) => Self::DemolitionShip,
            Self::CannonGalleon if has(Tech::EliteCannonGalleon) => Self::EliteCannonGalleon,
            Self::Militia | Self::ManAtArms | Self::LongSwordsman | Self::TwoHandedSwordsman
                if has(Tech::Champion) =>
            {
                Self::Champion
            }
            Self::Militia | Self::ManAtArms | Self::LongSwordsman
                if has(Tech::TwoHandedSwordsman) =>
            {
                Self::TwoHandedSwordsman
            }
            Self::Militia | Self::ManAtArms if has(Tech::LongSwordsman) => Self::LongSwordsman,
            Self::Militia if has(Tech::ManAtArms) => Self::ManAtArms,
            Self::Spearman | Self::Pikeman if has(Tech::Halberdier) => Self::Halberdier,
            Self::Spearman if has(Tech::Pikeman) => Self::Pikeman,
            Self::Archer | Self::Crossbowman if has(Tech::Arbalester) => Self::Arbalester,
            Self::Archer if has(Tech::Crossbowman) => Self::Crossbowman,
            Self::Skirmisher if has(Tech::EliteSkirmisher) => Self::EliteSkirmisher,
            Self::Knight | Self::Cavalier if has(Tech::Paladin) => Self::Paladin,
            Self::Knight if has(Tech::Cavalier) => Self::Cavalier,
            Self::Scout | Self::LightCavalry if has(Tech::Hussar) => Self::Hussar,
            Self::Scout if has(Tech::LightCavalry) => Self::LightCavalry,
            Self::BatteringRam | Self::CappedRam if has(Tech::SiegeRam) => Self::SiegeRam,
            Self::BatteringRam if has(Tech::CappedRam) => Self::CappedRam,
            Self::Mangonel | Self::Onager if has(Tech::SiegeOnager) => Self::SiegeOnager,
            Self::Mangonel if has(Tech::Onager) => Self::Onager,
            Self::CavalryArcher if has(Tech::HeavyCavalryArcher) => Self::HeavyCavalryArcher,
            Self::CamelRider if has(Tech::HeavyCamelRider) => Self::HeavyCamelRider,
            Self::Scorpion if has(Tech::HeavyScorpion) => Self::HeavyScorpion,
            _ => self,
        }
    }
    pub fn required_tech(self) -> Option<Tech> {
        match self {
            Self::WarGalley | Self::FireShip | Self::WarHulk => Some(Tech::WarGalley),
            Self::Galleon | Self::FastFireShip | Self::Carrack => Some(Tech::HeavyWarships),
            Self::DemolitionShip => Some(Tech::DemolitionShip),
            Self::HeavyDemolitionShip => Some(Tech::HeavyDemolitionShip),
            Self::EliteCannonGalleon => Some(Tech::EliteCannonGalleon),
            Self::ManAtArms => Some(Tech::ManAtArms),
            Self::LongSwordsman => Some(Tech::LongSwordsman),
            Self::Pikeman => Some(Tech::Pikeman),
            Self::Crossbowman => Some(Tech::Crossbowman),
            Self::EliteSkirmisher => Some(Tech::EliteSkirmisher),
            Self::LightCavalry => Some(Tech::LightCavalry),
            Self::TwoHandedSwordsman => Some(Tech::TwoHandedSwordsman),
            Self::Champion => Some(Tech::Champion),
            Self::Halberdier => Some(Tech::Halberdier),
            Self::Arbalester => Some(Tech::Arbalester),
            Self::Cavalier => Some(Tech::Cavalier),
            Self::Paladin => Some(Tech::Paladin),
            Self::Hussar => Some(Tech::Hussar),
            Self::CappedRam => Some(Tech::CappedRam),
            Self::SiegeRam => Some(Tech::SiegeRam),
            Self::Onager => Some(Tech::Onager),
            Self::SiegeOnager => Some(Tech::SiegeOnager),
            Self::HeavyCavalryArcher => Some(Tech::HeavyCavalryArcher),
            Self::HeavyCamelRider => Some(Tech::HeavyCamelRider),
            Self::HeavyScorpion => Some(Tech::HeavyScorpion),
            Self::HandCannoneer | Self::BombardCannon => Some(Tech::Chemistry),
            _ => None,
        }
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
                | Self::Abbot
                | Self::Captain
                | Self::Merchant
                | Self::Pioneer
                | Self::Chancellor
                | Self::Marshal
                | Self::Admiral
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
        let mut upgraded = 0;
        let bonus = self
            .base_unit_stats(player, to)
            .hp
            .saturating_sub(self.base_unit_stats(player, from).hp);
        let native_hp =
            (from.is_imported() || to.is_imported()).then(|| self.unit_max_hit_points(player, to));
        let training = self.base_unit_stats(player, to).training;
        let sites = to
            .is_imported()
            .then(|| {
                self.imported_unit_stats(player, to)
                    .map(|row| row.training_sites.clone())
            })
            .flatten();
        let mut vision = Vec::new();
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let touched = self.units.matching(player, |s| s.kind == from && s.hp > 0);
        for at in touched {
            let s = &mut self.units[at].state;
            s.kind = to;
            upgraded += 1 + self.ranks.count(s.id);
            if let Some(maximum) = native_hp {
                crate::civilisation::set_unit_max_hp(s, maximum);
            } else {
                s.hp += bonus;
                s.max_hp += bonus;
            }
            changed.push(s.id);
            vision.push(s.id);
        }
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
            for e in &mut b.production_queue {
                if e.kind.unit() == Some(from) {
                    e.kind = crate::ProductionKind::Unit(to);
                    if let Some(training) = training {
                        let seconds = sites
                            .as_ref()
                            .and_then(|sites| sites.iter().find(|site| site.building == b.kind))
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
    pub(super) fn apply_triggered_upgrades(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(profile) = self.civilisation_rules(player) else {
            return;
        };
        let new = self.player_economy(player).map_or(0, |p| p.researched);
        let old = new & !tech.bit();
        let upgrades: Vec<_> = profile
            .triggered_upgrades()
            .iter()
            .filter(|effect| effect.requirement.met(new) && !effect.requirement.met(old))
            .map(|effect| effect.upgrade)
            .collect();
        for upgrade in upgrades {
            self.upgrade_units(player, upgrade.from, upgrade.to, changed);
            self.upgrade_sheltered_line(player, upgrade.from, upgrade.to);
        }
    }
}
