use super::*;

#[test]
fn corpse_frame_clears_its_last_row_without_moving_its_hotspot() {
    let world = 128.0_f32 / 96.0;
    // DE Scout decay extends forty source pixels below the native hotspot.
    let clearance = frame_clearance(1.5, 160.0 * world, 120.0 * world);
    assert!(clearance * 32.0 > f64::from(40.0 * world));
    assert!(clearance < 2.0);
}

#[test]
fn ordinary_frames_keep_the_shared_ground_clearance() {
    assert_eq!(frame_clearance(1.5, 45.0, 40.0), 1.5);
    assert_eq!(frame_clearance(1.5, 32.0, 48.0), 1.5);
}

#[test]
fn view_ray_depth_increases_from_back_to_front_at_the_same_pixel() {
    let camera = aoe_core::Camera::new([10.0; 2], [800.0, 600.0]);
    let back = [9.0; 2];
    let front = [10.5; 2];
    assert_eq!(
        camera.world_to_screen_at_height(back, 0.0),
        camera.world_to_screen_at_height(front, 3.0)
    );
    assert_eq!(depth(front, 3.0) - depth(back, 0.0), 9.0);
}
