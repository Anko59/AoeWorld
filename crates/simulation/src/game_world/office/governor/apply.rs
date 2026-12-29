//! A Governor's decided actions, applied in office order against the live world.
use super::*;

impl GameWorld {
    /// The province loses its Governor. The training switch was the Governor's,
    /// and nobody else would turn it on again.
    pub(super) fn governor_lost(&mut self, id: OfficeId) {
        self.notify_holder_lost(id);
        self.economy.offices.forget_waits(id);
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

    /// `Err` names the work that waits and what for.
    pub(super) fn apply_governor_action(
        &mut self,
        plan: &Plan,
        player: PlayerId,
        action: Action,
    ) -> Result<(), (GovernorWork, GovernorStop)> {
        let id = plan.id;
        self.governor_can_pay(player, &action, &plan.stops)?;
        match action {
            Action::Train(site, kind, order) => {
                self.with_spending_authority(!order, |w| w.issue_train(player, site, kind))
                    .map_err(|error| self.training_stop(player, kind, error))?;
                if order {
                    self.alert_governor_done(id);
                    self.economy.offices.clear_intent(id);
                }
            }
            Action::Build(kind, at, builder, order) => {
                // Two Governors can choose the same worker on a shared phase.
                if builder.is_some_and(|id| self.economy.builders.contains_key(&id)) {
                    return Err((funds::site_of(kind), GovernorStop::NoBuilder));
                }
                // A Council request can outlive its dispatch tick. Only a
                // personal order (including a royal approval) may draw below the floor.
                let personal = order
                    && self
                        .office(id)
                        .and_then(|o| o.direct_intent(self.tick.0))
                        .is_some_and(|i| {
                            matches!(
                                i.goal,
                                Goal::Governor(GovernorGoal::FoundTown { managed: false })
                            )
                        });
                self.with_spending_authority(!personal, |w| {
                    w.issue_build(player, builder.as_slice(), kind, at, false)
                })
                .map_err(|error| self.building_stop(player, kind, error))?;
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
                    self.alert_governor_done(id);
                    self.economy.offices.clear_intent(id);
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
                self.alert_governor_done(id);
                self.economy.offices.clear_intent(id);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/apply.rs"]
mod tests;
