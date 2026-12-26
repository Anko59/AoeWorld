//! Install seat rules and apply their public baselines to the world.
use super::{
    BuildingBaseline, CivilisationError, CivilisationRules, ImportedUnit, ResearchBaseline,
    SeatRules,
};
use crate::{Age, BuildingKind, GameWorld, Stockpile, Tech, UnitCombat, UnitKind};
use aoe_core::PlayerId;

impl GameWorld {
    /// Install rules before placing this seat. The immutable baselines also
    /// travel with the snapshot, so restoring needs no installed DAT.
    pub fn set_civilisation_rules(
        &mut self,
        player: PlayerId,
        mut rules: CivilisationRules,
    ) -> Result<(), CivilisationError> {
        let index = usize::from(player.0);
        if !rules.valid()
            || self.civilisation_rules(player).is_some()
            || self.economy.players.contains_key(&player)
            || (self.next_entity_id != 0 && self.units().any(|unit| unit.player == player))
        {
            return Err(CivilisationError(player));
        }
        // Deserialised profiles bypass the setter. Apply the same placement
        // rule before hashing the seat, leaving saved building records alone.
        if let Some(farm) = rules.building(BuildingKind::Farm) {
            rules.set_building(BuildingKind::Farm, farm);
        }
        let bytes = postcard::to_allocvec(&rules).map_err(|_| CivilisationError(player))?;
        let automatic_research = crate::TECH_RULES
            .iter()
            .map(|row| row.tech)
            .chain(rules.imported_technologies().map(|(tech, _)| tech))
            .filter(|&tech| {
                rules.tech_available(tech)
                    && rules.tech(tech).is_some_and(ResearchBaseline::is_automatic)
            })
            .collect();
        self.economy
            .civilisations
            .resize_with(self.economy.civilisations.len().max(index + 1), || None);
        let catalog = super::Catalogue(Some(&rules));
        let mut military_sites = Vec::new();
        let queues = BuildingKind::CODES
            .iter()
            .map(|&building| {
                let mut queue = Vec::new();
                for entry in catalog.queue(building) {
                    if entry.class.soldier_role().is_some()
                        && military_sites.last() != Some(&building)
                    {
                        military_sites.push(building);
                    }
                    queue.push(entry.kind);
                }
                queue
            })
            .collect();
        self.economy.civilisations[index] = Some(SeatRules {
            queues,
            military_sites,
            castle_unique_units: rules.castle_unit_families().into_keys().collect(),
            trait_stats: rules.trait_stats(),
            rules,
            digest: *blake3::hash(&bytes).as_bytes(),
            automatic_research,
        });
        self.refresh_team_bonuses(player);
        Ok(())
    }

    pub fn civilisation_rules(&self, player: PlayerId) -> Option<&CivilisationRules> {
        self.economy
            .civilisations
            .get(usize::from(player.0))?
            .as_ref()
            .map(|seat| &seat.rules)
    }

    /// The imported name of `player`'s civilisation, which titles its managers.
    pub(in crate::game_world) fn civilisation_name(&self, player: PlayerId) -> Option<&str> {
        self.civilisation_rules(player)?.name()
    }

    pub(in crate::game_world) fn civilisation_castle_unique(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> bool {
        self.economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .is_some_and(|seat| seat.castle_unique_units.contains(&kind))
    }

    pub(in crate::game_world) fn automatic_research(&self, player: PlayerId) -> &[Tech] {
        self.economy
            .civilisations
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .map_or(&[], |seat| seat.automatic_research.as_slice())
    }

    pub(crate) fn base_unit_stats(&self, player: PlayerId, kind: UnitKind) -> &UnitCombat {
        if kind.is_imported() {
            return self
                .imported_unit_stats(player, kind)
                .map_or_else(|| crate::unit_combat(kind), |row| &row.combat);
        }
        self.civilisation_rules(player)
            .and_then(|rules| rules.unit(kind))
            .unwrap_or_else(|| crate::unit_combat(kind))
    }

    /// Converted units retain their unit identity even if the receiving
    /// civilisation cannot produce that line itself.
    pub(crate) fn imported_unit_stats(
        &self,
        player: PlayerId,
        kind: UnitKind,
    ) -> Option<&ImportedUnit> {
        self.imported_unit_with_research(player, kind, 0)
            .map(|(row, _)| row)
    }

    /// Converted units retain their roster stats. Only shared built-in research
    /// applies to foreign kinds, since imported technology slots can name
    /// different technologies in different civilisations.
    pub(crate) fn imported_unit_with_research(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> Option<(&ImportedUnit, u128)> {
        if let Some(row) = self
            .civilisation_rules(player)
            .and_then(|profile| profile.imported_unit(kind))
        {
            return Some((row, researched));
        }
        self.economy
            .civilisations
            .iter()
            .flatten()
            .find_map(|seat| seat.rules.imported_unit(kind))
            .map(|row| (row, researched & super::imported::BUILT_IN_TECHS))
    }

    pub(crate) fn upgrade_unit_kind(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> UnitKind {
        self.civilisation_rules(player).map_or_else(
            || kind.upgraded(researched),
            |profile| profile.upgrade_unit(kind, researched),
        )
    }

    pub(crate) fn building_baseline(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Option<BuildingBaseline> {
        if kind.is_imported() {
            return self
                .imported_building_stats(player, kind)
                .map(|row| row.baseline);
        }
        self.civilisation_rules(player)?.building(kind)
    }

    pub(crate) fn building_footprint(&self, player: PlayerId, kind: BuildingKind) -> [i32; 2] {
        self.building_baseline(player, kind).map_or_else(
            || [kind.rules().side, kind.rules().depth],
            |base| base.footprint.map(i32::from),
        )
    }

    pub(crate) fn building_cost(&self, player: PlayerId, kind: BuildingKind) -> Stockpile {
        let cost = self
            .building_baseline(player, kind)
            .map_or(kind.rules().cost, |base| base.cost);
        self.native_production_price(player, super::PriceTarget::Building(kind), cost)
    }

    pub(crate) fn native_production_price(
        &self,
        player: PlayerId,
        target: super::PriceTarget,
        cost: Stockpile,
    ) -> Stockpile {
        self.civilisation_rules(player).map_or(cost, |rules| {
            let researched = self
                .player_economy(player)
                .map_or(0, |state| state.researched);
            rules.prices().price(target, researched, cost)
        })
    }

    pub(crate) fn building_age_stats(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        age: Age,
    ) -> (u16, u8) {
        if kind.is_imported()
            && let Some(base) = self.building_baseline(player, kind)
        {
            return (base.hp, base.los);
        }
        let (hp, los) = kind.age_stats(age);
        let Some(rules) = self.civilisation_rules(player) else {
            return (hp, los);
        };
        let Some(base) = rules.building(kind) else {
            return (hp, los);
        };
        let (generic_hp, generic_los) = kind.age_stats(kind.rules().age);
        let hp_delta = rules.building_age_hp_delta(kind, i64::from(hp) - i64::from(generic_hp));
        (
            (i64::from(base.hp) + hp_delta).clamp(1, 60_000) as u16,
            (i32::from(los) + i32::from(base.los) - i32::from(generic_los)).clamp(0, 64) as u8,
        )
    }

    pub(crate) fn research_baseline(&self, player: PlayerId, tech: Tech) -> ResearchBaseline {
        let generic = tech.rules();
        self.civilisation_rules(player)
            .and_then(|rules| rules.tech(tech))
            .unwrap_or(ResearchBaseline {
                cost: generic.cost,
                seconds: generic.seconds,
                requirement: None,
            })
    }
}
