//! The Town Center panel supplies player intents to its Prefect.
use super::*;
use crate::{Goal, Intent, OfficeAlert, OfficeId, OfficeRank, OfficeReport};

impl GameWorld {
    pub(super) fn set_prefect_seat(
        &mut self,
        id: EntityId,
        previous: Option<EntityId>,
        next: Option<(EntityId, (PlayerId, WorldPosition))>,
    ) {
        if previous == next.map(|(town, _)| town) {
            return;
        }
        if let Some(town) = previous {
            let seat = OfficeId::new(town, OfficeRank::Prefect);
            self.notify_holder_lost(seat);
            self.vacate_province_steward(seat, id);
        }
        if let Some((town, (player, center))) = next {
            let phase = self.economy.stewards.active.len() as u64;
            self.seat_prefect(town, id, player, center, phase);
            let office = OfficeId::new(town, OfficeRank::Prefect);
            let settings = self.economy.steward_homes[&id].settings;
            // A person's Steward keeps its own settings, also over what the
            // last holder of this office ordered. AI realms are as before.
            let default = self.steward_default_settings(player);
            let ai = self.diplomacy.conquests.ai_seats.contains(&player);
            if self.office(office).is_some_and(|office| {
                let tick = self.tick.0;
                match office.direct_intent(tick) {
                    Some(intent) if !ai => intent.goal != Goal::Economy(settings),
                    _ => settings != default && (!ai || office.intent(tick).is_none()),
                }
            }) {
                self.set_prefect_intent(id, player, settings);
            }
        }
    }

    /// What a new Steward of `player` is set to. A person's trains villagers;
    /// an AI realm's office keeps training off, as before.
    pub(in crate::game_world) fn steward_default_settings(
        &self,
        player: PlayerId,
    ) -> StewardSettings {
        StewardSettings {
            training: !self.diplomacy.conquests.ai_seats.contains(&player),
            ..StewardSettings::default()
        }
    }

    pub(super) fn set_prefect_intent(
        &mut self,
        id: EntityId,
        player: PlayerId,
        settings: StewardSettings,
    ) {
        let seat = self.economy.steward_homes[&id].center.tile_floor();
        if let Some(office) = self.economy.offices.held_by(OfficeRank::Prefect, id) {
            self.economy.offices.direct(
                player,
                office,
                Intent::ongoing(Goal::Economy(settings), seat),
            );
        }
    }

    pub(super) fn publish_prefect_report(&mut self, id: EntityId, work: u64) {
        let home = &self.economy.steward_homes[&id];
        let mut report = OfficeReport {
            tick: self.tick.0,
            progress: work as u32,
            ..Default::default()
        };
        for unit in home
            .workers
            .iter()
            .chain(&home.navy.ships)
            .filter_map(|&id| self.unit(id))
        {
            report.include(unit);
        }
        report.needs = home
            .cap()
            .saturating_sub(report.strength as usize)
            .min(u32::MAX as usize) as u32;
        let food = matches!(home.status.wait, StewardWait::Food);
        report.set_alert(food.then_some(OfficeAlert::IntentImpossible));
        report.stock = self.player_economy(home.player).map(|p| p.stockpile);
        let Some(office) = self.economy.offices.held_by(OfficeRank::Prefect, id) else {
            return;
        };
        self.economy.offices.report(office, report);
    }
}
