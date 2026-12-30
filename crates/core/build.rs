//! Compile the browser's data-only roster into the typed consumers. No asset
//! pack is required to build the SDK or run a game without a civilisation.
use std::{collections::BTreeMap, env, error::Error, fs, path::PathBuf};

type Row = (
    usize,
    String,
    String,
    Option<u16>,
    Option<u16>,
    Option<u16>,
    Vec<(String, usize)>,
    String,
    (u16, u16, i16, u16),
    (u32, Option<u32>),
    [u8; 3],
    Option<[u32; 5]>,
    Option<[String; 4]>,
    Option<i16>,
    u8,
);

fn main() -> Result<(), Box<dyn Error>> {
    let path = "../../web/interface/menu/units.js";
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path)?;
    let (_, data) = source
        .split_once("export default ")
        .ok_or("missing roster")?;
    let rows: Vec<Row> = serde_json::from_str(
        data.trim_end()
            .strip_suffix(';')
            .ok_or("missing terminator")?,
    )?;
    let buildings = "../../web/interface/menu/buildings.js";
    println!("cargo:rerun-if-changed={buildings}");
    let file = fs::read_to_string(buildings)?;
    let data = file
        .split_once("export default ")
        .ok_or("missing buildings")?
        .1;
    let sites: Vec<(usize, String, String, Option<u16>, u8)> = serde_json::from_str(
        data.trim_end()
            .strip_suffix(';')
            .ok_or("missing terminator")?,
    )?;
    let mut building_kinds = String::new();
    let mut building_ids = String::new();
    let mut building_names = String::new();
    let mut building_cells = Vec::new();
    let mut unit_cells = Vec::new();
    for (index, (code, kind, name, portrait, cell)) in sites.into_iter().enumerate() {
        assert_eq!(code, index);
        building_cells.push(cell);
        building_kinds.push_str(&format!("{kind},"));
        assert!(kind.bytes().all(|c| c.is_ascii_alphanumeric()));
        building_names.push_str(&format!("Self::{kind} => Some(({name:?}, {portrait:?})),"));
        if let Some(id) = portrait {
            building_ids.push_str(&format!("($kind::{kind}, {id}),"));
        }
    }
    let mut kinds = String::new();
    let mut bindings = String::new();
    let mut stats = String::new();
    let mut upkeep = Vec::new();
    let mut classes = Vec::new();
    let mut entries = String::new();
    let mut trainers = String::new();
    let mut combat = String::new();
    let mut poses = String::new();
    let mut queues = BTreeMap::<String, BTreeMap<usize, String>>::new();
    for (index, row) in rows.into_iter().enumerate() {
        let (
            code,
            kind,
            name,
            portrait,
            tree,
            object,
            locations,
            damage,
            (hp, attack, melee, pierce),
            (period, speed),
            [range, min, los],
            training,
            actions,
            class,
            cell,
        ) = row;
        unit_cells.push(cell);
        assert_eq!(index, code, "unexpected wire position for {kind}");
        assert!(!name.is_empty() && kind.bytes().all(|c| c.is_ascii_alphanumeric()));
        assert!(matches!(damage.as_str(), "Melee" | "Pierce"));
        kinds.push_str(&format!("{kind},"));
        if let Some(id) = tree {
            bindings.push_str(&format!("($unit::{kind}, {id}),"));
        }
        if let Some(id) = object {
            stats.push_str(&format!("$unit::{kind} => {id},"));
        }
        if let Some(actions) = actions {
            for action in &actions {
                assert!(action.bytes().all(|c| c.is_ascii_alphanumeric()));
            }
            let [idle, walk, attack_pose, death] = actions;
            poses.push_str(&format!("UnitKind::{kind} => Some([Pose::{idle}, Pose::{walk}, Pose::{attack_pose}, Pose::{death}]),"));
        }
        let mut sites = String::new();
        let mut places = String::new();
        for (building, slot) in locations {
            let seconds = training.ok_or("a producer requires training terms")?[4];
            sites.push_str(&format!("TrainingSite {{ building: BuildingKind::{building}, seconds: {seconds}, required: None }},"));
            assert!(building.bytes().all(|c| c.is_ascii_alphanumeric()));
            places.push_str(&format!("BuildingKind::{building},"));
            let queue = queues.entry(building).or_default();
            assert!(
                queue.insert(slot, kind.clone()).is_none(),
                "duplicate slot for {kind}"
            );
        }
        let cost =
            training.map(|[food, wood, gold, stone, seconds]| (food, wood, gold, stone, seconds));
        trainers.push_str(&format!("UnitKind::{kind} => Some(&[{places}]),"));
        entries.push_str(&format!(
            "UnitKind::{kind} => Some(({name:?}, {portrait:?}, &[{sites}] as &[TrainingSite])),"
        ));
        classes.push(class);
        // Food per minute is total base price / 30, nearest with ties down.
        // Unpriced units cost one. UnitKind applies exemptions.
        upkeep.push(cost.map_or(1, |(food, wood, gold, stone, _)| {
            ((food + wood + gold + stone + 14) / 30).max(1)
        }));
        combat.push_str(&format!(
            "record(UnitKind::{kind}, DamageKind::{damage}, ({hp},{attack},{melee},{pierce}),
            ({period},{speed:?}), ({range},{min},{los}), {cost:?}),"
        ));
    }
    let mut menus = String::new();
    let mut producers = String::new();
    for (building, queue) in queues {
        let mut units = String::new();
        for (index, (position, kind)) in queue.into_iter().enumerate() {
            assert_eq!(index, position, "missing position in {building}");
            units.push_str(&format!("UnitKind::{kind},"));
        }
        producers.push_str(&format!("BuildingKind::{building} => &[{units}],"));
        menus.push_str(&format!("({building}) => {{ &[{units}] }};\n"));
    }
    let slots = |domain: &str, count: usize| {
        (0..count)
            .map(|i| format!("Imported{domain}{i:03},"))
            .collect::<String>()
    };
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing output directory")?);
    let mut art = AnimalArt::default();
    let animals = wildlife(&output, &mut art)?;
    let AnimalArt {
        additional,
        flags,
        bindings: animal_bindings,
        clips,
        decay,
        neutral,
    } = art;
    let other_buildings = slots("", 16);
    let land = slots("Land", 320);
    let naval = slots("Naval", 24);
    let generated = format!(
        r#"
#[doc(hidden)]
#[macro_export]
macro_rules! unit_roster {{
    (animal_flags) => {{ &[{flags}] }};
    (additional_poses $callback:ident) => {{ $callback!({additional}); }};
    (animal_bindings $callback:ident) => {{ $callback!({animal_bindings}); }};
    (animal_clips $callback:ident) => {{ $callback!([{clips}] [{decay}] [{neutral}]); }};
    (animals [$($callback:tt)+] [$($args:tt)*]) => {{ $($callback)+!($($args)* [{animals}]); }};
    (kinds [$($callback:tt)+] [$($args:tt)*]) => {{
        $($callback)+!($($args)* [{kinds}] [{land}] [{naval}]);
    }};
    (building_kinds [$($callback:tt)+] [$($args:tt)*]) => {{
        $($callback)+!($($args)* [{building_kinds}] [{other_buildings}]);
    }};
    (buildings $kind:ident) => {{ &[{building_ids}] }};
    (identity $kind:ident) => {{ match $kind {{ {building_names} _ => None }} }};
    (bindings $unit:ident) => {{ &[{bindings}] }};
    (stats $unit:ident $kind:ident $id:ident) => {{ match $kind {{ {stats} _ => $id }} }};
    (poses $kind:ident) => {{ match $kind {{ {poses} _ => None }} }};
    (trainers $kind:ident) => {{ match $kind {{ {trainers} _ => None }} }};
    (queue $building:ident) => {{ match $building {{ {producers} _ => &[] }} }};
    (upkeep) => {{ {upkeep:?} }};
    (entry $kind:ident) => {{ match $kind {{ {entries} _ => None }} }};
    (building_cells) => {{ {building_cells:?} }};
    (unit_cells) => {{ {unit_cells:?} }};
    (classes) => {{ {classes:?} }};
    (combat) => {{ [{combat}] }};
    {menus}
}}
"#
    );
    fs::write(output.join("roster.rs"), generated)?;
    classes_table(&output)?;
    titles(&output)?;
    Ok(())
}

