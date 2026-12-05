use super::*;
use crate::Stockpile;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum OfficeAlert {
    Attacked,
    HolderLost,
    IntentImpossible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OfficeThreat {
    pub at: TileCoord,
    pub seen: u64,
}

/// A report carries either an ordinary alert or the sightings of a watch.
/// A watch can still raise an alert without losing its observations.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Notice {
    Attacked,
    HolderLost,
    IntentImpossible,
    Intelligence {
        report: Box<IntelReport>,
        alert: Option<OfficeAlert>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OfficeReport {
    pub tick: u64,
    pub strength: u32,
    pub units: BTreeMap<crate::UnitKind, u32>,
    pub health: u32,
    pub working: u32,
    pub needs: u32,
    pub stock: Option<Stockpile>,
    pub delivered_per_minute: [u64; 4],
    pub threat: Option<OfficeThreat>,
    pub progress: u32,
    pub(crate) notice: Option<Notice>,
}

impl OfficeReport {
    pub fn alert(&self) -> Option<OfficeAlert> {
        match self.notice.as_ref()? {
            Notice::Attacked => Some(OfficeAlert::Attacked),
            Notice::HolderLost => Some(OfficeAlert::HolderLost),
            Notice::IntentImpossible => Some(OfficeAlert::IntentImpossible),
            Notice::Intelligence { alert, .. } => *alert,
        }
    }

    pub fn intelligence(&self) -> Option<&IntelReport> {
        match &self.notice {
            Some(Notice::Intelligence { report, .. }) => Some(report),
            _ => None,
        }
    }

    pub(crate) fn set_alert(&mut self, value: Option<OfficeAlert>) {
        if let Some(Notice::Intelligence { alert, .. }) = &mut self.notice {
            *alert = value;
            return;
        }
        self.notice = value.map(|alert| match alert {
            OfficeAlert::Attacked => Notice::Attacked,
            OfficeAlert::HolderLost => Notice::HolderLost,
            OfficeAlert::IntentImpossible => Notice::IntentImpossible,
        });
    }

    pub(crate) fn set_intelligence(&mut self, report: IntelReport) {
        let alert = self.alert();
        self.notice = Some(Notice::Intelligence {
            report: Box::new(report),
            alert,
        });
    }

    pub(crate) fn include(&mut self, unit: crate::GameUnit) {
        self.strength += 1;
        *self.units.entry(unit.kind).or_default() += 1;
        self.health += u32::from(unit.hp);
        self.working += u32::from(unit.task != crate::UnitTask::Idle);
    }
}

impl Offices {
    pub(crate) fn aggregate(&self, id: OfficeId, tick: u64) -> OfficeReport {
        let mut total = OfficeReport {
            tick,
            ..Default::default()
        };
        let previous = self.get(id).and_then(|office| office.last_report.as_ref());
        for (_, child) in self.reports(id) {
            total.strength = total.strength.saturating_add(child.strength);
            total.health = total.health.saturating_add(child.health);
            total.working = total.working.saturating_add(child.working);
            total.needs = total.needs.saturating_add(child.needs);
            total.progress = total.progress.saturating_add(child.progress);
            for (&kind, &count) in &child.units {
                let total = total.units.entry(kind).or_default();
                *total = total.saturating_add(count);
            }
            if child
                .threat
                .is_some_and(|threat| total.threat.is_none_or(|old| threat.seen > old.seen))
            {
                total.threat = child.threat;
            }
            if previous.is_none_or(|report| child.tick > report.tick) {
                total.set_alert(total.alert().or_else(|| child.alert()));
            }
        }
        total
    }
}

impl GameWorld {
    pub(in crate::game_world) fn notify_holder_lost(&mut self, id: OfficeId) {
        self.economy.offices.vacate(id);
        let mut report = OfficeReport {
            tick: self.tick.0,
            ..Default::default()
        };
        if let Some(prior) = self
            .office(id)
            .and_then(|office| office.last_report.as_ref())
            && let Some(survey) = prior.intelligence()
        {
            report.threat = prior.threat;
            report.set_intelligence(survey.clone());
        }
        report.set_alert(Some(OfficeAlert::HolderLost));
        self.economy.offices.report(id, report);
    }
}
