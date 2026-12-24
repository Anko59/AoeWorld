//! A Governor's decided actions, applied in office order against the live world.
use super::*;

impl GameWorld {
    pub(super) fn apply_governor_action(&mut self, id: OfficeId, player: PlayerId, action: Action) {
        match action {
            Action::Train(site, kind, order) => match self.issue_train(player, site, kind) {
                Ok(_) if order => {
                    self.alert_governor_order(id, None);
                    self.economy.offices.clear_intent(id);
                }
                Err(error) if order => self.alert_governor_order(id, Some(error)),
                _ => {}
            },
            Action::Build(at, builder) => {
                // Two Governors can choose the same worker on a shared phase.
                if builder.is_none_or(|id| !self.economy.builders.contains_key(&id))
                    && self
                        .issue_build(
                            player,
                            builder.as_slice(),
                            BuildingKind::TownCenter,
                            at,
                            false,
                        )
                        .is_ok()
                {
                    self.economy
                        .offices
                        .governor_acted(GovernorAct::CentreFunded);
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
