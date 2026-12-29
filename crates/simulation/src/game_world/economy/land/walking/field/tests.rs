use super::*;

#[test]
fn a_field_patched_as_ground_is_explored_matches_a_whole_build() {
    let mut world = crate::game_world::terrain_fixtures::build("river").world;
    let player = PlayerId(0);
    let origin = TileRect::from_xywh(20, 35, 4, 4);
    let bounds = Field::bounds(&world, origin);
    let key = |world: &GameWorld| {
        TerrainKey::new(world, player, origin, bounds).within_explored(world, player)
    };
    let survey = crate::game_world::tests::economy::fixture::survey;
    survey(&mut world, player, TileCoord::new(22, 37), 6);
    let mut field = Field::new(&world, key(&world)).unwrap();
    for (x, y, radius) in [(30, 37, 5), (36, 30, 7), (22, 50, 4), (45, 45, 9)] {
        survey(&mut world, player, TileCoord::new(x, y), radius);
        let patched = Field::patched(&world, key(&world), &field)
            .unwrap_or_else(|_| panic!("exploring near ({x}, {y}) needed a whole build"))
            .unwrap();
        let whole = Field::new(&world, key(&world)).unwrap();
        assert_eq!(patched.ground, whole.ground, "ground after ({x}, {y})");
        assert_eq!(patched.costs, whole.costs, "costs after ({x}, {y})");
        field = patched;
    }
}
