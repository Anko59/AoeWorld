use super::*;
use aoe_core::Seed;
use aoe_map::{
    CHUNK_TILES, ChunkRun, CrossingKind, Province, ProvinceAtlas, ProvinceCrossing,
    ProvinceNeighbor,
};

impl GameWorld {
    /// A small march starts paused with a damaged tower and nearby villagers.
    pub fn province_works_demo(seed: Seed) -> Result<(Self, EntityId), EconomyError> {
        let (mut world, primary) = Self::vassal_defense_demo(seed)?;
        world.install_provinces(border_atlas(world.config.width_tiles));
        for _ in 0..2 {
            world.advance();
        }
        let holder = world
            .economy
            .vassals
            .domains
            .keys()
            .next()
            .copied()
            .ok_or(EconomyError::UnknownEntity)?;
        let player = PlayerId(0);
        world.issue_vassal_settings(player, holder, VassalSettings::new(50, 50, 0))?;
        let kind = BuildingKind::WatchTower;
        let [width, height] = world.building_footprint(player, kind);
        let tower = world.insert_building(
            player,
            kind,
            TileRect::from_xywh(89, 100, width, height),
            true,
        )?;
        let state = world
            .building_mut(tower)
            .ok_or(EconomyError::UnknownEntity)?;
        state.hp = state.max_hp / 3;
        world.note_works_damage(tower);
        Ok((world, primary))
    }
}

fn border_atlas(side: i32) -> ProvinceAtlas {
    let columns = side / CHUNK_TILES;
    let area = (CHUNK_TILES * CHUNK_TILES) as u16;
    let provinces = [1_u64, 2]
        .into_iter()
        .map(|id| {
            let west = id == 1;
            let runs: Vec<_> = (0..columns)
                .flat_map(|y| (0..columns).map(move |x| (x, y)))
                .filter(|&(x, _)| (x < 3) == west)
                .map(|(x, y)| ChunkRun {
                    chunk: (y * columns + x) as u32,
                    start: 0,
                    len: area,
                })
                .collect();
            let (seat, from, to) = if west { (92, 95, 96) } else { (110, 96, 95) };
            let seat = TileCoord::new(seat, 92);
            Province {
                id,
                area: runs.len() as u32 * u32::from(area),
                centre: seat,
                seat,
                harbour: None,
                terrain: Default::default(),
                resources: Default::default(),
                runs,
                neighbors: vec![ProvinceNeighbor {
                    id: 3 - id,
                    crossing: Some(ProvinceCrossing {
                        from: TileCoord::new(from, 113),
                        to: TileCoord::new(to, 113),
                        kind: CrossingKind::Pass,
                        walking_seconds: 1,
                    }),
                }],
            }
        })
        .collect();
    ProvinceAtlas { side, provinces }
}
