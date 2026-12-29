use super::*;
#[test]
fn delta_offsets_crop_union_and_player_weights_follow_draw_order() {
    let mut hull = Planes::blank(2, 1, 1, 0);
    hull.color = vec![1, 2, 3, 255, 4, 5, 6, 255];
    hull.player[0..4].copy_from_slice(&[3, 0, 0, 99]);
    hull.shadow[7] = 80;
    let mut sail = Planes::blank(1, 2, 0, 1);
    sail.color = vec![7, 8, 9, 255, 10, 11, 12, 255];
    sail.player[4..8].copy_from_slice(&[6, 0, 0, 128]);
    let out = merge(&[hull, sail]).unwrap();
    assert_eq!(
        (out.width, out.height, out.hotspot_x, out.hotspot_y),
        (2, 2, 1, 1)
    );
    assert_eq!(&out.color[12..16], &[10, 11, 12, 255]);
    assert_eq!(&out.player[12..16], &[6, 0, 0, 128]);
    assert_eq!(&out.player[8..12], &[3, 0, 0, 99]);
    assert_eq!(out.shadow[15], 80);
}

#[test]
fn real_naval_composites_stream_the_fire_galley_walk_and_catapult_attack() {
    let Some(install) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    use crate::catalog::units::Pose;
    let install = Path::new(&install);
    let catalog = super::super::unit_catalog::resolve(install).unwrap();
    for pose in [Pose::FireGalleyWalk, Pose::CatapultGalleonAttack] {
        let source = catalog.iter().find(|s| s.pose == pose as usize).unwrap();
        let mut decoder = Decoder::new(install, source).unwrap();
        let mut painted = false;
        for index in 0..decoder.len() {
            let frame = decoder.frame(index).unwrap();
            painted |= frame.color.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        }
        assert!(painted, "{pose:?}");
    }
}
