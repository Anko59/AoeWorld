//! The interface theme's art: every family's panels and shields, the pieces all
//! families share, and the civilisation to family map. Roles are named
//! `<FAMILY>-<piece>` with the family code in capitals (`ASIA-topbar`).
use super::nine::Kind;
use super::*;

pub(super) const FAMILIES: [&str; 16] = [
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
/// The antiquity families ship no scoreboard table and name their four ages
/// archaic, classical, civic and antiquity imperial.
const ANTIQUITY: [&str; 5] = ["GREEK", "MACEDONIAN", "PERSIAN", "PURU", "THRACIAN"];
const AGES: [&str; 4] = ["dark", "feudal", "castle", "imperial"];
const ANTIQUITY_AGES: [&str; 4] = ["archaic", "classical", "civic", "ant_imperial"];
const PLAYER_COLOURS: [&str; 8] = [
    "blue", "red", "green", "yellow", "cyan", "purple", "grey", "orange",
];
const MENU_ICONS: [&str; 6] = [
    "chat",
    "diplomacy",
    "objectives",
    "techtree",
    "menu",
    "settings",
];
const STAT_ICONS: [&str; 16] = [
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
];
const CIVILISATIONS: &str = "resources/_common/dat/civilizations.json";

/// Add `file` (relative to `widgetui/textures/`) under `role`. Sources below
/// `ingame/` keep the ids the bottom menu's roles already use.
fn put(
    sources: &mut BTreeMap<String, Source>,
    textures: &Path,
    file: &str,
    role: impl Into<String>,
) {
    let id = file.strip_prefix("ingame/").unwrap_or(file);
    add(
        sources,
        format!("de/interface/{id}"),
        textures.join(file),
        Role::Themed(role.into()),
    );
}

/// Every piece of the theme, from `<install>/widgetui/textures/`.
pub(super) fn add_theme(sources: &mut BTreeMap<String, Source>, textures: &Path) {
    for family in FAMILIES {
        let lower = family.to_lowercase();
        let antiquity = ANTIQUITY.contains(&family);
        for piece in ["topbar", "resource-panel", "menu-panel"] {
            let file = format!("ingame/panels/{family}/{piece}.png");
            put(sources, textures, &file, format!("{family}-{piece}"));
        }
        // The 9-slice frames are cut from these panels at import (`nine`).
        let mut frames = vec![
            ("single-selection-panel", Kind::Parchment),
            ("command-panel_extended", Kind::Stone),
        ];
        if !antiquity {
            frames.push(("record_panel_table_full", Kind::Table));
        }
        for (file, kind) in frames {
            let role = format!("{family}-{}", kind.name());
            add(
                sources,
                format!("de/interface/nine/{role}.png"),
                textures.join(format!("ingame/panels/{family}/{file}.png")),
                Role::Themed(role),
            );
        }
        let names = if antiquity { ANTIQUITY_AGES } else { AGES };
        for (age, name) in AGES.iter().zip(names) {
            for (state, suffix) in [("normal", ""), ("hover", "-hover")] {
                let file = format!("ingame/panels/{family}/shield_{name}_age_{lower}_{state}.png");
                put(
                    sources,
                    textures,
                    &file,
                    format!("{family}-shield-{age}{suffix}"),
                );
            }
        }
    }
    let menu = |sources: &mut BTreeMap<String, Source>, file: &str, role: &str| {
        put(sources, textures, &format!("menu/{file}.png"), role);
    };
    for state in ["normal", "hover", "active", "disabled"] {
        let file = format!("buttons/button_brown_4k_{state}");
        menu(sources, &file, &format!("plank-{state}"));
    }
    menu(sources, "buttons/close_iron_4k_normal", "close");
    menu(sources, "buttons/close_iron_4k_hover", "close-hover");
    menu(
        sources,
        "checkboxes/checkbox_checked_iron_4k_normal",
        "check-on",
    );
    menu(
        sources,
        "checkboxes/checkbox_unchecked_iron_4k_normal",
        "check-off",
    );
    menu(
        sources,
        "decoration/header_ornaments_plain",
        "header-ornament",
    );
    for metal in ["gold", "silver", "bronze"] {
        let file = format!("decoration/frame_{metal}");
        menu(sources, &file, &format!("tier-{metal}"));
    }
    for (file, role) in [
        ("backgrounds/popup_menu_bg_small", "slip"),
        ("backgrounds/popup_menu_bg_large", "parchment-large"),
        ("ingame/panels/loadingbar_full", "loading-bar"),
    ] {
        put(sources, textures, &format!("{file}.png"), role);
    }
    for name in MENU_ICONS {
        for (state, suffix) in [("normal", ""), ("hover", "-hover")] {
            let file = format!("ingame/icons/menu_{name}_{state}.png");
            put(sources, textures, &file, format!("icon-{name}{suffix}"));
        }
    }
    for name in STAT_ICONS {
        let file = format!("ingame/staticons/{name}.png");
        put(sources, textures, &file, format!("stat-{name}"));
    }
    for colour in PLAYER_COLOURS {
        let file = format!("ingame/panels/player_banner_{colour}.png");
        put(sources, textures, &file, format!("banner-{colour}"));
    }
}

/// Each civilisation's interface family: the `hud_style` of the DE roster
/// (`CivWest` is `WEST`), keyed by the roster's internal name.
pub(in crate::de::icons) fn civilisation_families(
    install: &Path,
    hash: &mut blake3::Hasher,
) -> Result<BTreeMap<String, String>, Error> {
    let bytes = read_bounded(&install.join(CIVILISATIONS))?;
    hash.update(b"DE civilisation interface families\0");
    hash.update(blake3::hash(&bytes).as_bytes());
    family_map(&bytes)
}

fn family_map(bytes: &[u8]) -> Result<BTreeMap<String, String>, Error> {
    #[derive(serde::Deserialize)]
    struct Roster {
        civilization_list: Vec<Civilisation>,
    }
    #[derive(serde::Deserialize)]
    struct Civilisation {
        internal_name: String,
        hud_style: String,
    }
    let roster: Roster = serde_json::from_slice(bytes)?;
    roster
        .civilization_list
        .into_iter()
        .map(|civ| {
            let family = civ
                .hud_style
                .strip_prefix("Civ")
                .unwrap_or("")
                .to_uppercase();
            if !FAMILIES.contains(&family.as_str()) {
                let style = civ.hud_style;
                return Err(invalid(
                    "DE interface",
                    0,
                    format!("{} has unknown hud style {style}", civ.internal_name),
                ));
            }
            Ok((civ.internal_name, family))
        })
        .collect()
}

#[cfg(test)]
mod tests;
