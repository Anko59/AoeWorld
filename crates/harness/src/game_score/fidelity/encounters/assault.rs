//! A ranged attacker cannot target an unseen building. March toward a passable
//! tile by it and try the direct order again as sight opens up.
use super::BoxError;
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};
use aoe_simulation::GameWorld;

pub(super) struct Assault {
    target: EntityId,
    owner: PlayerId,
    pending: Vec<(EntityId, PlayerId)>,
}

impl Assault {
    pub fn begin(
        world: &mut GameWorld,
        target: EntityId,
        army: &[EntityId],
    ) -> Result<Self, BoxError> {
        let building = world.building(target).ok_or("missing assault target")?;
        let owner = building.player;
        let rect = building.footprint;
        let approaches: Vec<_> = (rect.min.y - 2..rect.max.y + 2)
            .flat_map(|y| (rect.min.x - 2..rect.max.x + 2).map(move |x| TileCoord::new(x, y)))
            .filter(|&tile| world.tile_passable(tile))
            .collect();
        let mut pending = Vec::new();
        let mut ordered = 0;
        for &id in army {
            let Some(unit) = world.unit(id) else { continue };
            if world.issue_attack(unit.player, id, target).is_ok() {
                ordered += 1;
                continue;
            }
            pending.push((id, unit.player));
            let from = unit.position.tile_floor();
            let nearest = approaches
                .iter()
                .min_by_key(|p| from.x.abs_diff(p.x) + from.y.abs_diff(p.y));
            if let Some(&tile) = nearest
                && let Ok(goal) = WorldPosition::from_tile_center(tile)
                && matches!(world.issue_attack_move(id, goal), Ok(true))
            {
                ordered += 1;
            }
        }
        if ordered == 0 {
            return Err("no attacker could approach the target".into());
        }
        Ok(Self {
            target,
            owner,
            pending,
        })
    }

    pub fn retry(&mut self, world: &mut GameWorld) {
        if self.pending.is_empty() {
            return;
        }
        if world
            .building(self.target)
            .is_none_or(|b| b.player != self.owner || b.hp == 0)
        {
            self.pending.clear();
            return;
        }
        self.pending.retain(|&(id, player)| {
            world
                .unit(id)
                .is_some_and(|u| u.player == player && u.hp > 0)
                && world.issue_attack(player, id, self.target).is_err()
        });
    }
}
