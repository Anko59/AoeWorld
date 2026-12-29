use super::*;
mod parking;
mod places;
impl GameWorld {
    pub(crate) fn group_density_probe(&self, id: EntityId) -> String {
        let Some(leader) = self.units[self.lookup[&id]].formation else {
            return "not admitted".to_owned();
        };
        let group = &self.formations[&leader];
        let member = &group.members[group.member_index(id).unwrap()];
        format!(
            "files={} anchor={:?} progress={} width={} member={member:?}",
            group.packing_files, group.anchor, group.progress, group.half_width
        )
    }
}

impl GameWorld {}

mod queued;
#[test]
fn a_corridor_follower_waits_for_the_slot_centre_to_clear() {
    use crate::game_world::terrain_fixtures::{build, trees};

    for tree in [Some(104), Some(101), None] {
        let mut f = build("army-woods");
        let w = &mut f.world;
        let start = WorldPosition::from_tile_center(TileCoord::new(30, 100)).unwrap();
        if let Some(y) = tree {
            trees(w, TileRect::from_xywh(30, y, 1, 1));
        }
        let id = w.spawn_kind(PlayerId(0), UnitKind::Militia, start).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            WorldPosition::new(start.x + 40 * 1024, start.y),
            false,
            false,
        )
        .unwrap();
        let mut group = w.formations.remove(&id).unwrap();
        group.form_distance = 0;
        group.members[0].offset = WorldPosition::new(4 * 1024, 0);
        group.members[0].following_corridor = true;
        w.prepare_group_targets(id, &mut group);
        let member = &group.members[0];
        assert_eq!(member.ideal.tile_floor(), TileCoord::new(30, 104));
        assert_eq!(member.following_corridor, tree.is_some());
    }
}
