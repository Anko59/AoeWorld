use super::{BoxError, Options};
use aoe_core::TileRect;
use aoe_map::MapPackage;
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub(super) enum Selection {
    River20,
    Ffa50,
    Rectangle(TileRect),
}

impl std::str::FromStr for Selection {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, String> {
        match value {
            "river20" => Ok(Self::River20),
            "ffa50" => Ok(Self::Ffa50),
            _ => {
                let fields = value
                    .split(',')
                    .map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| "expected river20, ffa50 or x,y,width,height")?;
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
    pub river_tiles: usize,
}

impl Cut {
    pub fn resolve(options: &Options) -> Result<Option<Self>, BoxError> {
        let (path, selection) = match (&options.source_package, options.cut) {
            (None, None) => return Ok(None),
            (Some(path), Some(selection)) => (path, selection),
            _ => return Err("give both --source-package and --cut".into()),
        };
        let package: MapPackage = serde_json::from_slice(&std::fs::read(path)?)?;
        let source_map_hash = package.content_hash_hex();
        if path.file_name() != Some(std::ffi::OsStr::new(&format!("{source_map_hash}.json"))) {
            return Err("source package must be named <content hash>.json".into());
        }
        // Middle Danube and the surrounding plains on the 10k world grid.
        let rectangle = match selection {
            Selection::River20 if options.seats == 20 => TileRect::from_xywh(5376, 1280, 320, 288),
            Selection::Ffa50 if options.seats == 50 => TileRect::from_xywh(5312, 1152, 512, 448),
            Selection::Rectangle(rect) => rect,
            _ => return Err("river20 needs 20 seats and ffa50 needs 50 seats".into()),
        };
        let side = i32::try_from(package.estimate.tiles_per_side)?;
        if !rectangle.valid(side, side) {
            return Err(format!("invalid cut {rectangle:?} for {side}x{side} source").into());
        }
        Ok(Some(Self {
            source_map_hash,
            rectangle,
            river_tiles: 0,
        }))
    }
}

/// Count from the actual prepared playfield, including ford tiles.
pub(super) fn rivers(world: &aoe_simulation::GameWorld) -> Result<usize, BoxError> {
    let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
        return Err("missing cut terrain".into());
    };
    let mut count = 0;
    for y in 0..world.config().height_tiles {
        for x in 0..world.config().width_tiles {
            if generator.water_at_with_cancel(aoe_core::TileCoord::new(x, y), &|| false)?
                == Some(aoe_map::WaterKind::River)
            {
                count += 1;
            }
        }
    }
    Ok(count)
}
