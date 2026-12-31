//! Unit record boundaries and fields required for the roster proof.
use super::*;
use crate::dat::Cost;

#[derive(Debug, Serialize)]
pub struct Unit {
    pub id: i16,
    pub kind: u8,
    pub name: String,
    pub language_name: i32,
    pub class: i16,
    pub hp: i16,
    pub los: f32,
    pub footprint: [f32; 2],
    pub blast_defence_level: u8,
    pub garrison: u8,
    pub resource_decay: f32,
    pub resource_storage: [(i16, f32, u8); 3],
    pub enabled: u8,
    pub disabled: u8,
    pub standing: [i16; 2],
    pub dying: i16,
    pub undead: i16,
    pub dead_unit: i16,
    pub icon: i16,
    pub damage_graphics: Vec<(i16, i16, u8)>,
    pub speed: Option<f32>,
    pub walking: Option<[i16; 2]>,
    pub work_rate: Option<f32>,
    pub tasks: Vec<Task>,
    pub shared_tasks: Vec<Task>,
    pub combat: Option<Combat>,
    pub projectile_arc: Option<f32>,
    pub creatable: Option<Creatable>,
    pub building: Option<Building>,
    #[serde(skip)]
    pub sounds: Sounds,
}

/// Wwise event numbers; zero means silent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sounds {
    pub created: u32,
    pub selected: u32,
    /// Replies to an order to attack or work, and to an order to walk.
    pub attack: u32,
    pub moving: u32,
}

#[derive(Debug, Serialize)]
pub struct Combat {
    pub base_armour: i16,
    pub attacks: Vec<(i16, i16)>,
    pub armours: Vec<(i16, i16)>,
    pub range: f32,
    pub blast_radius: f32,
    pub blast_attack_level: u8,
    pub blast_damage: f32,
    pub friendly_fire_damage: f32,
    pub reload: f32,
    pub projectile: i16,
    pub launch_offset: [f32; 3],
    pub accuracy: i16,
    pub release_frame: i16,
    pub min_range: f32,
    pub attack_graphics: [i16; 2],
}

#[derive(Debug, Serialize)]
pub struct Creatable {
    pub costs: [Cost; 3],
    pub locations: Vec<Location>,
    pub garrison_graphic: i32,
    pub charge_projectile: i32,
    pub projectiles: f32,
    pub max_projectiles: u8,
    pub secondary_projectile: i32,
}

#[derive(Debug, Serialize)]
pub struct Building {
    /// Construction, snow, destruction, rubble, researching, research complete.
    pub graphics: [i16; 6],
    pub stack_unit: i16,
    pub required_tech: i16,
    pub annexes: Vec<(i16, f32, f32)>,
    pub transform_unit: i16,
}

#[derive(Debug, Serialize)]
pub struct Task {
    pub id: i16,
    pub action: i16,
    pub class: i16,
    pub unit: i16,
    /// Moving, proceeding, working, carrying.
    pub graphics: [i16; 4],
}

