//! Private graphic bindings for the civilisation asset category.
mod codec;

/// Covers the shared unit clips plus distinct DAT building states across all civs.
/// The streamed pack still enforces its separate frame and byte limits. A scene names an
/// animation in 13 bits, after the stock actors.
pub const MAX_SOURCES: usize = 8192 - super::units::SPRITES.len();
pub const MAX_CATALOGUE_BYTES: usize = 2 * 1024 * 1024;
pub const CATALOGUE_FILE: &str = "catalogue.bin";
const MAX_BINDINGS: usize = 128 * 256;

#[derive(Default, Debug)]
pub struct CivilisationArt {
    pub dat_blake3: String,
    pub animations: Vec<NativeAnimation>,
    pub units: Vec<UnitArt>,
    pub buildings: Vec<BuildingArt>,
    pub projectiles: Vec<ProjectileArt>,
    pub launchers: Vec<Launcher>,
}

#[derive(Clone, Copy, Debug)]
pub struct NativeAnimation {
    pub id: u16,
    pub frames: u16,
    pub source_frames: u16,
    pub rows: u8,
    pub frame_seconds: f32,
    pub replay_seconds: f32,
    /// Native archive pixels per original 1x pixel, from the SLD variant.
    pub scale: u8,
}

impl NativeAnimation {
    pub fn source(&self) -> String {
        format!("civ/{}", self.id)
    }

    pub fn frame_count(&self) -> u32 {
        u32::from(self.frames) * u32::from(self.rows)
    }

    pub fn phase(&self, seconds: f64, looping: bool) -> u16 {
        let cell = f64::from(self.frame_seconds);
        if cell <= 0.0 || self.frames == 1 {
            return 0;
        }
        let seconds = seconds.max(0.0);
        let duration = self.duration();
        let t = if looping {
            seconds % (duration + f64::from(self.replay_seconds))
        } else {
            seconds
        };
        let raw = ((t / cell).floor() as u16).min(self.source_frames - 1);
        // The last selected cell whose original source phase has started.
        let samples = u32::from(self.frames - 1);
        let original = u32::from(self.source_frames - 1);
        (((u32::from(raw) + 1) * samples).div_ceil(original) - 1).min(samples) as u16
    }

    pub fn source_phase(&self, sample: u16) -> u16 {
        (u32::from(sample) * u32::from(self.source_frames - 1)
            / u32::from((self.frames - 1).max(1))) as u16
    }

