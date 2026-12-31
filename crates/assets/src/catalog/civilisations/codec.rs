//! Little-endian rows. A graphic reference of 65535 denotes a missing pose.
use super::*;

struct Read<'a>(&'a [u8]);

impl Read<'_> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (row, tail) = self.0.split_first_chunk()?;
        self.0 = tail;
        Some(*row)
    }

    fn words<const N: usize, const BYTES: usize>(&mut self) -> Option<[u16; N]> {
        let row = self.array::<BYTES>()?;
        let words: &[[u8; 2]; N] = row.as_chunks::<2>().0.try_into().ok()?;
        Some(words.map(u16::from_le_bytes))
    }

    fn rows<T>(
        &mut self,
        max: usize,
        min_width: usize,
        mut row: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let count = usize::from(u16::from_le_bytes(self.array()?));
        if count > max || count * min_width > self.0.len() {
            return None;
        }
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            rows.push(row(self)?);
        }
        Some(rows)
    }

    fn animation(&mut self) -> Option<NativeAnimation> {
        let [id, frames, source_frames] = self.words::<3, 6>()?;
        let [rows, scale] = self.array()?;
        Some(NativeAnimation {
            id,
            frames,
            source_frames,
            rows,
            scale,
            frame_seconds: f32::from_le_bytes(self.array()?),
            replay_seconds: f32::from_le_bytes(self.array()?),
        })
    }

    fn unit(&mut self) -> Option<UnitArt> {
        let [civ, id, idle, moving, working, attack, death, decay] = self.words::<8, 16>()?;
        Some(UnitArt {
            civ,
            id,
            idle: graphic(idle),
            moving: graphic(moving),
            working: graphic(working),
            attack: graphic(attack),
            death: graphic(death),
            decay: graphic(decay),
        })
    }

    fn building(&mut self) -> Option<BuildingArt> {
        let [civ, id, idle, open, construction, death, rubble, garrison] = self.words::<8, 16>()?;
        let damaged = self.rows(32, 4, |input| {
            let [percent, replace, lo, hi] = input.array()?;
            (replace <= 1).then_some(DamageArt {
                percent,
                graphic: u16::from_le_bytes([lo, hi]),
                replace: replace != 0,
            })
        })?;
        Some(BuildingArt {
            civ,
            id,
            idle: graphic(idle),
            open: graphic(open),
            construction: graphic(construction),
            death: graphic(death),
            rubble: graphic(rubble),
            garrison: graphic(garrison),
            damaged,
        })
    }

    fn projectile(&mut self) -> Option<ProjectileArt> {
        let [id, art, alternate] = self.words::<3, 6>()?;
        let chemistry = graphic(alternate);
        let arc = f32::from_le_bytes(self.array()?);
        Some(ProjectileArt {
            id,
            art,
            chemistry,
            arc,
        })
    }
}

fn graphic(id: u16) -> Option<u16> {
    (id != u16::MAX).then_some(id)
}

pub(super) fn decode(bytes: &[u8]) -> Option<CivilisationArt> {
    let mut input = Read(bytes);
    let digest = input.array::<64>()?;
    let art = CivilisationArt {
        dat_blake3: std::str::from_utf8(&digest).ok()?.to_owned(),
        animations: input.rows(MAX_SOURCES, 16, Read::animation)?,
        units: input.rows(MAX_BINDINGS, 16, Read::unit)?,
        buildings: input.rows(MAX_BINDINGS, 16, Read::building)?,
        projectiles: input.rows(MAX_BINDINGS, 10, Read::projectile)?,
        launchers: input.rows(MAX_BINDINGS, 16, |input| {
            let [id, projectile] = input.words::<2, 4>()?;
            let mut offset = [0.0; 3];
            for v in &mut offset {
                *v = f32::from_le_bytes(input.array()?);
            }
            Some(Launcher {
                id,
                projectile,
                offset,
            })
        })?,
    };
    input.0.is_empty().then_some(art)
}

fn words(bytes: &mut Vec<u8>, words: impl IntoIterator<Item = u16>) {
    for word in words {
        bytes.extend(word.to_le_bytes());
    }
}

pub(super) fn encode(art: &CivilisationArt) -> Vec<u8> {
    let mut bytes = art.dat_blake3.as_bytes().to_vec();
    words(&mut bytes, [art.animations.len() as u16]);
    for row in &art.animations {
        words(&mut bytes, [row.id, row.frames, row.source_frames]);
        bytes.extend([row.rows, row.scale]);
        bytes.extend(row.frame_seconds.to_le_bytes());
        bytes.extend(row.replay_seconds.to_le_bytes());
    }
    words(&mut bytes, [art.units.len() as u16]);
    for row in &art.units {
        words(&mut bytes, [row.civ, row.id]);
        words(
            &mut bytes,
            [
                row.idle,
                row.moving,
                row.working,
                row.attack,
                row.death,
                row.decay,
            ]
            .map(|id| id.unwrap_or(u16::MAX)),
        );
    }
    words(&mut bytes, [art.buildings.len() as u16]);
    for row in &art.buildings {
        words(&mut bytes, [row.civ, row.id]);
        words(
            &mut bytes,
            [
                row.idle,
                row.open,
                row.construction,
                row.death,
                row.rubble,
                row.garrison,
            ]
            .map(|id| id.unwrap_or(u16::MAX)),
        );
        words(&mut bytes, [row.damaged.len() as u16]);
        for stage in &row.damaged {
            bytes.extend([stage.percent, u8::from(stage.replace)]);
            words(&mut bytes, [stage.graphic]);
        }
    }
    words(&mut bytes, [art.projectiles.len() as u16]);
    for row in &art.projectiles {
        words(
            &mut bytes,
            [row.id, row.art, row.chemistry.unwrap_or(u16::MAX)],
        );
        bytes.extend(row.arc.to_le_bytes());
    }
    words(&mut bytes, [art.launchers.len() as u16]);
    for row in &art.launchers {
        words(&mut bytes, [row.id, row.projectile]);
        for v in row.offset {
            bytes.extend(v.to_le_bytes());
        }
    }
    bytes
}