pub(super) fn unit(r: &mut Reader<'_>, slot: usize, keep: bool) -> Result<Unit, Error> {
    let kind = r.u8()?;
    let id = r.i16()?;
    if !matches!(kind, 10 | 15 | 20 | 25 | 30 | 40 | 50 | 60 | 70 | 80 | 90)
        || usize::try_from(id).ok() != Some(slot)
    {
        return Err(r.fail(format!(
            "invalid type {kind} or unit id {id} in slot {slot}"
        )));
    }
    let language_name = r.i32()?;
    r.skip(4)?;
    let class = r.i16()?;
    let standing = [r.i16()?, r.i16()?];
    let dying = r.i16()?;
    let undead = r.i16()?;
    r.skip(1)?;
    let hp = r.i16()?;
    let los = finite(r)?;
    let garrison = r.u8()?;
    let footprint = [finite(r)? * 2.0, finite(r)? * 2.0];
    r.skip(8)?;
    let dead_unit = r.i16()?;
    r.skip(4)?;
    let icon = r.i16()?;
    r.skip(3)?;
    let enabled = r.u8()?;
    let disabled = r.u8()?;
    r.skip(23)?; // placement and terrain restrictions
    let resource_decay = finite(r)?;
    let blast_defence_level = r.u8()?;
    r.skip(50)?; // interaction, editor and scenario trigger fields
    let mut resource_storage = [(-1, 0.0, 0); 3];
    for entry in &mut resource_storage {
        *entry = (r.i16()?, finite(r)?, r.u8()?);
    }
    let n = usize::from(r.u8()?);
    let damage_graphics = if keep {
        (0..n)
            .map(|_| {
                let graphic = r.i16()?;
                let percent = i16::from(r.u8()?);
                r.skip(1)?; // obsolete damage apply mode
                Ok((graphic, percent, r.u8()?))
            })
            .collect::<Result<Vec<_>, Error>>()?
    } else {
        r.skip(n * 5)?;
        Vec::new()
    };
    r.skip(4)?; // legacy sound groups
    let mut sounds = Sounds {
        created: event(r)?,
        ..Sounds::default()
    };
    r.skip(4)?; // damage
    sounds.selected = event(r)?;
    r.skip(6)?; // death, which the dying graphic carries, and legacy fields
    let name = debug(r)?;
    r.skip(4)?; // copy and base identities can differ from slot
    let moving = (20..90).contains(&kind);
    let speed = moving.then(|| finite(r)).transpose()?;
    let walking = (moving && kind >= 30)
        .then(|| {
            let graphics = [r.i16()?, r.i16()?];
            r.skip(37)?;
            Ok::<_, Error>(graphics)
        })
        .transpose()?;
    let mut work_rate = None;
    let mut local_tasks = Vec::new();
    if moving && kind >= 40 {
        r.skip(6)?;
        work_rate = Some(finite(r)?);
        let drops = count16(r, 256, "drop sites")?;
        r.skip(drops * 2 + 1 + 4)?; // swap group and legacy sound groups
        sounds.attack = event(r)?;
        sounds.moving = event(r)?;
        r.skip(1)?; // run pattern
        local_tasks = tasks(r, keep)?;
    }
    let combat = (moving && kind >= 50)
        .then(|| combat(r, keep))
        .transpose()?;
    let projectile_arc = (kind == 60)
        .then(|| {
            r.skip(5)?;
            finite(r)
        })
        .transpose()?;
    let creatable = matches!(kind, 70 | 80)
        .then(|| creatable(r, keep))
        .transpose()?;
    let building = (kind == 80).then(|| building(r, keep)).transpose()?;
    Ok(Unit {
        id,
        kind,
        name,
        language_name,
        class,
        hp,
        los,
        footprint,
        blast_defence_level,
        garrison,
        resource_decay,
        resource_storage,
        enabled,
        disabled,
        standing,
        dying,
        undead,
        dead_unit,
        icon,
        damage_graphics,
        speed,
        walking,
        work_rate,
        tasks: local_tasks,
        shared_tasks: Vec::new(),
        combat,
        projectile_arc,
        creatable,
        building,
        sounds,
    })
}

fn event(r: &mut Reader<'_>) -> Result<u32, Error> {
    Ok(r.i32()?.cast_unsigned())
}

pub(super) fn tasks(r: &mut Reader<'_>, keep: bool) -> Result<Vec<Task>, Error> {
    let n = count16(r, 1024, "unit tasks")?;
    if !keep {
        r.skip(n * 69)?;
        return Ok(Vec::new());
    }
    (0..n)
        .map(|_| {
            r.skip(2)?;
            let id = r.i16()?;
            r.skip(1)?;
            let action = r.i16()?;
            let class = r.i16()?;
            let unit = r.i16()?;
            r.skip(36)?;
            let graphics = [r.i16()?, r.i16()?, r.i16()?, r.i16()?];
            r.skip(14)?;
            Ok(Task {
                id,
                action,
                class,
                unit,
                graphics,
            })
        })
        .collect()
}

