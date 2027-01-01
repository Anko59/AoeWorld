//! Stable compact command identities shared by seats in the same ruleset.
use super::*;

#[derive(Default)]
pub struct Slots {
    pub(super) units: BTreeMap<u16, UnitKind>,
    pub(super) buildings: BTreeMap<u16, BuildingKind>,
    pub(super) object_classes: BTreeMap<u16, BTreeSet<i16>>,
}

impl Slots {
    pub fn by_era(civs: &[Civilisation]) -> Result<BTreeMap<&str, Self>, String> {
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
                    TreeKind::Unit if imported_unit(node) => {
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

    pub(crate) fn building(&self, id: u16) -> Option<BuildingKind> {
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
        .chain(&bindings::UNIT_ALTERNATES)
        .find_map(|&(kind, native)| (native == id).then_some(kind))
}

impl CivilisationTreeNode {
    pub(super) fn research_ids(&self) -> impl Iterator<Item = u16> {
        self.trigger_tech
            .into_iter()
            .chain((self.kind == TreeKind::Tech).then_some(self.id))
    }
}

/// A selectable prerequisite can be absent from the drawing of the tree.
/// An explicit disabled entry still takes precedence over a global DAT row.
pub(super) fn prerequisite_cards(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
) -> Vec<CivilisationTreeNode> {
    let mut known: BTreeSet<_> = civ
        .tree
        .iter()
        .flat_map(|node| node.research_ids())
        .collect();
    let mut pending: Vec<_> = active.iter().flat_map(|node| node.research_ids()).collect();
    let mut cards = Vec::new();
    while let Some(key) = pending.pop() {
        let Some(row) = civ.research.get(&key) else {
            continue;
        };
        for &id in &row.prerequisites {
            if !known.insert(id) {
                continue;
            }
            let Some(research) = civ.research.get(&id) else {
                continue;
            };
            if !research
                .locations
                .iter()
                .filter(|loc| loc.can_research())
                .filter_map(|loc| u16::try_from(loc.building).ok())
                .any(|site| {
                    slots.building(site).is_some()
                        && active
                            .iter()
                            .any(|n| n.kind == TreeKind::Building && n.id == site)
                })
            {
                continue;
            }
            cards.push(CivilisationTreeNode {
                id,
                name: format!("Research {id}"),
                kind: TreeKind::Tech,
                available: true,
                age: None,
                building: None,
                link: None,
                link_kind: None,
                trigger_tech: None,
                node_type: None,
            });
            pending.push(id);
        }
    }
    cards
}
