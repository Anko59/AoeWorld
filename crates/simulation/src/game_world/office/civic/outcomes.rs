use super::*;

/// Office effects still present in the world when the game score samples it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CivicOutcomes {
    pub expansion_towns: u64,
    pub church_relics: u64,
    pub church_chaplains: u64,
    pub intelligence_watches: u64,
    pub intelligence_contacts: u64,
}

impl GameWorld {
    pub fn civic_outcomes(&self) -> CivicOutcomes {
        let mut towns = BTreeSet::new();
        let mut monasteries = BTreeSet::new();
        let mut watches = BTreeSet::new();
        let mut contacts = BTreeSet::new();
        let mut chaplains = 0;
        let oldest = self
            .tick
            .0
            .saturating_sub(u64::from(self.config.tick_hz) * 120);
        for office in self.offices() {
            if let Some(report) = office
                .last_report
                .as_ref()
                .and_then(OfficeReport::intelligence)
            {
                contacts.extend(
                    report
                        .contacts
                        .iter()
                        .filter(|contact| contact.seen >= oldest)
                        .map(|&contact| (office.player, contact.key())),
                );
            }
            let Some(intent) = office.intent(self.tick.0) else {
                continue;
            };
            match office.id.rank {
                OfficeRank::Pioneer => {
                    if let Some(town) = self.building_at(intent.at)
                        && self
                            .office(OfficeId::new(town, OfficeRank::Prefect))
                            .is_some_and(|p| p.holder.is_some() && p.player == office.player)
                    {
                        towns.insert(town);
                    }
                }
                OfficeRank::Abbot => {
                    if office.holder.is_some()
                        && office
                            .chaplain_assignment(self.tick.0)
                            .is_some_and(|army| self.chaplain_target(army, office.player).is_some())
                    {
                        chaplains += 1;
                    }
                    if let Some(site) = self.building_at(office.territory.seat)
                        && self.building(site).is_some_and(|b| {
                            b.player == office.player && b.kind == BuildingKind::Monastery
                        })
                    {
                        monasteries.insert(site);
                    }
                }
                OfficeRank::RangerCaptain if intent.goal == Goal::Civic(CivicGoal::Watchtower) => {
                    if let Some(site) = self.outpost_site(office, intent.at)
                        && let Some(id) = self.building_at(site)
                        && self.building(id).is_some_and(|b| b.is_complete())
                    {
                        watches.insert(id);
                    }
                }
                OfficeRank::Outrider => {
                    if let Some(scout) = office.holder
                        && office.last_report.as_ref().is_some_and(|report| {
                            report.threat.is_some_and(|threat| {
                                self.tick.0.saturating_sub(threat.seen)
                                    <= u64::from(self.config.tick_hz) * 30
                            })
                        })
                    {
                        watches.insert(scout);
                    }
                }
                _ => {}
            }
        }
        CivicOutcomes {
            expansion_towns: towns.len() as u64,
            church_relics: monasteries
                .into_iter()
                .map(|site| u64::from(self.monastery_relic_count(site)))
                .sum(),
            church_chaplains: chaplains,
            intelligence_watches: watches.len() as u64,
            intelligence_contacts: contacts.len() as u64,
        }
    }
}
