//! Where each technology sits on its building's command card.
use super::{BrowserTech, Tech};

/// Cells on one page of the card: QWERT, ASDFG, ZXCVB.
const PAGE: u8 = 15;
/// A free cell is looked for on two pages.
const CELLS: u8 = 2 * PAGE;

/// Default places, for technologies the installation gives no button for. A row
/// is one cell and every line that uses it. Cells count across the grid, then on
/// to the second page.
const DEFAULTS: &[(u8, &[Tech])] = {
    use Tech::*;
    &[
        // Q
        (
            0,
            &[
                DoubleBitAxe,
                BowSaw,
                TwoManSaw,
                HorseCollar,
                HeavyPlow,
                CropRotation,
            ],
        ),
        (
            0,
            &[
                GoldMining,
                GoldShaftMining,
                Forging,
                IronCasting,
                BlastFurnace,
            ],
        ),
        (0, &[Masonry, Architecture]),
        // W
        (
            1,
            &[
                StoneMining,
                StoneShaftMining,
                ScaleMailArmor,
                ChainMailArmor,
            ],
        ),
        (1, &[PlateMailArmor, Caravan, Redemption, TreadmillCrane]),
        // E
        (
            2,
            &[ScaleBardingArmor, ChainBardingArmor, PlateBardingArmor],
        ),
        (2, &[Coinage, Banking, Atonement, HeatedShot]),
        // R, T
        (3, &[Guilds, Fervor, Ballistics]),
        (4, &[Chemistry, Devotion]),
        // A
        (
            5,
            &[Loom, ManAtArms, LongSwordsman, TwoHandedSwordsman, Champion],
        ),
        (
            5,
            &[
                Crossbowman,
                Arbalester,
                LightCavalry,
                Hussar,
                CappedRam,
                SiegeRam,
            ],
        ),
        (
            5,
            &[Fletching, BodkinArrow, Bracer, Sanctity, SiegeEngineers],
        ),
        (5, &[DemolitionShip, HeavyDemolitionShip]),
        // S
        (
            6,
            &[
                Wheelbarrow,
                HandCart,
                Pikeman,
                Halberdier,
                EliteSkirmisher,
                Cavalier,
            ],
        ),
        (
            6,
            &[
                Paladin,
                Onager,
                SiegeOnager,
                PaddedArcherArmor,
                LeatherArcherArmor,
            ],
        ),
        (6, &[RingArcherArmor, Faith, MurderHoles]),
        // D
        (
            7,
            &[TownWatch, TownPatrol, HeavyCavalryArcher, HeavyCamelRider],
        ),
        (7, &[HeavyScorpion, Illumination, FortifiedWall]),
        // F, G
        (
            8,
            &[
                Conscription,
                BlockPrinting,
                GuardTower,
                Keep,
                WarGalley,
                HeavyWarships,
            ],
        ),
        (9, &[Arrowslits]),
        // Z
        (
            10,
            &[FeudalAge, CastleAge, ImperialAge, ThumbRing, Bloodlines],
        ),
        (10, &[Hoardings, Heresy, FishingLines, Gillnets]),
        // X, C, V
        (11, &[Squires, Husbandry, Sappers, Theocracy]),
        (12, &[Arson, ParthianTactics, HerbalMedicine]),
        (13, &[Gambesons, Spies, EliteCannonGalleon]),
        // Second page: the University's maritime research.
        (15, &[Careening, DryDock]),
        (16, &[ClinkerConstruction, CarvelHull]),
        (17, &[Siphons, Incendiaries]),
        (18, &[Shipwright]),
    ]
};

fn default_cell(tech: u8) -> Option<u8> {
    DEFAULTS
        .iter()
        .find(|(_, line)| line.iter().any(|&member| member as u8 == tech))
        .map(|&(cell, _)| cell)
}

