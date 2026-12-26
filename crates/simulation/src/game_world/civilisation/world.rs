//! Install seat rules and apply their public baselines to the world.
use super::{CivilisationError, CivilisationRules, ResearchBaseline, SeatRules};
use crate::{BuildingKind, GameWorld, Stockpile, Tech, UnitKind};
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
        let mut queues = vec![Vec::new(); BuildingKind::CODES.len()];
        let mut armed = [0; UnitKind::COUNT.div_ceil(64)];
        let mut classes = vec![-1; UnitKind::COUNT].into_boxed_slice();
        let mut military = [false; BuildingKind::CODES.len()];
        for entry in catalog.units() {
            let code = entry.kind as usize;
            classes[code] = entry.dat_class.unwrap_or(-1);
            // The summary attack can be 0 while the damage table hits by
            // armour class (an unpacked Trebuchet).
            let hits = rules
                .unit_damage(entry.kind)
                .is_some_and(|damage| damage.attacks.iter().any(|&(_, amount)| amount > 0));
            if entry.combat.attack > 0 || hits {
                armed[code / 64] |= 1_u64 << (code % 64);
            }
            for site in entry.sites {
                let index = site.building as usize;
                if !queues[index].contains(&entry.kind) {
                    queues[index].push(entry.kind);
                }
                military[index] |= entry.class.soldier_role().is_some();
            }
        }
        let military_sites = BuildingKind::CODES
            .into_iter()
            .filter(|&b| military[b as usize])
            .collect();
        self.economy.civilisations[index] = Some(SeatRules {
            queues,
            armed,
            classes,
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