/// Manager titles per civilisation: the browser's data file, resolved to one row per civilisation.
fn titles(output: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let path = "../../web/interface/hierarchy/titles.js";
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path)?;
    let (_, data) = source
        .split_once("export default ")
        .ok_or("missing titles")?;
    let table: serde_json::Value = serde_json::from_str(
        data.trim_end()
            .strip_suffix(';')
            .ok_or("missing terminator")?,
    )?;
    let words = |value: &serde_json::Value| -> Result<Vec<String>, Box<dyn Error>> {
        value
            .as_array()
            .ok_or("titles are arrays")?
            .iter()
            .map(|word| Ok(word.as_str().ok_or("title is text")?.to_owned()))
            .collect()
    };
    let roles = words(&table["roles"])?;
    let generic = words(&table["generic"])?;
    assert_eq!(roles.len(), generic.len(), "one generic title per role");
    let civs = table["civs"].as_object().ok_or("civs")?;
    let mut names: Vec<_> = civs.keys().collect();
    names.sort();
    let mut rows = String::new();
    for name in names {
        let entry = &civs[name];
        let group = entry["group"].as_str().ok_or("civilisation group")?;
        let mut row = words(&table["groups"][group])?;
        assert_eq!(row.len(), roles.len(), "group {group} names every role");
        for (index, role) in roles.iter().enumerate() {
            if let Some(title) = entry[role.as_str()].as_str() {
                row[index] = title.to_owned();
            }
        }
        rows.push_str(&format!("({name:?}, {group:?}, {row:?}),\n"));
    }
    let generated = format!(
        "pub const TITLE_ROLES: [&str; {n}] = {roles:?};\npub const GENERIC_TITLES: [&str; {n}] = {generic:?};\npub static CIV_TITLES: &[(&str, &str, [&str; {n}])] = &[\n{rows}];\n",
        n = roles.len()
    );
    fs::write(output.join("titles.rs"), generated)?;
    Ok(())
}

