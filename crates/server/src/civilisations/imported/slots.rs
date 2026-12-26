//! Stable compact command identities shared by seats in the same ruleset.
use super::*;

#[derive(Default)]
pub(in crate::civilisations) struct Slots {
    pub(super) units: BTreeMap<u16, UnitKind>,
    pub(super) buildings: BTreeMap<u16, BuildingKind>,
    pub(super) object_classes: BTreeMap<u16, BTreeSet<i16>>,
}

impl Slots {
    pub(in crate::civilisations) fn by_era(
        civs: &[Civilisation],
    ) -> Result<BTreeMap<&str, Self>, String> {
        let mut by_era: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for civ in civs {
            by_era.entry(civ.era.as_str()).or_default().push(civ);
        }
        by_era
            .into_iter()
            .map(|(era, civs)| Ok((era, Self::from_civilisations(civs)?)))
            .collect()
    }

    fn from_civilisations<'a>(
        civs: impl IntoIterator<Item = &'a Civilisation>,
    ) -> Result<Self, String> {
        let mut buildings = BTreeSet::new();
        let mut units = BTreeMap::new();
        let mut slots = Self::default();
        for civ in civs {
            for node in civ.tree.iter().filter(|node| node.available) {
                if matches!(node.kind, TreeKind::Unit | TreeKind::Building)
                    && let Some(row) = civ.objects.get(&node.id)
                {
                    slots
                        .object_classes
                        .entry(node.id)
                        .or_default()
                        .insert(row.unit_class);
                }
                match node.kind {
                    TreeKind::Building if imported_building(node) => {
                        buildings.insert(node.id);
                    }
                    // Antiquity's own transport and merchant ships have no transport or
                    // trade service here, so they are not offered as plain units.
                    TreeKind::Unit if imported_unit(node) && !matches!(node.id, 2148 | 2149) => {
                        let row = civ.objects.get(&node.id).ok_or_else(|| {
                            format!("civilisation {} has no native unit {}", civ.id, node.id)
                        })?;
                        let naval = matches!(row.unit_class, 2 | 20..=22)
                            || row
                                .locations
                                .iter()
                                .any(|l| matches!(l.building, 45 | 1189 | 2119 | 2172))
                            || node
                                .building
                                .is_some_and(|id| matches!(id, 45 | 1189 | 2119 | 2172));
                        units
                            .entry(node.id)
                            .and_modify(|at| *at |= naval)
                            .or_insert(naval);
                    }
                    _ => {}
                }
            }
        }

        for (index, id) in buildings.into_iter().enumerate() {
            let slot = BuildingKind::from_imported_slot(index)
                .ok_or_else(|| format!("no imported building slot for DAT building {id}"))?;
            slots.buildings.insert(id, slot);
        }
        let (mut land, mut water) = (0, 0);
        for (id, naval) in units {
            let kind = if naval {
                let kind = UnitKind::from_imported_naval(water);
                water += 1;
                kind
            } else {
                let kind = UnitKind::from_imported_land(land);
                land += 1;
                kind
            }
            .ok_or_else(|| format!("no imported unit slot for DAT unit {id}"))?;
            slots.units.insert(id, kind);
        }
        Ok(slots)
    }

    pub(super) fn building(&self, id: u16) -> Option<BuildingKind> {
        self.buildings.get(&id).copied().or_else(|| {
            bindings::BUILDINGS
                .iter()
                .find_map(|&(b, native)| (native == id).then_some(b))
        })
    }

    pub(super) fn unit(&self, id: u16) -> Option<UnitKind> {
        self.units.get(&id).copied().or_else(|| built_in_unit(id))
    }
}

pub(super) fn imported_unit(node: &CivilisationTreeNode) -> bool {
    built_in_unit(node.id).is_none()
}

pub(super) fn imported_building(node: &CivilisationTreeNode) -> bool {
    // The foundation and finished town centre have one construction order.
    node.id != bindings::TOWN_CENTER_CONSTRUCTION
        && !bindings::BUILDINGS.iter().any(|&(_, id)| id == node.id)
}

fn built_in_unit(id: u16) -> Option<UnitKind> {
    bindings::UNITS
        .iter()
        .find_map(|&(kind, native)| (native == id).then_some(kind))
}
