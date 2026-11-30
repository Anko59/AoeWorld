//! Integer baseline and availability for the fixed gameplay kinds a seat uses.
use crate::{Age, BuildingAttack, BuildingKind, GameWorld, Stockpile, Tech, UnitCombat, UnitKind};
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct BuildingBaseline {
    pub cost: Stockpile,
    pub seconds: u32,
    pub hp: u16,
    pub los: u8,
    pub footprint: [u8; 2],
    pub melee_armour: i16,
    pub pierce_armour: u16,
    pub attack: Option<BuildingAttack>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResearchPrerequisites {
    pub technologies: u128,
    pub required: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct ResearchBaseline {
    pub cost: Stockpile,
    pub seconds: u32,
    pub requirement: Option<ResearchPrerequisites>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct CivilisationRules {
    id: u16,
    units: Vec<Option<UnitCombat>>,
    buildings: Vec<Option<BuildingBaseline>>,
    techs: Vec<Option<ResearchBaseline>>,
    unavailable_units: u64,
    unavailable_buildings: u64,
    unavailable_techs: u128,
}

impl CivilisationRules {
    pub fn new(id: u16) -> Self {
        Self {
            id,
            units: vec![None; crate::UNIT_COMBAT.len()],
            buildings: vec![None; crate::BUILDING_RULES.len()],
            techs: vec![None; crate::TECH_RULES.len()],
            unavailable_units: 0,
            unavailable_buildings: 0,
            unavailable_techs: 0,
        }
    }

    pub fn id(&self) -> u16 {
        self.id
    }

    pub fn set_unit(&mut self, stats: UnitCombat) {
        self.units[stats.kind as usize] = Some(stats);
    }

    pub fn set_building(&mut self, kind: BuildingKind, baseline: BuildingBaseline) {
        self.buildings[kind as usize] = Some(baseline);
    }

    pub fn set_tech(&mut self, kind: Tech, baseline: ResearchBaseline) {
        self.techs[kind as usize] = Some(baseline);
    }

    pub fn set_unit_available(&mut self, kind: UnitKind, available: bool) {
        let bit = 1 << kind as u8;
        self.unavailable_units = (self.unavailable_units & !bit) | (u64::from(!available) * bit);
    }

    pub fn set_building_available(&mut self, kind: BuildingKind, available: bool) {
        let bit = 1 << kind as u8;
        self.unavailable_buildings =
            (self.unavailable_buildings & !bit) | (u64::from(!available) * bit);
    }

    pub fn set_tech_available(&mut self, tech: Tech, available: bool) {
        let bit = tech.bit();
        self.unavailable_techs = (self.unavailable_techs & !bit) | (u128::from(!available) * bit);
    }

    pub fn unit_available(&self, kind: UnitKind) -> bool {
        self.unavailable_units & (1 << kind as u8) == 0
    }

    pub fn building_available(&self, kind: BuildingKind) -> bool {
        self.unavailable_buildings & (1 << kind as u8) == 0
    }

    pub fn tech_available(&self, tech: Tech) -> bool {
        self.unavailable_techs & tech.bit() == 0
    }

    pub(crate) fn upgrade_unit(&self, kind: UnitKind, mut researched: u128) -> UnitKind {
        loop {
            let next = kind.upgraded(researched);
            if next == kind || self.unit_available(next) {
                return next;
            }
            let Some(tech) = next
                .required_tech()
                .filter(|tech| researched & tech.bit() != 0)
            else {
                return kind;
            };
            researched &= !tech.bit();
        }
    }

    pub(crate) fn unit(&self, kind: UnitKind) -> Option<&UnitCombat> {
        self.units[kind as usize].as_ref()
    }

    pub(crate) fn building(&self, kind: BuildingKind) -> Option<BuildingBaseline> {
        self.buildings[kind as usize]
    }

    pub(crate) fn tech(&self, tech: Tech) -> Option<ResearchBaseline> {
        self.techs[tech as usize]
    }

    fn valid(&self) -> bool {
        self.id != 0
            && self.units.len() == crate::UNIT_COMBAT.len()
            && self.buildings.len() == crate::BUILDING_RULES.len()
            && self.techs.len() == crate::TECH_RULES.len()
            && self
                .units
                .iter()
                .enumerate()
                .all(|(index, row)| row.is_none_or(|s| s.kind as usize == index && s.hp > 0))
            && self
                .buildings
                .iter()
                .flatten()
                .all(|row| row.hp > 0 && row.footprint.iter().all(|tiles| (1..=8).contains(tiles)))
            && self.techs.iter().flatten().all(|row| {
                row.requirement
                    .is_none_or(|p| u32::from(p.required) <= p.technologies.count_ones())
            })
    }
}

#[derive(Debug, thiserror::Error)]
#[error("invalid or already installed civilisation rules for seat {0:?}")]
pub struct CivilisationError(PlayerId);

#[derive(Debug)]
pub(crate) struct SeatRules {
    pub(super) rules: CivilisationRules,
    pub(super) digest: [u8; 32],
}

impl GameWorld {
    /// Install rules before placing this seat. The immutable baselines also
    /// travel with the snapshot, so restoring needs no installed DAT.
    pub fn set_civilisation_rules(
        &mut self,
        player: PlayerId,
        rules: CivilisationRules,
    ) -> Result<(), CivilisationError> {
        let index = usize::from(player.0);
        if !rules.valid()
            || self.civilisation_rules(player).is_some()
            || self.economy.players.contains_key(&player)
            || (self.next_entity_id != 0 && self.units().any(|unit| unit.player == player))
        {
            return Err(CivilisationError(player));
        }
        let bytes = postcard::to_allocvec(&rules).map_err(|_| CivilisationError(player))?;
        self.economy
            .civilisations
            .resize_with(self.economy.civilisations.len().max(index + 1), || None);
        self.economy.civilisations[index] = Some(SeatRules {
            rules,
            digest: *blake3::hash(&bytes).as_bytes(),
        });
        Ok(())
    }

    pub fn civilisation_id(&self, player: PlayerId) -> Option<u16> {
        self.civilisation_rules(player).map(CivilisationRules::id)
    }

    pub fn civilisation_rules(&self, player: PlayerId) -> Option<&CivilisationRules> {
        self.economy
            .civilisations
            .get(usize::from(player.0))?
            .as_ref()
            .map(|seat| &seat.rules)
    }

    pub(crate) fn base_unit_stats(&self, player: PlayerId, kind: UnitKind) -> &UnitCombat {
        self.civilisation_rules(player)
            .and_then(|rules| rules.unit(kind))
            .unwrap_or_else(|| crate::unit_combat(kind))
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
        self.civilisation_rules(player)?.building(kind)
    }

    pub(crate) fn building_footprint(&self, player: PlayerId, kind: BuildingKind) -> [i32; 2] {
        self.building_baseline(player, kind).map_or_else(
            || [kind.rules().side, kind.rules().depth],
            |base| base.footprint.map(i32::from),
        )
    }

    pub(crate) fn building_cost(&self, player: PlayerId, kind: BuildingKind) -> Stockpile {
        self.building_baseline(player, kind)
            .map_or(kind.rules().cost, |base| base.cost)
    }

    pub(crate) fn building_age_stats(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        age: Age,
    ) -> (u16, u8) {
        let (hp, los) = kind.age_stats(age);
        let Some(base) = self.building_baseline(player, kind) else {
            return (hp, los);
        };
        let (generic_hp, generic_los) = kind.age_stats(kind.rules().age);
        (
            (i32::from(hp) + i32::from(base.hp) - i32::from(generic_hp)).clamp(1, 60_000) as u16,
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

#[cfg(test)]
mod tests;