fn classes_table(output: &std::path::Path) -> Result<(), Box<dyn Error>> {
    let path = "../../web/interface/menu/classes.js";
    println!("cargo:rerun-if-changed={path}");
    let file = fs::read_to_string(path)?;
    let data = file
        .split_once("export default ")
        .ok_or("missing classes")?
        .1;
    let rows: Vec<(String, String, Vec<i16>)> = serde_json::from_str(
        data.trim_end()
            .strip_suffix(';')
            .ok_or("missing terminator")?,
    )?;
    let mut arms = String::new();
    let mut labels = String::new();
    let mut order = String::new();
    for (index, (name, label, values)) in rows.into_iter().enumerate() {
        assert!(name.bytes().all(|c| c.is_ascii_alphanumeric()));
        for code in values {
            arms.push_str(&format!("{code} => Self::{name},"));
        }
        labels.push_str(&format!("Self::{name} => {label:?},"));
        order.push_str(&format!("Self::{name} => {index},"));
    }
    fs::write(
        output.join("class.rs"),
        format!(
            r#"
        impl UnitClass {{
            pub const fn from_dat(class: i16) -> Self {{
                match class {{ {arms} _ => Self::Other }}
            }}
            pub const fn menu_order(self) -> usize {{
                match self {{ {order} }}
            }}
            pub const fn label(self) -> &'static str {{
                match self {{ {labels} }}
            }}
        }}
    "#
        ),
    )?;
    Ok(())
}

