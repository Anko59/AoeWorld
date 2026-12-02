use super::*;

impl OfficeReport {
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
                total.alert = total.alert.or(child.alert);
            }
        }
        total
    }
}

impl GameWorld {
    pub(in crate::game_world) fn notify_holder_lost(&mut self, id: OfficeId) {
        self.economy.offices.vacate(id);
        self.economy.offices.report(
            id,
            OfficeReport {
                tick: self.tick.0,
                alert: Some(OfficeAlert::HolderLost),
                ..Default::default()
            },
        );
    }
}
