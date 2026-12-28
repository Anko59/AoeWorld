use super::{BoxError, Options};
use aoe_core::TileRect;
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub(super) enum Selection {
    River20,
    Ffa50,
    World,
    Rectangle(TileRect),
}

impl std::str::FromStr for Selection {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "river20" => Ok(Self::River20),
            "ffa50" => Ok(Self::Ffa50),
            "world" => Ok(Self::World),
            _ => {
                let fields = value
                    .split(',')
                    .map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| "expected world, river20, ffa50 or x,y,width,height")?;
                let [x, y, w, h] = fields[..] else {
                    return Err("expected x,y,width,height".into());
                };
                Ok(Self::Rectangle(TileRect::from_xywh(x, y, w, h)))
            }
        }
    }
}

#[derive(Serialize)]
pub(super) struct Cut {
    pub source_map_hash: String,
    pub rectangle: TileRect,
    /// On a whole world only, all counts are samples at this stride in each axis.
    pub stride: usize,
    pub ocean_tiles: usize,
    pub river_tiles: usize,
    /// Tiles at each height level a fight uses (higher ground hits harder).
    pub relief: std::collections::BTreeMap<i16, usize>,
}

impl Cut {
    pub fn resolve(options: &Options) -> Result<Option<Self>, BoxError> {
        let (path, selection) = match (&options.source_package, options.cut) {
            (None, None) => return Ok(None),
            (Some(path), Some(selection)) => (path, selection),
            _ => return Err("give both --source-package and --cut".into()),
        };
        let package = aoe_server::read_package(path)?;
        let source_map_hash = package.content_hash_hex();
        if path.file_name() != Some(std::ffi::OsStr::new(&format!("{source_map_hash}.json"))) {
            return Err("source package must be named <content hash>.json".into());
        }
        // Packages from before the current province format carry none: bake it once, beside the pages.
        let directory = path.parent().unwrap_or(std::path::Path::new("."));
        if !directory
            .join(aoe_map::ProvinceAtlas::file_name(&source_map_hash))
            .exists()
        {
            aoe_server::bake_package_provinces(directory, &package)?;
        }
        // Middle Danube and the surrounding plains on the 10k world grid.
        let side = i32::try_from(package.estimate.tiles_per_side)?;
        let rectangle = match selection {
            Selection::World => TileRect::from_xywh(0, 0, side, side),
            Selection::River20 if options.seats == 20 => TileRect::from_xywh(5376, 1280, 320, 288),
            Selection::Ffa50 if options.seats == 50 => TileRect::from_xywh(5312, 1152, 512, 448),
            Selection::Rectangle(rect) => rect,
            _ => return Err("river20 needs 20 seats and ffa50 needs 50 seats".into()),
        };
        if !rectangle.valid(side, side) {
            return Err(format!("invalid cut {rectangle:?} for {side}x{side} source").into());
        }
        Ok(Some(Self {
            source_map_hash,
            rectangle,
            stride: 1,
            ocean_tiles: 0,
            river_tiles: 0,
            relief: Default::default(),
        }))
    }

    /// Measure the actual battlefield before starting any seat processes.
    pub async fn measure(
        &mut self,
        game: &aoe_server::HeadlessMatch,
        whole: bool,
    ) -> Result<(), BoxError> {
        if whole {
            self.stride = (self.rectangle.width() as usize).div_ceil(128);
        }
        game.gameplay()
            .inspect_scale_world(|world| self.ground(world))
            .await?;
        if whole {
            let tiles = self.relief.values().sum::<usize>();
            let flat = self.relief.values().copied().max().unwrap_or_default();
            if self.ocean_tiles == 0 || tiles == 0 || (tiles - flat) * 10 < tiles {
                return Err("world needs open sea and at least 10% relief".into());
            }
        }
        Ok(())
    }

    fn ground(&mut self, world: &aoe_simulation::GameWorld) -> Result<(), BoxError> {
        let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
            return Err("missing cut terrain".into());
        };
        for y in (0..world.config().height_tiles).step_by(self.stride) {
            for x in (0..world.config().width_tiles).step_by(self.stride) {
                let tile = aoe_core::TileCoord::new(x, y);
                match generator.water_at_with_cancel(tile, &|| false)? {
                    Some(aoe_map::WaterKind::River) => self.river_tiles += 1,
                    Some(aoe_map::WaterKind::Ocean) => self.ocean_tiles += 1,
                    _ => {}
                }
                if let Some(cell) = generator.walk_at_with_cancel(tile, &|| false)? {
                    *self.relief.entry(cell.game_height_level).or_default() += 1;
                }
            }
        }
        Ok(())
    }
}
