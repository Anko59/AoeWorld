use super::*;
use crate::game_world::terrain_fixtures::{Fixture, build};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shape {
    River,
    Forest,
    Pass,
    /// A wall one tile thick across the route with a three-tile gate.
    Gate1,
    /// The same wall four tiles deep, off the six-tile sample grid.
    Gate4,
    /// Open country dotted with clumps of trees.
    Woods,
    /// The river again, with the goal on the near bank 150 tiles south of the
    /// start: a lateral slot 20 tiles wide of the goal lies across the water.
    Bank,
}

impl Shape {
    pub fn fixture(self) -> &'static str {
        match self {
            Self::River | Self::Bank => "army-river",
            Self::Forest => "army-forest",
            Self::Pass => "army-pass",
            Self::Woods => "army-woods",
            Self::Gate1 => "army-gate-1",
            Self::Gate4 => "army-gate-4",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub shape: Shape,
    pub kind: UnitKind,
    pub count: usize,
    pub captain: bool,
}

/// The owner's late army: four infantry, three heavy and two light cavalry,
/// one ram. `UnitKind::Captain` as a cell's kind stands for this mix.
const MIX: [UnitKind; 10] = [
    UnitKind::Champion,
    UnitKind::Paladin,
    UnitKind::Hussar,
    UnitKind::Champion,
    UnitKind::Paladin,
    UnitKind::SiegeRam,
    UnitKind::Champion,
    UnitKind::Paladin,
    UnitKind::Hussar,
    UnitKind::Champion,
];

/// Soldiers one Captain can lead, by what companies allow for this arm.
pub(super) fn per_captain(kind: UnitKind) -> usize {
    match kind {
        UnitKind::Captain => 100,
        k if k.is_siege() => 50,
        UnitKind::Paladin | UnitKind::Knight | UnitKind::Cavalier | UnitKind::Hussar => 100,
        _ => 200,
    }
}

fn spacing(kind: UnitKind) -> i32 {
    match kind {
        UnitKind::Captain => 2,
        k if k.is_siege() => 3,
        UnitKind::Paladin | UnitKind::Knight | UnitKind::Cavalier | UnitKind::Hussar => 2,
        _ => 1,
    }
}

fn tile(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Goal 270 tiles east of the start, past the obstacle at x = 150.
pub(super) const GOAL: (i32, i32) = (300, 100);
pub(super) const BANK_GOAL: (i32, i32) = (132, 300);

pub(super) struct Scene {
    pub fixture: Fixture,
    pub soldiers: Vec<EntityId>,
    pub captains: Vec<EntityId>,
    pub goal: WorldPosition,
}

impl Scene {
    pub fn new(cell: Cell) -> Self {
        let mut fixture = build(cell.shape.fixture());
        let (mut soldiers, mut captains) = (Vec::new(), Vec::new());
        let gap = spacing(cell.kind);
        let chunk = if cell.captain {
            per_captain(cell.kind)
        } else {
            cell.count
        };
        let mut left = cell.count;
        let mut block_y = 100;
        let mut spawned = Vec::new();
        while left > 0 {
            let n = left.min(chunk);
            let side = (n as f64).sqrt().ceil() as i32;
            let start_y = block_y - side * gap / 2;
            for i in 0..n as i32 {
                let at = tile(30 + (i % side) * gap, start_y + (i / side) * gap);
                let kind = if cell.kind == UnitKind::Captain {
                    MIX[i as usize % MIX.len()]
                } else {
                    cell.kind
                };
                soldiers.push(fixture.world.spawn_kind(PlayerId(0), kind, at).unwrap());
            }
            spawned.push((30 + side * gap / 2, block_y));
            left -= n;
            block_y += side * gap + 3;
        }
        if cell.captain {
            for (x, y) in spawned {
                let id = fixture
                    .world
                    .spawn_kind(PlayerId(0), UnitKind::Captain, tile(x, y))
                    .unwrap();
                captains.push(id);
            }
        }
        Self {
            fixture,
            soldiers,
            captains,
            goal: if cell.shape == Shape::Bank {
                tile(BANK_GOAL.0, BANK_GOAL.1)
            } else {
                tile(GOAL.0, GOAL.1)
            },
        }
    }

    /// What a player's right click on the whole army does.
    pub fn order(&mut self) -> Result<(), crate::EconomyError> {
        if self.captains.is_empty() {
            return self.fixture.world.issue_formation_move(
                PlayerId(0),
                &self.soldiers,
                aoe_core::Formation::Line,
                self.goal,
                false,
                false,
            );
        }
        for &g in &self.captains {
            self.fixture
                .world
                .issue_move(g, self.goal)
                .map_err(crate::EconomyError::Movement)?;
        }
        Ok(())
    }
}
