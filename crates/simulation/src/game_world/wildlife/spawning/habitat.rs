//! Broad geographic ranges, refined by the potential vegetation, relief
//! and shore at the actual herd site. No geography queries in the tick loop.
use super::AnimalKind::{self as Species, *};
use aoe_core::TileCoord;
use aoe_map::{Biome, MapChunkGenerator, WaterKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::game_world::wildlife) enum Region {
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
    /// Islands which never had big cats, wolves or large grazers.
    Isle,
    Iceland,
    Japan,
}

#[derive(Clone, Copy)]
pub(in crate::game_world::wildlife) struct Habitat {
    pub region: Region,
    pub biome: Biome,
    pub high: bool,
    pub coast: bool,
    pub wet: bool,
    pub south: bool,
    /// The Lesser Sundas, the only home of the Komodo dragon.
    pub komodo: bool,
}

/// Places whose animals differ from the mainland box around them.
fn island(north: i32, east: i32) -> Option<Region> {
    let within = |n: std::ops::RangeInclusive<i32>, e: std::ops::RangeInclusive<i32>| {
        n.contains(&north) && e.contains(&east)
    };
    if within(63..=66, -25..=-14) {
        Some(Region::Iceland)
    } else if within(31..=34, 129..=129) // western Kyushu
        || within(30..=40, 130..=145)
        || within(41..=45, 139..=145)
    {
        Some(Region::Japan)
    } else if within(18..=22, -161..=-155) // Hawaii
        || within(-48..=-35, 166..=178) // New Zealand
        || within(17..=23, -85..=-66) // Greater Antilles
        || within(12..=17, -63..=-60) // Lesser Antilles
        || within(-26..=-12, 43..=50) // Madagascar
        || within(-10..=-1, 131..=150) // New Guinea
        || within(-23..=-19, 163..=168) // New Caledonia
        || within(-21..=-12, 176..=180) // Fiji
        || within(-23..=-10, -180..=-140)
    // Tonga, Samoa, Tahiti
    {
        Some(Region::Isle)
    } else {
        None
    }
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
        let region = if let Some(island) = island(north, east) {
            island
        } else if north >= 66 || (north > 50 && matches!(biome, Tundra | Polar)) {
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
        } else if (112..=154).contains(&east)
            && (-44..=-10).contains(&north)
            // Sumba and Timor belong to the islands, not to Australia.
            && !((116..=126).contains(&east) && north >= -11)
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
            komodo: (-11..=-9).contains(&north) && (116..=126).contains(&east),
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
            // Birds: the rhea stands in for moa, nene and cassowary.
            Isle => Rhea,
            Iceland if self.coast => Seal,
            _ => Deer,
        }
    }

    pub fn quarry(self) -> Species {
        match self.region {
            Region::Arctic | Region::Iceland if self.coast => Walrus,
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
            Arctic | NorthernForest | Iceland => pick([Sheep, Goose], roll),
            Isle => pick([Goat, Sheep], roll),
            Japan => pick([Sheep, Pig, Goose, Goat], roll),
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
            Islands if self.komodo => pick([KomodoDragon, Snake], roll),
            // Every start keeps one small threat.
            Islands | Isle | Iceland => Snake,
            NorthernForest => pick([Lynx, Wolf], roll),
            Temperate | Mediterranean | Japan => Wolf,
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
