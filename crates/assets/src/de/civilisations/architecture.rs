//! Build age-specific DAT assemblies for each playable civilisation.
use super::*;
use crate::dat::de_civ::Graphic;

pub(super) type Root = (u16, [i32; 2]);

pub(super) struct Assemblies<'a> {
    graphics: &'a [Option<Graphic>],
    files: BTreeMap<&'a str, u16>,
    keys: BTreeMap<Vec<Root>, u16>,
    roots: Vec<Vec<Root>>,
}

impl<'a> Assemblies<'a> {
    pub(super) fn new(graphics: &'a [Option<Graphic>]) -> Self {
        let mut files = BTreeMap::new();
        for (id, row) in graphics.iter().enumerate() {
            if let Some(row) = row
                && let Ok(id) = u16::try_from(id)
            {
                files.entry(row.file.as_str()).or_insert(id);
            }
        }
        Self {
            graphics,
            files,
            keys: BTreeMap::new(),
            roots: Vec::new(),
        }
    }

    pub(super) fn roots(&self, id: u16) -> Option<&[Root]> {
        let slot = usize::from(id).checked_sub(self.graphics.len())?;
        self.roots.get(slot).map(Vec::as_slice)
    }

    pub(super) fn building(
        &mut self,
        dat: &Dat<impl AsRef<[u8]>>,
        object: Object,
        unit: &Unit,
    ) -> Result<BuildingArt, Error> {
        let states = unit.building.as_ref().map_or([-1; 6], |b| b.graphics);
        let civ = usize::from(object.civ);
        let root = reference(unit.standing[0]);
        let idle = self.assembled(dat, civ, unit, root)?;
        let open = root.and_then(|id| self.open(id));
        let open = self.assembled(dat, civ, unit, open)?;
        let rubble = reference(unit.dead_unit)
            .map(|dead| dat.unit(civ, usize::from(dead)))
            .transpose()?
            .flatten()
            .and_then(|corpse| reference(corpse.standing[0]))
            .or_else(|| reference(states[3]));
        Ok(BuildingArt {
            civ: object.civ,
            id: object.id,
            idle,
            open,
            construction: reference(states[0]),
            death: reference(unit.dying).or_else(|| reference(states[2])),
            rubble,
            garrison: unit
                .creatable
                .as_ref()
                .and_then(|c| u16::try_from(c.garrison_graphic).ok()),
            damaged: unit
                .damage_graphics
                .iter()
                .filter_map(|&(graphic, threshold, mode)| {
                    Some(DamageArt {
                        percent: u8::try_from(threshold).ok()?,
                        graphic: reference(graphic)?,
                        replace: mode == 2,
                    })
                })
                .collect(),
        })
    }

    fn file(&self, id: u16) -> Option<&str> {
        self.graphics
            .get(usize::from(id))?
            .as_ref()
            .map(|g| g.file.as_str())
    }

    fn open(&self, id: u16) -> Option<u16> {
        let file = self.file(id)?;
        file.contains("_closed")
            .then(|| file.replace("_closed", "_open"))
            .and_then(|file| self.files.get(file.as_str()).copied())
    }

    fn assembled(
        &mut self,
        dat: &Dat<impl AsRef<[u8]>>,
        civ: usize,
        unit: &Unit,
        root: Option<u16>,
    ) -> Result<Option<u16>, Error> {
        let Some(root) = root else { return Ok(None) };
        let Some(building) = &unit.building else {
            return Ok(Some(root));
        };
        if building.annexes.is_empty() {
            return Ok(Some(root));
        }
        let mut ordered = vec![(0.0, (root, [0, 0]))];
        let head = self.file(root).unwrap_or_default();
        self.annexes(
            dat,
            civ,
            &building.annexes,
            Annexes {
                head,
                origin: [0.0; 2],
                seen: BTreeSet::from([unit.id]),
                graphics: &mut ordered,
            },
        )?;
        if ordered.len() == 1 {
            return Ok(Some(root));
        }
        ordered.sort_by(|a, b| a.0.total_cmp(&b.0));
        let key: Vec<_> = ordered.into_iter().map(|(_, graphic)| graphic).collect();
        if let Some(&id) = self.keys.get(&key) {
            return Ok(Some(id));
        }
        let id = u16::try_from(self.graphics.len() + self.roots.len())
            .ok()
            .filter(|&id| id != u16::MAX)
            .ok_or_else(|| invalid("DE architecture", 0, "assembly identity limit"))?;
        self.keys.insert(key.clone(), id);
        self.roots.push(key);
        Ok(Some(id))
    }

    fn annexes(
        &self,
        dat: &Dat<impl AsRef<[u8]>>,
        civ: usize,
        annexes: &[(i16, f32, f32)],
        mut assembly: Annexes<'_>,
    ) -> Result<(), Error> {
        for &(id, ne, se) in annexes {
            let Some(unit) = reference(id)
                .map(|id| dat.unit(civ, usize::from(id)))
                .transpose()?
                .flatten()
            else {
                continue;
            };
            if assembly.seen.len() >= 16
                || !assembly.seen.insert(id)
                || assembly.graphics.len() >= 32
            {
                return Err(invalid("DE architecture", 0, "annex tree bound"));
            }
            let [ne, se] = [assembly.origin[0] + ne, assembly.origin[1] + se];
            if ne.abs() > 64.0 || se.abs() > 64.0 {
                return Err(invalid("DE architecture", 0, "annex offset bound"));
            }
            if let Some(root) = reference(unit.standing[0]) {
                let family = graphic_family(assembly.head, self.file(root).unwrap_or_default());
                let point = if family.is_some() {
                    [0, 0]
                } else {
                    [
                        ((ne + se) * 48.0).round() as i32,
                        ((se - ne) * 24.0).round() as i32,
                    ]
                };
                let variant = family
                    .as_deref()
                    .and_then(|name| self.files.get(name).copied());
                assembly
                    .graphics
                    .push((se - ne, (variant.unwrap_or(root), point)));
            }
            if let Some(building) = &unit.building {
                self.annexes(
                    dat,
                    civ,
                    &building.annexes,
                    Annexes {
                        head: assembly.head,
                        origin: [ne, se],
                        seen: assembly.seen.clone(),
                        graphics: &mut *assembly.graphics,
                    },
                )?;
            }
            assembly.seen.remove(&id);
        }
        Ok(())
    }
}

struct Annexes<'a> {
    head: &'a str,
    origin: [f32; 2],
    seen: BTreeSet<i16>,
    graphics: &'a mut Vec<(f32, Root)>,
}

fn graphic_family(head: &str, part: &str) -> Option<String> {
    let (head, age) = head.split_once("_age")?;
    let (part, suffix) = part.split_once("_age")?;
    // Only sliced pieces of this building share the root hotspot. Independent
    // annexes keep their own art and are offset in Genie tile coordinates.
    if head.split_once('_')?.1.split_once('_')?.1 != part.split_once('_')?.1.split_once('_')?.1 {
        return None;
    }
    Some(format!(
        "{head}_age{}{}",
        age.chars().next()?,
        suffix.get(1..)?
    ))
}

#[path = "architecture/tests.rs"]
#[cfg(test)]
mod tests;
