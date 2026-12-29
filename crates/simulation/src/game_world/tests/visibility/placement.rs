use super::*;
use crate::BuildingKind;

#[test]
fn unexplored_footprints_are_refused_atomically_for_buildings_and_walls() {
    for wall in [false, true] {
        let mut w = world();
        w.initialize_village(PlayerId(0), TileCoord::new(20, 20))
            .unwrap();
        let builder = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
        let before = w.canonical_hash();
        let origin = TileCoord::new(100, 100);
        let result = if wall {
            w.issue_build_wall(
                PlayerId(0),
                &[builder],
                BuildingKind::PalisadeWall,
                origin,
                origin,
                false,
            )
            .map(|_| ())
        } else {
            w.issue_build(PlayerId(0), &[builder], BuildingKind::House, origin, false)
                .map(|_| ())
        };
        assert_eq!(
            result.unwrap_err().to_string(),
            "building footprint contains unexplored terrain"
        );
        assert_eq!(w.canonical_hash(), before);
        w.update_observer(EntityId(9000), Some((PlayerId(0), origin, 3)));
        w.update_observer(EntityId(9000), None);
        assert_eq!(w.visibility(PlayerId(0), origin), TileVisibility::Explored);
        if wall {
            w.issue_build_wall(
                PlayerId(0),
                &[builder],
                BuildingKind::PalisadeWall,
                origin,
                origin,
                false,
            )
            .unwrap();
        } else {
            w.issue_build(PlayerId(0), &[builder], BuildingKind::House, origin, false)
                .unwrap();
        }
    }
}