fn wildlife(output: &std::path::Path, art: &mut AnimalArt) -> Result<String, Box<dyn Error>> {
    let path = "../../web/interface/menu/roster/animals.js";
    println!("cargo:rerun-if-changed={path}");
    let file = fs::read_to_string(path)?;
    let data = file
        .split_once("export default ")
        .ok_or("missing animals")?
        .1;
    type Animal = (String, String, u16, String);
    let rows: Vec<Animal> = serde_json::from_str(
        data.trim_end()
            .strip_suffix(';')
            .ok_or("missing terminator")?,
    )?;
    let count = rows.len();
    let mut ids = std::collections::BTreeSet::new();
    let mut kinds = String::new();
    let mut all = String::new();
    let mut rules = String::new();
    for (kind, name, id, role) in rows {
        let (class, food) = match role.as_str() {
            "livestock" => (58, 100),
            "game" => (9, 140),
            "ambient" => (9, 0),
            "quarry" => (10, 340),
            "predator" => (10, 0),
            _ => return Err("unknown animal role".into()),
        };
        assert!(ids.insert(id) && kind.bytes().all(|c| c.is_ascii_alphanumeric()));
        kinds.push_str(&format!("{kind},"));
        art.push(
            &kind,
            id,
            class,
            food,
            matches!(kind.as_str(), "Sheep" | "Deer" | "Wolf" | "Boar"),
        );
        all.push_str(&format!("Self::{kind},"));
        rules.push_str(&format!(
            "WildlifeRules::for_species(AnimalKind::{kind}, {name:?}, {id}, {class}, {food}),"
        ));
    }
    fs::write(output.join("wildlife.rs"), format!(
        "#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize)]
         #[repr(u8)] pub enum AnimalKind {{ {kinds} }}
         impl AnimalKind {{ pub const ALL: [Self; {count}] = [{all}]; }}
         pub const WILDLIFE_RULES: [WildlifeRules; {count}] = [{rules}];"
    ))?;
    Ok(kinds)
}

// Preserve the established semantic positions among the military poses.
// Every species, including the four with named slots there, uses this binding.
#[derive(Default)]
struct AnimalArt {
    additional: String,
    flags: String,
    bindings: String,
    clips: String,
    decay: String,
    neutral: String,
}

impl AnimalArt {
    fn push(&mut self, kind: &str, id: u16, class: u8, food: u16, named: bool) {
        let mut action = |pose: &str, action: &str, neutral: bool| {
            let prefix = if neutral { "Neutral" } else { "" };
            let name = format!("{prefix}{kind}{pose}");
            if !named {
                let unowned = class != 58 || neutral;
                let dead = matches!(action, "Death" | "Decay");
                self.flags.push_str(&format!("({unowned}, {dead}),"));
                self.additional.push_str(&format!("{name},"));
            }
            self.bindings
                .push_str(&format!("({name}, {id}, {action}),"));
            if neutral {
                self.neutral.push_str(&format!("{name},"));
            }
            name
        };
        let idle = action("Stand", "Idle", false);
        let walk = action("Walk", "Walk", false);
        let run = if class == 10 && food == 0 {
            action("Run", "Run", false)
        } else {
            walk.clone()
        };
        let attack = if class == 10 {
            action("Attack", "Attack", false)
        } else {
            idle.clone()
        };
        let die = action("Die", "Death", false);
        let decay = action("Decay", "Decay", false);
        self.decay.push_str(&format!("({die}, {decay}),"));
        let neutral = if class == 58 {
            let stand = action("Stand", "Idle", true);
            let walk = action("Walk", "Walk", true);
            let death = action("Die", "Death", true);
            let decay = action("Decay", "Decay", true);
            self.decay.push_str(&format!("({death}, {decay}),"));
            format!("{stand}, {walk}, {death}")
        } else {
            format!("{idle}, {walk}, {die}")
        };
        self.clips.push_str(&format!(
            "[{idle}, {walk}, {run}, {attack}, {die}, {neutral}],"
        ));
    }
}
