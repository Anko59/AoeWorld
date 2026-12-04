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
fn translucent_collapse_dust_blends_over_walls_and_preserves_owner_coverage() {
    let mut wall = Planes::blank(3, 1, 0, 0);
    wall.color[..8].copy_from_slice(&[40, 80, 120, 255, 40, 80, 120, 255]);
    wall.player[4..8].copy_from_slice(&[4, 0, 0, 128]);
    wall.shadow[11] = 100;
    let mut smoke = Planes::blank(3, 1, 0, 0);
    let dust = [240, 228, 216, 64];
    for pixel in smoke.color.as_chunks_mut::<4>().0 {
        *pixel = dust;
    }

    let out = merge(&[wall.clone(), smoke]).unwrap();
    assert_eq!(&out.color[..4], &[90, 117, 144, 255]);
    assert_eq!(&out.color[8..], &dust);
    assert_eq!(out.shadow[11], 100);
    assert_eq!(&out.player[4..8], &[4, 0, 0, 96]);

    for team in [[24, 164, 220], [220, 40, 12]] {
        let body = crate::pack::blend_player([40, 80, 120, 255], 4, 128, team);
        let expected = body[..3].iter().zip(dust).map(|(&wall, dust)| {
            ((u32::from(dust) * 64 + u32::from(wall) * 191 + 127) / 255) as u8
        });
        let actual = crate::pack::blend_player(
            out.color[4..8].try_into().unwrap(),
            out.player[4],
            out.player[7],
            team,
        );
        assert_eq!(actual[3], 255);
        assert!(
            expected
                .zip(actual)
                .all(|(expected, actual)| expected.abs_diff(actual) <= 1)
        );
    }
}

#[test]
fn the_generic_decoder_preserves_every_native_cell_anchor_and_plane() {
    use crate::sld::{Frame, Layer};
    for count in [481, 721, 960] {
        let frames: Vec<_> = (0..count)
            .map(|index| {
                let layer = Layer {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    pixels: vec![[index as u8, 2, 3, 255]].into(),
                };
                Frame {
                    width: 32,
                    height: 32,
                    anchor_x: index,
                    anchor_y: 17,
                    index,
                    main: Some(layer.clone()),
                    shadow: Some(layer.clone()),
                    player: Some(layer),
                }
            })
            .collect();
        let expected: Vec<_> = frames.iter().map(compose::planes).collect();
        let mut decoder = Decoder {
            particle: None,
            source: None,
            parts: vec![Cells::Repeated(frames)],
            textures: Vec::new(),
        };
        assert_eq!(decoder.len(), usize::from(count));
        for (i, expected) in expected.iter().enumerate() {
            let p = decoder.frame(i).unwrap();
            assert_eq!((p.hotspot_x, p.hotspot_y), (i as i32, 17));
            assert_eq!(p.color, expected.color);
            assert_eq!(p.player, expected.player);
            assert_eq!(p.shadow, expected.shadow);
        }
        assert!(decoder.frame(usize::from(count)).is_err());
    }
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
