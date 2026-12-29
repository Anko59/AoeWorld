//! Draw terrain and troop kinds from the same public stage. Both seats use the same roster prefix.
use super::{BoxError, Kind, games, passage, play};
use crate::game_score::staging::place::{Mix, fill, shuffled};
use aoe_core::{Seed, TileCoord, TileRect};
use aoe_map::MapChunkGenerator;
use aoe_simulation::{GameWorld, Terrain, UnitKind};
use std::path::Path;

pub(super) const CENTRE: TileCoord = TileCoord::new(24, 12);
pub(super) const ENDS: [TileCoord; 2] = [TileCoord::new(8, 12), TileCoord::new(40, 12)];
const FLANK: TileCoord = TileCoord::new(24, 4);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Field {
    pub rect: TileRect,
    pub gap: u8,
    pub roster: Vec<UnitKind>,
}

pub(super) fn load() -> Result<(games::Stage, GameWorld), BoxError> {
    let stage = games::list(Path::new(".cache/benchmark/stages/middle.json"))?;
    if !stage.public {
        return Err("only a public AI game can supply a contest".into());
    }
    let world = play::bare(
        Path::new(".cache/benchmark/map"),
        &stage.start.map_hash,
        stage.cut,
    )?;
    Ok((stage, world))
}

pub(super) fn source(world: &GameWorld) -> Result<&MapChunkGenerator, BoxError> {
    match world.terrain() {
        Terrain::Map { generator, .. } => Ok(generator),
        _ => Err("missing real ground".into()),
    }
}

pub(super) fn price(kind: UnitKind) -> Option<u32> {
    if kind == UnitKind::General {
        return Some(1600);
    }
    let combat = aoe_simulation::civilisation::Catalogue(None)
        .unit(kind)?
        .combat;
    if combat.attack == 0 {
        return None;
    }
    let cost = combat.training?.cost;
    Some(cost.food + cost.wood + cost.stone + cost.gold).filter(|v| *v > 0)
}

pub(super) fn places(world: &GameWorld, anchor: TileCoord, n: usize) -> Vec<TileCoord> {
    fill(
        &|(x, y)| world.tile_passable(TileCoord::new(x, y)),
        (anchor.x, anchor.y),
        n,
        4,
    )
    .into_iter()
    .map(|(x, y)| TileCoord::new(x, y))
    .collect()
}

pub(super) fn anchor(kind: Kind, side: usize) -> TileCoord {
    if kind == Kind::Ambush && side == 1 {
        FLANK
    } else {
        ENDS[side]
    }
}

fn inspect(world: &GameWorld) -> Option<u8> {
    let bounds = TileRect::new(TileCoord::new(0, 0), TileCoord::new(48, 24));
    let clear = |tile| world.static_clearance(UnitKind::ManAtArms, tile);
    if ENDS
        .into_iter()
        .chain([CENTRE, FLANK])
        .any(|t| clear(t) < 3 || places(world, t, 13).len() != 13)
    {
        return None;
    }
    let area = fill(
        &|(x, y)| {
            let t = TileCoord::new(x, y);
            bounds.contains(t) && world.tile_passable(t)
        },
        (24, 12),
        48 * 24,
        24,
    );
    if !ENDS
        .into_iter()
        .chain([FLANK])
        .all(|t| area.contains(&(t.x, t.y)))
    {
        return None;
    }
    passage::narrowest(bounds, ENDS[0], ENDS[1], clear)
}

pub(super) fn draw(
    stage: &games::Stage,
    world: &GameWorld,
    count: usize,
) -> Result<[Vec<Field>; 2], BoxError> {
    let troops: Vec<_> = stage
        .start
        .list
        .units
        .iter()
        .filter(|u| {
            matches!(u.kind.class(None).soldier_role(), Some(0..=2 | 4))
                && !u.kind.is_naval()
                && price(u.kind).is_some()
        })
        .collect();
    if troops.is_empty() {
        return Err("no priced field soldiers in this stage".into());
    }
    let mut random = Mix::new(stage.minute);
    let mut sets = [Vec::<Field>::new(), Vec::new()];
    let side = world.config().width_tiles;
    let generator = source(world)?;
    for attempt in 0..30000 {
        let unit = troops[random.draw() as usize % troops.len()];
        let at = unit.position.tile_floor();
        let mut around = |x: i32| x + (random.draw() % 257) as i32 - 128;
        let (x, y) = (around(at.x), around(at.y));
        if x < 24 || y < 12 || x + 24 > side || y + 12 > side {
            continue;
        }
        let rect = TileRect::new(
            TileCoord::new(x - 24, y - 12),
            TileCoord::new(x + 24, y + 12),
        );
        if sets.iter().flatten().any(|f| {
            (f.rect.min.x - rect.min.x).abs() < 48 && (f.rect.min.y - rect.min.y).abs() < 24
        }) {
            continue;
        }
        let trial = GameWorld::from_generator_cut(generator, rect, Seed(attempt))?;
        let Some(gap) = inspect(&trial) else { continue };
        if (6..10).contains(&gap) {
            continue;
        }
        let set = &mut sets[usize::from(gap <= 5)];
        if set.len() == count {
            continue;
        }
        let order = shuffled(troops.len(), random.draw());
        let roster = order
            .iter()
            .cycle()
            .take(12)
            .map(|&i| troops[i].kind)
            .collect();
        set.push(Field { rect, gap, roster });
        if sets.iter().all(|s| s.len() == count) {
            return Ok(sets);
        }
    }
    Err(format!(
        "found only {} open fields and {} passages",
        sets[0].len(),
        sets[1].len()
    )
    .into())
}
