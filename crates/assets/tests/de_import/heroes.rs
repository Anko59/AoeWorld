//! The DAT units that draw the managers of every civilisation (#1977). Ids and file stems are
//! pinned by `aoe_core::manager_art` (which this crate cannot read): KING 434, MONK 125,
//! MERCHANT 1572, ENVOY 1186 and the heroes.
use std::{collections::BTreeSet, fs, path::Path};

/// Every hero `aoe_core::manager_art` names, the envoy with them.
const HEROES: [usize; 60] = [
    1186, 632, 1669, 629, 1675, 1677, 1727, 223, 1715, 1713, 1725, 2724, 2721, 1265, 1822, 2398,
    943, 1275, 777, 1267, 437, 1764, 1180, 1954, 2034, 2042, 1035, 1074, 2637, 1671, 1673, 1679,
    1718, 2722, 1266, 1821, 2403, 1815, 698, 1766, 1165, 2040, 2038, 1080, 2640, 1687, 1681, 1721,
    2723, 193, 932, 2401, 1036, 702, 1268, 1769, 1160, 1978, 1066, 2643,
];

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
    // Icons differ per region (the art importer ignores them for these ids).
    let mut regions = BTreeSet::new();
    for (index, civ) in dat.civs.iter().enumerate().skip(1) {
        let heroes = HEROES.map(|id| (id, "hero"));
        for (id, stem) in [(434, "king"), (125, "monk"), (1572, "merchant")]
            .into_iter()
            .chain(heroes)
        {
            let unit = dat
                .unit(index, id)
                .unwrap()
                .unwrap_or_else(|| panic!("{} has no unit {id}", civ.name));
            let art = file(unit.standing[0]);
            assert!(
                art.contains(stem) || art.contains("priest"),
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
}
