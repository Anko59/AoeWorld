//! Broad geographic ranges, refined by the potential vegetation, relief
//! and shore at the actual herd site. No geography queries in the tick loop.
use super::AnimalKind::{self as Species, *};
use aoe_core::TileCoord;
use aoe_map::{Biome, MapChunkGenerator, WaterKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Region {
    Arctic,
    NorthAmerica,
    Neotropics,
    Andes,
    Africa,
    DryBelt,
    CentralAsia,
    Monsoon,
    Islands,
    Australia,
    NorthernForest,
    Mediterranean,
    Temperate,
}

#[derive(Clone, Copy)]
pub(super) struct Habitat {
    pub region: Region,
    pub biome: Biome,
    pub high: bool,
    pub coast: bool,
    pub wet: bool,
    pub south: bool,
}

impl Habitat {
    pub fn at(generator: &MapChunkGenerator, tile: TileCoord) -> Option<Self> {
        let (lat, lon) = generator.coordinates_e7(tile)?;
        let land = generator.tile_at(tile)?;
        let mut habitat = Self::inland(lat, lon, land.biome, land.geographic_height_centimeters);
        // A short shoreline survey on the same terrain used for placement.
        for (x, y) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            for reach in [1, 4, 8] {
                let t = TileCoord::new(tile.x + reach * x, tile.y + reach * y);
                match generator.tile_at(t).map(|p| p.water) {
                    Some(WaterKind::Ocean | WaterKind::Shallow) => {
                        habitat.wet = true;
                        habitat.coast = true;
                        return Some(habitat);
                    }
                    Some(WaterKind::River | WaterKind::Lake) => habitat.wet = true,
                    _ => {}
                }
            }
        }
        Some(habitat)
    }

    pub fn inland(lat: i32, lon: i32, biome: Biome, height_cm: i32) -> Self {
        use Biome::*;
        let north = lat.div_euclid(10_000_000);
        let east = lon.div_euclid(10_000_000);
        let high = height_cm >= 180_000 || biome == Alpine;
        let dry = matches!(biome, Desert | Steppe);
        let region = if north >= 66 || (north > 50 && matches!(biome, Tundra | Polar)) {
            Region::Arctic
        } else if (-170..-32).contains(&east) {
            if north < 12 && (high || north < -23) {
                Region::Andes
            } else if north < 24 || (north < 31 && matches!(biome, Tropical | Savanna)) {
                Region::Neotropics
            } else {
                Region::NorthAmerica
            }
        } else if (-20..52).contains(&east) && north < 35 && (north < 15 || east < 35) {
            if north >= 15 && dry {
                Region::DryBelt
            } else {
                Region::Africa
            }
        } else if (36..75).contains(&east) && (12..39).contains(&north) && (dry || east < 60) {
            Region::DryBelt
        } else if (112..=154).contains(&east) && (-44..=-10).contains(&north)
            // New Zealand: no wolves or big cats ever lived there.
            || (166..=179).contains(&east) && (-48..=-34).contains(&north)
        {
            Region::Australia
        } else if east >= 55 && north >= 20 && (high || (north >= 35 && dry)) {
            Region::CentralAsia
        } else if (95..=180).contains(&east) && (-12..12).contains(&north) {
            Region::Islands
        } else if east >= 60 && (-12..36).contains(&north) {
            Region::Monsoon
        } else if north >= 56 || biome == Boreal {
            Region::NorthernForest
        } else if north < 45 && east < 50 && (dry || biome == Woodland || high) {
            Region::Mediterranean
        } else {
            Region::Temperate
        };
        Self {
            region,
            biome,
            high,
            coast: false,
            wet: false,
            south: north < 0,
        }
    }

    /// The ordinary 140-food herd, 340-food quarry and 100-food flocks.
    /// More or less valuable animals enter only through balanced groups.
    pub fn game(self, roll: u64) -> Species {
        use Region::*;
        match self.region {
            Arctic if self.coast => Seal,
            // Zebra and ostrich are open-land animals, so no rainforest.
            Africa if matches!(self.biome, Biome::Desert | Biome::Tropical) => Gazelle,
            Africa => pick([Zebra, Ostrich, Gazelle], roll),
            DryBelt if self.high => Ibex,
            DryBelt => pick([Gazelle, Ostrich, Ibex], roll),
            CentralAsia => pick([Argali, Ibex], roll),
            Andes if self.coast && self.south => Seal,
            Andes => {
                if self.high {
                    Guanaco
                } else {
                    pick([Guanaco, Rhea], roll)
                }
            }
            Neotropics if self.south && self.biome == Biome::Savanna => Rhea,
            Mediterranean => pick([Ibex, Mouflon], roll),
            // The art has no emu. The rhea stands in on open ground.
            Australia if !matches!(self.biome, Biome::Tropical | Biome::Temperate) => Rhea,
            Temperate if self.high => Ibex,
            _ => Deer,
        }
    }

    pub fn quarry(self) -> Species {
        match self.region {
            Region::Arctic if self.coast => Walrus,
            Region::Neotropics => Tapir,
            _ => Boar,
        }
    }

    pub fn livestock(self, roll: u64) -> Species {
        use Region::*;
        match self.region {
            Andes => pick([LlamaA, LlamaB], roll),
            Neotropics if self.south && self.wet => Capybara,
            NorthAmerica | Neotropics => pick([Turkey, Pig], roll),
            Australia | Africa | DryBelt | CentralAsia | Mediterranean => pick([Goat, Sheep], roll),
            Monsoon | Islands => pick([Goose, Pig, Goat], roll),
            Temperate if self.high => Goat,
            Temperate => pick([Sheep, Pig, Goose, Goat], roll),
            Arctic | NorthernForest => pick([Sheep, Goose], roll),
        }
    }

    pub fn predator(self, roll: u64) -> Species {
        use Region::*;
        match self.region {
            Arctic => ArcticWolf,
            NorthAmerica if self.biome == Biome::Desert => Snake,
            NorthAmerica => pick([BlackBear, Wolf, Lynx], roll),
            Neotropics if self.wet => pick([Jaguar, Snake], roll),
            Neotropics | Andes => Jaguar,
            Africa if self.wet => Crocodile,
            Africa if self.biome == Biome::Tropical => BlackPanther,
            Africa => Lion,
            DryBelt => ArabianWolf,
            CentralAsia if self.high => SnowLeopard,
            CentralAsia => Wolf,
            Monsoon if self.wet => pick([Crocodile, Tiger], roll),
            Monsoon => pick([Tiger, BlackPanther, Snake], roll),
            Australia if self.wet && self.biome == Biome::Tropical => Crocodile,
            Australia => Snake,
            Islands => pick([KomodoDragon, Snake], roll),
            NorthernForest => pick([Lynx, Wolf], roll),
            Temperate | Mediterranean => Wolf,
        }
    }

    pub fn small_game(self, roll: u64) -> Species {
        use Region::*;
        match self.region {
            Arctic => ArcticHare,
            Africa | Monsoon | Islands => pick([WildChickenA, WildChickenB, WildChickenC], roll),
            Temperate | NorthernForest | CentralAsia => pick([HareA, HareB, Pheasant], roll),
            _ => pick([HareA, HareB], roll),
        }
    }

    pub fn cattle(self, roll: u64) -> Species {
        match self.region {
            Region::Monsoon | Region::Islands => WaterBuffalo,
            _ => pick([CowA, CowB, CowC, CowD], roll),
        }
    }

    pub fn ambient(self, roll: u64) -> Option<Species> {
        use Region::*;
        Some(match self.region {
            Andes if self.coast && self.south => Penguin,
            Andes => WildAlpaca,
            CentralAsia if self.biome == Biome::Desert => WildBactrianCamel,
            Australia if self.biome == Biome::Desert => WildCamel,
            DryBelt => WildCamel,
            Monsoon | Neotropics | Islands if self.biome == Biome::Tropical => Monkey,
            Australia | CentralAsia | Temperate | NorthAmerica if self.biome == Biome::Steppe => {
                pick(
                    [WildHorseA, WildHorseB, WildHorseC, WildHorseD, WildHorseE],
                    roll,
                )
            }
            _ => return None,
        })
    }
}

pub(super) fn pick<const N: usize>(choices: [Species; N], roll: u64) -> Species {
    choices[(roll % N as u64) as usize]
}
