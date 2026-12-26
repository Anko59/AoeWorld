//! A Governor's decided actions, applied in office order against the live world.
use super::*;

impl GameWorld {
    /// The province loses its Governor. The training switch was the Governor's,
    /// and nobody else would turn it on again.
    pub(super) fn governor_lost(&mut self, id: OfficeId) {
        self.notify_holder_lost(id);
        let Some((player, Some(province))) =
            self.office(id).map(|o| (o.player, o.territory.province))
        else {
            return;
        };
        let there: Vec<_> = self
            .economy
            .steward_homes
            .values()
            .filter(|home| home.player == player && !home.realm_office)
            .filter(|home| self.economy.provinces.at(home.center.tile_floor()) == Some(province))
            .map(|home| home.id)
            .collect();
        for steward in there {
            let Some(settings) = self.steward_settings(steward).filter(|s| !s.training) else {
                continue;
            };
            let settings = StewardSettings {
                training: true,
                ..settings
            };
            let _ = self.issue_steward_settings(player, steward, settings);
        }
    }

    pub(super) fn apply_governor_action(&mut self, id: OfficeId, player: PlayerId, action: Action) {
        if !self.governor_can_pay(player, &action) {
            return;
        }
        match action {
            Action::Train(site, kind, order) => match self.issue_train(player, site, kind) {
                Ok(_) if order => {
                    self.alert_governor_order(id, None);
                    self.economy.offices.clear_intent(id);
                }
                Err(error) if order => self.alert_governor_order(id, Some(error)),
                _ => {}
            },
            Action::Build(kind, at, builder, order) => {
                // Two Governors can choose the same worker on a shared phase.
                if builder.is_none_or(|id| !self.economy.builders.contains_key(&id))
                    && self
                        .issue_build(player, builder.as_slice(), kind, at, false)
                        .is_ok()
                {
                    self.economy
                        .offices
                        .governor_acted(if kind == BuildingKind::Outpost {
                            GovernorAct::OutpostFunded
                        } else {
                            GovernorAct::CentreFunded
                        });
                    // The site may lie too far from the owner's click to be found again: the
                    // order is done with the foundation, or the next visit would lay another.
                    if order {
                        self.alert_governor_order(id, None);
                        self.economy.offices.clear_intent(id);
                    }
                }
            }
            Action::Resume(site, builder) => {
                if self.economy.builders.assigned_count(site) == 0
                    && self.available_hand(builder).is_some()
                {
                    let _ = self.issue_construct(player, &[builder], site);
                }
            }
            Action::Garrison(vassal, castle) => {
                if self.issue_garrison(player, vassal, castle).is_ok() {
                    self.economy
                        .offices
                        .governor_acted(GovernorAct::VassalGarrisoned);
                }
            }
            Action::Training(steward, training) => {
                if let Some(settings) = self.steward_settings(steward)
                    && self
                        .issue_steward_settings(
                            player,
                            steward,
                            StewardSettings {
                                training,
                                ..settings
                            },
                        )
                        .is_ok()
                {
                    self.economy.offices.governor_acted(if training {
                        GovernorAct::TrainingEnabled
                    } else {
                        GovernorAct::TrainingStopped
                    });
                }
            }
            Action::Focus(steward, weights) => {
                self.set_steward_weights(player, steward, weights);
            }
            Action::Finish => {
                self.alert_governor_order(id, None);
                self.economy.offices.clear_intent(id);
            }
        }
    }
}