/// For every code, the technologies always researched by the time it can be
/// offered. A pair related this way is never on the card together.
fn predecessors(techs: &[BrowserTech]) -> [u128; Tech::CODE_COUNT] {
    let ages = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge];
    let mut before = [0_u128; Tech::CODE_COUNT];
    for row in techs {
        let mut direct = row.counted_prerequisites.map_or_else(
            || row.requires_tech.map_or(0, |tech| 1_u128 << tech),
            |counted| {
                // Only a gate that needs all of its technologies names any.
                if u32::from(counted.required) == counted.technologies.count_ones() {
                    counted.technologies
                } else {
                    0
                }
            },
        );
        for &age in ages.iter().take(usize::from(row.age)) {
            direct |= age.bit();
        }
        before[usize::from(row.tech)] = direct & !(1_u128 << row.tech);
    }
    loop {
        let mut changed = false;
        for code in 0..before.len() {
            let all = (0..before.len())
                .filter(|&other| before[code] & (1_u128 << other) != 0)
                .fold(before[code], |all, other| all | before[other]);
            changed |= all != before[code];
            before[code] = all;
        }
        if !changed {
            return before;
        }
    }
}

/// Whether one of the two is always done before the other can be offered.
fn related(before: &[u128; Tech::CODE_COUNT], a: u8, b: u8) -> bool {
    before[usize::from(a)] & (1_u128 << b) != 0 || before[usize::from(b)] & (1_u128 << a) != 0
}

/// Whether two rows replace each other in one line, so they may share a cell.
pub fn research_shares_line(techs: &[BrowserTech], a: u8, b: u8) -> bool {
    related(&predecessors(techs), a, b)
}

/// The card cell of every technology code. `button` is the installation's DE
/// button for it (1 to 15, row by row), or anything else when it has none.
/// Two available technologies that can be offered together never share a site
/// and a cell, unless a site has more of them than two pages hold.
pub fn research_cells(techs: &[BrowserTech], button: impl Fn(u8) -> u8) -> [u8; Tech::CODE_COUNT] {
    let before = predecessors(techs);
    let mut cells = [0_u8; Tech::CODE_COUNT];
    let mut taken: Vec<(u8, u8, u8)> = Vec::new();
    let wanted = |row: &BrowserTech| {
        let button = button(row.tech);
        (1..=PAGE)
            .contains(&button)
            .then(|| button - 1)
            .or_else(|| default_cell(row.tech))
    };
    // Rows with a place of their own choose first; the rest fill the gaps.
    for placed in [true, false] {
        for row in techs {
            let preferred = wanted(row);
            if preferred.is_some() != placed {
                continue;
            }
            let free = |cell: u8| {
                taken.iter().all(|&(site, at, other)| {
                    site != row.building || at != cell || related(&before, row.tech, other)
                })
            };
            let cell = preferred
                .filter(|&cell| free(cell))
                .or_else(|| default_cell(row.tech).filter(|&cell| free(cell)))
                // The last cell of a page is the card's own Back or Delete.
                .or_else(|| (0..CELLS).find(|&cell| cell % PAGE != PAGE - 1 && free(cell)))
                .or(preferred)
                .unwrap_or(0);
            cells[usize::from(row.tech)] = cell;
            if row.available {
                taken.push((row.building, cell, row.tech));
            }
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BrowserContent;

    fn built_in() -> BrowserContent {
        BrowserContent::decode(&crate::browser_content()).unwrap()
    }

    #[test]
    fn every_built_in_technology_has_its_own_place() {
        let content = built_in();
        let cells = research_cells(&content.techs, |_| 0);
        for row in &content.techs {
            assert_eq!(Some(cells[usize::from(row.tech)]), default_cell(row.tech));
            for other in &content.techs {
                if other.tech != row.tech
                    && other.building == row.building
                    && cells[usize::from(other.tech)] == cells[usize::from(row.tech)]
                {
                    assert!(
                        research_shares_line(&content.techs, row.tech, other.tech),
                        "{} and {} share a cell",
                        row.tech,
                        other.tech
                    );
                }
            }
        }
    }

    #[test]
    fn a_button_two_unrelated_technologies_share_holds_only_one() {
        let content = built_in();
        let cells = research_cells(&content.techs, |_| 1);
        let at = |tech: Tech| cells[tech as usize];
        assert_eq!(at(Tech::Loom), 0);
        assert_ne!(at(Tech::Loom), at(Tech::TownWatch));
        // Lines still replace each other in place.
        assert_eq!(at(Tech::DoubleBitAxe), at(Tech::BowSaw));
    }
}
