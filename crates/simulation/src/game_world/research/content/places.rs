//! Resolve positions once, before either production menu reads the seat.
//! A row is keyed by producer and line. The final control (B) is reserved.
use super::BrowserContent;
use crate::{BuildingKind, UnitKind};

const PAGE: u8 = 15;
const UNITS: [u8; UnitKind::ALL.len()] = aoe_core::unit_roster!(unit_cells);
const SITES: [u8; BuildingKind::ALL.len()] = aoe_core::unit_roster!(building_cells);

impl BrowserContent {
    pub fn train_place(&self, site: BuildingKind, kind: UnitKind) -> Option<u8> {
        self.unit(kind)?
            .buttons
            .iter()
            .find(|r| r.0 == site)
            .map(|r| r.1)
    }

    pub fn build_place(&self, kind: BuildingKind) -> Option<u8> {
        let building = self.building(kind)?;
        building.buildable.then_some(building.button)
    }

    pub(super) fn set_places(&mut self) {
        let mut assigned = Vec::new();
        for (index, unit) in self.units.iter_mut().enumerate() {
            for location in &unit.sites {
                let site = location.building;
                let wanted = unit.buttons.iter().find(|r| r.0 == site).map_or(0, |r| r.1);
                assigned.push((site, unit.line, index, wanted));
            }
            unit.buttons.clear();
        }
        let mut places = Vec::new();
        // Lines with a position of their own choose before those filling gaps.
        for has_position in [true, false] {
            for &(site, line, index, button) in &assigned {
                let default = UNITS.get(line as usize).copied().unwrap_or(0);
                let preferred = [button, default]
                    .into_iter()
                    .find(|n| (1..PAGE).contains(n));
                if has_position != preferred.is_some() {
                    continue;
                }
                let free = |cell| !places.iter().any(|&(s, _, at)| s == site && at == cell);
                let place = places
                    .iter()
                    .find(|&&(s, root, _)| s == site && root == line)
                    .map(|&(_, _, at)| at)
                    .or_else(|| preferred.map(|n| n - 1).filter(|&cell| free(cell)))
                    .or_else(|| (0..u8::MAX).find(|&cell| cell % PAGE != PAGE - 1 && free(cell)))
                    .unwrap_or(0);
                places.push((site, line, place));
                self.units[index].buttons.push((site, place));
            }
        }
        let mut occupied = Vec::new();
        for building in self.buildings.iter_mut().filter(|b| b.buildable) {
            let code = usize::from(building.kind);
            let default = SITES.get(code).copied().unwrap_or(0);
            let military = if default == 0 {
                building.attack.is_some()
            } else {
                default > PAGE
            };
            let page = u8::from(military);
            let preferred = [building.button, default]
                .into_iter()
                .filter(|&cell| cell > 0 && cell <= PAGE * 2)
                .map(|cell| (cell - 1) % PAGE + page * PAGE);
            let free = |cell: &u8| *cell % PAGE < 13 && !occupied.contains(cell);
            let place = preferred
                .chain((0..u8::MAX).filter(|n| n / PAGE % 2 == page))
                .find(free)
                .unwrap_or(page * PAGE);
            occupied.push(place);
            building.button = place;
        }
    }
}
