use super::*;

#[test]
fn emitter_variants_inherit_the_sheet_and_bound_sampled_cells() {
    let root: Emitter = serde_json::from_str(
        r#"{
        "AtlasFile":"textures/example/example.dds",
        "Sprites":[{"ImageFirst":40,"ImageCount":300,"Duration":10,"Scale":0.2}]
    }"#,
    )
    .unwrap();
    let emitter = root.first_sprite();
    assert_eq!(
        emitter.atlas_file.as_deref(),
        Some("textures/example/example.dds")
    );
    assert_eq!(emitter.duration, Some(10.0));
    let layout = serde_json::json!({
        "frames": (0..500).map(|x| serde_json::json!({
            "frame": {"x":x,"y":0,"w":1,"h":1},
            "rotated":false,
            "spriteSourceSize":{"x":0,"y":0,"w":1,"h":1},
            "sourceSize":{"w":1,"h":1},
            "pivot":{"x":0.5,"y":0.5}
        })).collect::<Vec<_>>()
    });
    let (Source::Atlas { cells, .. }, count) =
        source(|_| Ok(serde_json::to_vec(&layout).unwrap()), &emitter, 1).unwrap()
    else {
        panic!("atlas source")
    };
    assert_eq!(count, 128);
    assert_eq!(cells.first().unwrap().frame.x, 40);
    assert_eq!(cells.last().unwrap().frame.x, 337);
}

#[test]
fn real_naval_and_siege_particles_decode_painted_and_transparent_cells() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let root = Path::new(&root);
    let catalog = super::super::resolve(root).unwrap();
    for pose in [
        Pose::FireStream,
        Pose::DemolitionBlast,
        Pose::PetardBlast,
        Pose::CannonGalleonMuzzle,
        Pose::BombardCannonMuzzle,
        Pose::HandCannoneerMuzzle,
        Pose::TrebuchetImpact,
        Pose::ProjectileImpact,
    ] {
        let chosen = catalog.iter().find(|s| s.pose == pose as usize).unwrap();
        let sheet = chosen.particle.as_ref().unwrap();
        let textures = sheet.load(root).unwrap();
        let mut painted = false;
        let mut transparent = false;
        for i in 0..usize::from(chosen.frames) {
            let frame = sheet.frame(&textures, i).unwrap();
            let (pixels, _) = frame.color.as_chunks::<4>();
            painted |= pixels.iter().any(|p| p[3] > 0);
            transparent |= pixels.iter().any(|p| p[3] == 0);
        }
        assert!(painted && transparent, "{pose:?}");
    }
}
