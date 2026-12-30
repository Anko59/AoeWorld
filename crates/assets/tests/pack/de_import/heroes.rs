//! The DAT units that draw the managers of every civilisation (#1977). The ids are
//! `MANAGER_ART_UNITS`; all but the king, monk and merchant are heroes or the envoy.
use aoe_assets::de::civilisations::MANAGER_ART_UNITS;
use std::{collections::BTreeSet, fs, path::Path};

#[test]
fn real_all_unit_manager_art_follows_the_civilisation_records() {
    let Some(root) = std::env::var_os("AOE_DE_DIR") else {
        return;
    };
    let compressed =
        fs::read(Path::new(&root).join("resources/_common/dat/empires2_x2_p1.dat")).unwrap();
    let dat = aoe_assets::dat::de_civ::decode(&compressed).unwrap();
    let file = |graphic: i16| {
        usize::try_from(graphic)
            .ok()
            .and_then(|id| dat.graphics.get(id))
            .and_then(Option::as_ref)
            .map_or_else(|| "-".to_owned(), |g| g.file.clone())
    };
    // The regional king has several figures.
    let mut regions = BTreeSet::new();
    for (index, civ) in dat.civs.iter().enumerate().skip(1) {
        for id in MANAGER_ART_UNITS {
            let stem = match id {
                434 => "king",
                125 => "monk",
                1572 => "merchant",
                // DE draws these archer heroes in their people's troop dress. Pin each
                // figure, not only the id.
                200 => "u_arc_longbowman_elite_",
                1069 => "u_arc_plumedarcher_elite_",
                1072 => "u_arc_genoesecrossbowman_elite_",
                1073 => "u_arc_chukonu_elite_",
                1182 => "u_arc_arbalest_",
                2044 => "u_arc_fire_archer_elite_",
                2727 => "u_arc_composite_bowman_elite_",
                _ => "hero",
            };
            let id = usize::try_from(id).unwrap();
            let unit = dat
                .unit(index, id)
                .unwrap()
                .unwrap_or_else(|| panic!("{} has no unit {id}", civ.name));
            let art = file(unit.standing[0]);
            assert!(
                art.contains(stem) || (id == 125 && art.contains("priest")),
                "{} unit {id} is drawn with {art}",
                civ.name
            );
            if id == 434 {
                regions.insert(art);
            }
        }
    }
    // The regional kings the importer streams: west, asia, orie, nors, ceas, seas, afri, ande,
    // meso and the antiquity king.
    println!("MANAGER_KINGS {regions:?}");
    assert!(regions.len() >= 9, "{regions:?}");
    let hero = |id: usize| file(dat.unit(0, id).unwrap().unwrap().standing[0]);
    assert!(hero(1180).starts_with("u_cav_hero_asian"), "{}", hero(1180));
    assert!(
        hero(1035).starts_with("u_cav_hero_african"),
        "{}",
        hero(1035)
    );
}
