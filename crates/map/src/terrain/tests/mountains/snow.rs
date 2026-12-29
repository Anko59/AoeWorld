use super::*;
use crate::{GroundMaterial, ObjectKind};

#[test]
fn alpine_country_has_forest_then_rock_then_snow_and_no_tree_in_the_snow() {
    let generator = alpine(1).with_latitude(459_000_000, 60_000);
    let (mut snow, mut rock, mut trees) = (0, 0, 0);
    let (mut lowest_snow, mut highest_tree) = (i32::MAX, i32::MIN);
    for y in (0..SIDE).step_by(3) {
        for x in (0..SIDE).step_by(3) {
            let point = generator
                .landscape_point_with_cancel(TileCoord::new(x, y), &|| false)
                .expect("point")
                .expect("in bounds");
            let height = point.tile.terrain.geographic_height_centimeters / 100;
            let tree = point
                .resource
                .is_some_and(|resource| resource.node.object == ObjectKind::Tree);
            match point.tile.terrain.material {
                GroundMaterial::Snow => {
                    snow += 1;
                    lowest_snow = lowest_snow.min(height);
                    assert!(!tree, "tree in the snow at {height} m");
                }
                GroundMaterial::Rock => rock += 1,
                _ => {}
            }
            if tree {
                trees += 1;
                highest_tree = highest_tree.max(height);
            }
        }
    }
    eprintln!(
        "snow={snow} rock={rock} trees={trees} lowest snow={lowest_snow} m highest tree={highest_tree} m"
    );
    assert!(snow > 1_000 && rock > 1_000 && trees > 1_000);
    assert!(lowest_snow > 2_350 && highest_tree < 2_300);
}