    pub fn duration(&self) -> f64 {
        f64::from(self.frame_seconds) * f64::from(self.source_frames)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UnitArt {
    pub civ: u16,
    pub id: u16,
    // Pose references index the catalogue's ordered animation rows.
    pub idle: Option<u16>,
    pub moving: Option<u16>,
    pub working: Option<u16>,
    pub attack: Option<u16>,
    pub death: Option<u16>,
    pub decay: Option<u16>,
}

#[derive(Clone, Debug)]
pub struct BuildingArt {
    pub civ: u16,
    pub id: u16,
    pub idle: Option<u16>,
    pub open: Option<u16>,
    pub construction: Option<u16>,
    pub death: Option<u16>,
    pub rubble: Option<u16>,
    /// Garrison and relic flags, composed at their DAT anchors on the building.
    pub garrison: Option<u16>,
    pub damaged: Vec<DamageArt>,
}

impl BuildingArt {
    pub fn damage(&self, hp: u16, max_hp: u16) -> Option<DamageArt> {
        if max_hp == 0 {
            return None;
        }
        let lost = u32::from(max_hp.saturating_sub(hp)) * 100;
        self.damaged
            .iter()
            .copied()
            .filter(|stage| lost >= u32::from(max_hp) * u32::from(stage.percent))
            .max_by_key(|stage| stage.percent)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DamageArt {
    pub percent: u8,
    pub graphic: u16,
    pub replace: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Launcher {
    pub id: u16,
    pub projectile: u16,
    /// Across and along the firing direction in tiles, then height in metres.
    pub offset: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub struct ProjectileArt {
    /// Alternate animation slot for the Chemistry upgrade, when available.
    pub chemistry: Option<u16>,
    pub id: u16,
    pub art: u16,
    pub arc: f32,
}

impl CivilisationArt {
    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_CATALOGUE_BYTES {
            return Err("civilisation art catalogue exceeds its byte limit");
        }
        let art = codec::decode(bytes).ok_or("invalid civilisation art catalogue")?;
        art.valid()
            .then_some(art)
            .ok_or("invalid civilisation art references")
    }

    pub fn encode(&self) -> Vec<u8> {
        codec::encode(self)
    }

    pub fn valid(&self) -> bool {
        let bound = |count| count <= MAX_BINDINGS;
        let has = |slot| usize::from(slot) < self.animations.len();
        self.dat_blake3.len() == 64
            && self.dat_blake3.bytes().all(|b| b.is_ascii_hexdigit())
            && self.animations.len() <= MAX_SOURCES
            && self.animations.windows(2).all(|a| a[0].id < a[1].id)
            && self.animations.iter().all(|a| {
                a.id != u16::MAX
                    && (1..=128).contains(&a.frames)
                    && a.source_frames >= a.frames
                    && (1..=16).contains(&a.rows)
                    && matches!(a.scale, 1 | 2)
                    && (0.0..=60.0).contains(&a.frame_seconds)
                    && (0.0..=60.0).contains(&a.replay_seconds)
            })
            && bound(self.units.len())
            && self
                .units
                .windows(2)
                .all(|a| (a[0].civ, a[0].id) < (a[1].civ, a[1].id))
            && self.units.iter().all(|u| {
                [u.idle, u.moving, u.working, u.attack, u.death, u.decay]
                    .into_iter()
                    .flatten()
                    .all(has)
            })
            && bound(self.buildings.len())
            && self
                .buildings
                .windows(2)
                .all(|a| (a[0].civ, a[0].id) < (a[1].civ, a[1].id))
            && self.buildings.iter().all(|b| {
                b.damaged.len() <= 32
                    && b.damaged
                        .iter()
                        .all(|stage| stage.percent <= 100 && has(stage.graphic))
                    && [
                        b.idle,
                        b.open,
                        b.construction,
                        b.death,
                        b.rubble,
                        b.garrison,
                    ]
                    .into_iter()
                    .flatten()
                    .all(has)
            })
            && bound(self.launchers.len())
            && self.launchers.windows(2).all(|a| a[0].id < a[1].id)
            && self.launchers.iter().all(|l| {
                l.offset.into_iter().all(|v| (-64.0..=64.0).contains(&v))
                    && self.projectile(l.projectile).is_some()
            })
            && bound(self.projectiles.len())
            && self.projectiles.windows(2).all(|a| a[0].id < a[1].id)
            && self.projectiles.iter().all(|p| {
                (-16.0..=16.0).contains(&p.arc) && has(p.art) && p.chemistry.is_none_or(has)
            })
    }

    pub fn unit(&self, civ: u16, id: u16) -> Option<&UnitArt> {
        self.units
            .binary_search_by_key(&(civ, id), |u| (u.civ, u.id))
            .ok()
            .map(|i| &self.units[i])
    }

    pub fn building(&self, civ: u16, id: u16) -> Option<&BuildingArt> {
        self.buildings
            .binary_search_by_key(&(civ, id), |u| (u.civ, u.id))
            .ok()
            .map(|i| &self.buildings[i])
    }

    pub fn launcher(&self, id: u16) -> Option<Launcher> {
        self.launchers
            .binary_search_by_key(&id, |row| row.id)
            .ok()
            .map(|i| self.launchers[i])
    }

    pub fn projectile(&self, id: u16) -> Option<ProjectileArt> {
        self.projectiles
            .binary_search_by_key(&id, |p| p.id)
            .ok()
            .map(|i| self.projectiles[i])
    }
}

#[cfg(test)]
mod tests;