fn combat(r: &mut Reader<'_>, keep: bool) -> Result<Combat, Error> {
    let base_armour = r.i16()?;
    let attacks = pairs(r, keep)?;
    let armours = pairs(r, keep)?;
    r.skip(6)?;
    let range = finite(r)?;
    let blast_radius = finite(r)?;
    let reload = finite(r)?;
    let projectile = r.i16()?;
    let accuracy = r.i16()?;
    r.skip(1)?;
    let release_frame = r.i16()?;
    let launch_offset = [finite(r)?, finite(r)?, finite(r)?];
    let blast_attack_level = r.u8()?;
    let min_range = finite(r)?;
    r.skip(4)?;
    let attack = r.i16()?;
    r.skip(12)?; // displayed armour, attack, range and reload
    let blast_damage = finite(r)?;
    r.skip(4)?; // damage reflection
    let friendly_fire_damage = finite(r)?;
    r.skip(6)?; // interrupt frame and garrison firepower
    let alternate = r.i16()?;
    Ok(Combat {
        base_armour,
        attacks,
        armours,
        range,
        blast_radius,
        blast_attack_level,
        blast_damage,
        friendly_fire_damage,
        reload,
        projectile,
        launch_offset,
        accuracy,
        release_frame,
        min_range,
        attack_graphics: [attack, alternate],
    })
}

fn pairs(r: &mut Reader<'_>, keep: bool) -> Result<Vec<(i16, i16)>, Error> {
    let n = count16(r, 256, "attack or armour entries")?;
    if !keep {
        r.skip(n * 4)?;
        return Ok(Vec::new());
    }
    (0..n).map(|_| Ok((r.i16()?, r.i16()?))).collect()
}

fn creatable(r: &mut Reader<'_>, keep: bool) -> Result<Creatable, Error> {
    fn cost(r: &mut Reader<'_>) -> Result<Cost, Error> {
        Ok(Cost {
            resource: r.i16()?,
            amount: r.i16()?,
            enabled: r.i16()?,
        })
    }
    let costs = [cost(r)?, cost(r)?, cost(r)?];
    let n = count16(r, 256, "train locations")?;
    let locations = if keep {
        (0..n)
            .map(|_| {
                Ok(Location {
                    time: r.i16()?,
                    building: r.i16()?,
                    button: r.u8()?,
                    hotkey: r.i32()?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?
    } else {
        r.skip(n * 9)?;
        Vec::new()
    };
    // Rear and flank attack modifiers, creatable type and hero mode precede the
    // building's garrison graphic: the per-architecture flag set.
    r.skip(10)?;
    let garrison_graphic = r.i32()?;
    r.skip(22)?;
    let charge_projectile = r.i32()?;
    r.skip(29)?;
    let projectiles = finite(r)?;
    let max_projectiles = r.u8()?;
    r.skip(12)?;
    let secondary_projectile = r.i32()?;
    r.skip(7)?;
    Ok(Creatable {
        costs,
        locations,
        garrison_graphic,
        charge_projectile,
        projectiles,
        max_projectiles,
        secondary_projectile,
    })
}

fn building(r: &mut Reader<'_>, keep: bool) -> Result<Building, Error> {
    let graphics = [r.i16()?, r.i16()?, r.i16()?, r.i16()?, r.i16()?, r.i16()?];
    r.skip(4)?;
    let stack_unit = r.i16()?;
    r.skip(4)?;
    let required_tech = r.i16()?;
    r.skip(1)?;
    let mut annexes = Vec::new();
    for _ in 0..4 {
        let id = r.i16()?;
        let offset = [finite(r)?, finite(r)?];
        if keep && id >= 0 {
            annexes.push((id, offset[0], offset[1]));
        }
    }
    r.skip(2)?;
    let transform_unit = r.i16()?;
    r.skip(29)?;
    Ok(Building {
        graphics,
        stack_unit,
        required_tech,
        annexes,
        transform_unit,
    })
}
