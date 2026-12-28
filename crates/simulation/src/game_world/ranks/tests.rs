use super::*;
use crate::GameWorldError;

impl GameWorld {
    /// Set up a saved file without first marching a campaign-sized army.
    pub(in crate::game_world) fn enlist(
        &mut self,
        head: EntityId,
        count: u16,
    ) -> Result<(), GameWorldError> {
        if count == 0 {
            return Ok(());
        }
        let unit = self.unit(head).ok_or(GameWorldError::UnknownEntity)?;
        let file = (1..=count)
            .map(|n| Ok(Soldier::new(self.allocate_entity_id()?, i32::from(n))))
            .collect::<Result<Vec<_>, GameWorldError>>()?;
        self.ranks.put(head, file);
        self.change_unit_census(unit.player, None, Some(unit.kind), u32::from(count));
        if let Some(player) = self.economy.players.get_mut(&unit.player) {
            player.population_used += u32::from(count);
        }
        self.wake_player_training(unit.player);
        Ok(())
    }
}

#[test]
fn campaign_assembly_keeps_the_primary_and_the_march_of_every_soldier() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
    let config = WorldConfig::new(256, 256, Seed(7)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let us = PlayerId(0);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let ids: Vec<_> = (0..6)
        .map(|n| world.spawn_militia(us, at(32 + n, 40)).unwrap())
        .collect();
    world
        .issue_formation_move(us, &ids, Formation::Line, at(120, 40), false, false)
        .unwrap();
    world
        .issue_formation_move(us, &ids, Formation::Line, at(120, 90), true, true)
        .unwrap();
    world
        .issue_formation_pace(us, ids[0], Some((32, 1)))
        .unwrap();
    let pace = world.file_pace(ids[0]);
    assert!(pace.is_some());
    let route = |w: &GameWorld, id| {
        w.movement_waypoints(id)
            .into_iter()
            .map(|m| (m.position, m.attack_move))
            .collect::<Vec<_>>()
    };
    let expected = route(&world, ids[0]);
    assert_eq!(expected, [(at(120, 40), false), (at(120, 90), true)]);
    let mut save = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored.set_human_seats(&[PlayerId(1)]);
    restored.preserve_campaign_primaries([ids[4]].into_iter());
    save.assemble_marching_files(&restored);
    assert_eq!(save.all_unit_count(), ids.len());
    assert!(save.units.len() < ids.len());
    let mut roster: Vec<_> = save.units.iter().flat_map(|u| u.file_ids()).collect();
    roster.sort_unstable();
    assert_eq!(roster, ids);
    assert!(save.units.iter().any(|r| r.unit.id == ids[4]));

    let report = restored
        .restore_snapshot(&save, [0; 32], &|| false)
        .unwrap();
    assert_eq!((report.units, report.units_lost), (ids.len(), 0));
    assert!(restored.unit(ids[4]).is_some());
    restored.deploy_view(TileRect::from_xywh(24, 32, 24, 16));
    assert_eq!(restored.units().len(), ids.len());
    assert_eq!(restored.unit_count(), ids.len());
    for id in ids {
        assert_eq!(restored.unit(id).unwrap().player, us);
        assert_eq!(route(&restored, id), expected);
        assert_eq!(restored.file_pace(id), pace);
    }
}
