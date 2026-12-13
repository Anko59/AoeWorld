use super::*;
#[test]
fn every_native_texel_survives_cell_splitting_and_lods_are_separate() {
    let width = 512;
    let height = 256;
    let texture = dds::Texture {
        width,
        height,
        pixels: (0..usize::from(width) * usize::from(height))
            .map(|n| [n as u8, (n / 512) as u8, 91, 255])
            .collect(),
    };
    let d = Decoder::new(texture);
    assert_eq!(d.len(), 7);
    for f in 0..2 {
        let p = d.frame(f).unwrap();
        assert_eq!((p.width, p.height), (256, 256));
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(
                    &p.color[(y * 256 + x) * 4..(y * 256 + x + 1) * 4],
                    &[(x + f * 256) as u8, y as u8, 91, 255]
                );
            }
        }
    }
    assert_eq!(d.frame(2).unwrap().width, 256);
    assert!(d.frame(7).is_err());
}

/// Genie classes that dress the landscape: trees, plants, animals, cliffs.
const SCENERY_CLASSES: [(i16, &str); 17] = [
    (5, "ocean fish"),
    (7, "berry bush"),
    (8, "stone mine"),
    (9, "prey animal"),
    (10, "predator animal"),
    (11, "miscellaneous"),
    (14, "terrain"),
    (15, "tree"),
    (16, "tree stump"),
    (29, "domestic animal"),
    (30, "flag"),
    (31, "deep sea fish"),
    (32, "gold mine"),
    (33, "shore fish"),
    (34, "cliff"),
    (38, "bird"),
    (58, "livestock"),
];

/// Local inventory of DE scenery units and terrains (printed, never
/// committed). Needs the owner's install (`AOE_DE_DIR`); skipped without it.
#[test]
fn real_terrain_directory_scenery_inventory() {
    use crate::dat::{de_survey, de_units};
    use std::fmt::Write as _;
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let install = Path::new(&root);
    let bytes = fs::read(install.join("resources/_common/dat/empires2_x2_p1.dat")).unwrap();
    let dat = de_survey::inflate(&bytes).unwrap();
    let units = de_units::all(&dat).unwrap();
    let graphics = de_survey::graphics::indexed(&dat).unwrap();
    let terrains = de_survey::terrains::find(&dat).unwrap();
    let directory = install.join(GRAPHICS);
    let used = crate::catalog::ENVIRONMENT_UNIT_IDS;
    for id in used {
        assert!(units.contains_key(&(id as i16)), "environment unit {id}");
    }
    let mut md = String::from("# DE scenery inventory (local only)\n\n");
    for (class, label) in SCENERY_CLASSES {
        let rows: Vec<_> = units.values().filter(|u| u.class == class).collect();
        let _ = writeln!(md, "## Class {class}: {label} ({} units)\n", rows.len());
        md.push_str("| id | name | used | standing | dying | files |\n|---|---|---|---|---|---|\n");
        for u in rows {
            let files = graphics.get(&u.standing).map_or_else(String::new, |g| {
                g.parts
                    .iter()
                    .map(|p| {
                        let a = &p.animation;
                        let have = directory.join(format!("{}.sld", a.file)).is_file();
                        let mark = if have { "" } else { " MISSING" };
                        format!("{} {}x{}{mark}", a.file, a.frames, a.angles)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            });
            let mark = if used.contains(&i32::from(u.id)) {
                "yes"
            } else {
                ""
            };
            let _ = writeln!(
                md,
                "| {} | {} | {mark} | {} | {} | {files} |",
                u.id, u.name, u.standing, u.dying
            );
        }
        md.push('\n');
    }
    md.push_str("## Terrains\n\n| id | name | texture | placed units |\n|---|---|---|---|\n");
    for t in terrains.iter().filter(|t| !t.texture.is_empty()) {
        let placed = t
            .units
            .iter()
            .map(|id| {
                units
                    .get(id)
                    .map_or_else(|| id.to_string(), |u| format!("{id} {}", u.name))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(md, "| {} | {} | {} | {placed} |", t.id, t.name, t.texture);
    }
    println!("{md}");
}
