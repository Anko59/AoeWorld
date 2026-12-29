//! Synthetic theme sources: every family panel, shield and shared piece the importer
//! requires, plus a civilisation roster naming the interface family of four civilisations.
use std::{fs, path::Path};

pub const FAMILIES: [&str; 16] = [
    "WEST",
    "ASIA",
    "MEDI",
    "ORIE",
    "NORD",
    "NOMAD",
    "SLAV",
    "AFRI",
    "MESO",
    "ANDE",
    "SEAS",
    "GREEK",
    "MACEDONIAN",
    "PERSIAN",
    "PURU",
    "THRACIAN",
];
pub const WITHOUT_TABLE: [&str; 5] = ["GREEK", "MACEDONIAN", "PERSIAN", "PURU", "THRACIAN"];
/// An opaque panel big enough to cut a 9-slice frame from.
fn panel_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 400, 240);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels: Vec<u8> = (0..400 * 240)
        .flat_map(|i| [(i % 251) as u8, 90, 40, 255])
        .collect();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    bytes
}

pub(super) fn write(install: &Path, png: &[u8]) {
    let textures = install.join("widgetui/textures");
    let panel = panel_png();
    let put_bytes = |file: String, bytes: &[u8]| {
        let path = textures.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    let put = |file: String| put_bytes(file, png);
    for family in FAMILIES {
        let lower = family.to_lowercase();
        let antiquity = WITHOUT_TABLE.contains(&family);
        let mut files = vec![
            "topbar",
            "resource-panel",
            "menu-panel",
            "single-selection-panel",
            "command-panel_extended",
        ];
        if !antiquity {
            files.push("record_panel_table_full");
        }
        for file in files {
            let big = matches!(
                file,
                "single-selection-panel" | "command-panel_extended" | "record_panel_table_full"
            );
            put_bytes(
                format!("ingame/panels/{family}/{file}.png"),
                if big { &panel } else { png },
            );
        }
        let ages = if antiquity {
            ["archaic", "classical", "civic", "ant_imperial"]
        } else {
            ["dark", "feudal", "castle", "imperial"]
        };
        for age in ages {
            for state in ["normal", "hover"] {
                put(format!(
                    "ingame/panels/{family}/shield_{age}_age_{lower}_{state}.png"
                ));
            }
        }
    }
    for state in ["normal", "hover", "active", "disabled"] {
        put(format!("menu/buttons/button_brown_4k_{state}.png"));
    }
    for file in [
        "menu/buttons/close_iron_4k_normal",
        "menu/buttons/close_iron_4k_hover",
        "menu/checkboxes/checkbox_checked_iron_4k_normal",
        "menu/checkboxes/checkbox_unchecked_iron_4k_normal",
        "menu/decoration/header_ornaments_plain",
        "menu/decoration/frame_gold",
        "menu/decoration/frame_silver",
        "menu/decoration/frame_bronze",
        "backgrounds/popup_menu_bg_small",
        "backgrounds/popup_menu_bg_large",
        "ingame/panels/loadingbar_full",
    ] {
        put(format!("{file}.png"));
    }
    for name in [
        "chat",
        "diplomacy",
        "objectives",
        "techtree",
        "menu",
        "settings",
    ] {
        for state in ["normal", "hover"] {
            put(format!("ingame/icons/menu_{name}_{state}.png"));
        }
    }
    for name in [
        "hp",
        "damage",
        "pierceAttack",
        "armor",
        "range-armor",
        "range",
        "movementSpeed",
        "reloadTime",
        "garrison",
        "workrate",
        "convert",
        "hpRegen",
        "food",
        "wood",
        "gold",
        "stone",
    ] {
        put(format!("ingame/staticons/{name}.png"));
    }
    for colour in [
        "blue", "red", "green", "yellow", "cyan", "purple", "grey", "orange",
    ] {
        put(format!("ingame/panels/player_banner_{colour}.png"));
    }
    let dat = install.join("resources/_common/dat");
    fs::create_dir_all(&dat).unwrap();
    fs::write(
        dat.join("civilizations.json"),
        r#"{"civilization_list":[
            {"internal_name":"Britons","hud_style":"CivWest"},
            {"internal_name":"Byzantines","hud_style":"CivMedi"},
            {"internal_name":"Mongols","hud_style":"CivNomad"},
            {"internal_name":"Malians","hud_style":"CivAfri"}]}"#,
    )
    .unwrap();
}

/// The imported interface names every theme piece and maps civilisations to families.
pub fn check(interface: &aoe_assets::catalog::interface::Interface) {
    for (civ, family) in [
        ("Britons", "WEST"),
        ("Byzantines", "MEDI"),
        ("Mongols", "NOMAD"),
        ("Malians", "AFRI"),
    ] {
        assert_eq!(interface.families[civ], family);
    }
    for family in FAMILIES {
        for piece in [
            "topbar",
            "resource-panel",
            "menu-panel",
            "parchment",
            "stone",
            "shield-dark",
            "shield-imperial-hover",
        ] {
            assert!(
                interface.panels.contains_key(&format!("{family}-{piece}")),
                "{family}-{piece}"
            );
        }
        let table = interface.panels.contains_key(&format!("{family}-table"));
        assert_eq!(table, !WITHOUT_TABLE.contains(&family), "{family} table");
    }
    for role in [
        "plank-normal",
        "slip",
        "parchment-large",
        "close",
        "check-on",
        "tier-gold",
        "stat-hp",
        "icon-chat-hover",
        "banner-red",
        "loading-bar",
        "header-ornament",
        "western-top",
    ] {
        assert!(interface.panels.contains_key(role), "{role}");
    }
}
