//! Interface icons of every researchable technology, read from the DAT.
use super::*;

/// Every researchable technology icon, from the DAT research table itself.
/// A research is current when some building offers it; the table index is its
/// gameplay ID, the one the technology tree and the effects use.
pub fn technology_icons(bytes: &[u8]) -> Result<Vec<(i16, i16)>, Error> {
    let dat = crate::dat::de_civ::decode_inflated(bytes)?;
    let icons = dat
        .techs
        .iter()
        .enumerate()
        .filter(|(_, tech)| tech.icon >= 0 && !tech.locations.is_empty())
        .map(|(id, tech)| Ok((i16::try_from(id)?, tech.icon)))
        .collect::<Result<Vec<_>, std::num::TryFromIntError>>()
        .map_err(|_| crate::invalid("DE icons", 0, "research index"))?;
    if icons.is_empty() {
        return Err(crate::invalid("DE icons", 0, "no research icons"));
    }
    Ok(icons)
}

pub(super) fn technology_at(bytes: &[u8], id: i16, start: usize) -> Result<Technology, Error> {
    let mut r = Reader::new(bytes, start);
    let requires = (0..6).map(|_| r.i16()).collect::<Result<Vec<_>, _>>()?;
    let cost = (0..3)
        .map(|_| Ok((r.i16()?, r.i16()?, r.u8()?)))
        .collect::<Result<Vec<_>, Error>>()?;
    r.skip(6 + 8)?;
    let effect = r.i16()?;
    r.skip(2)?;
    let icon = r.i16()?;
    r.skip(8)?;
    let name = debug(&mut r)?;
    r.skip(1)?;
    let n = count(&mut r, 16, "research locations")?;
    let locations = (0..n)
        .map(|_| Ok((r.i16()?, r.i16()?, r.u8()?, r.i32()?)))
        .collect::<Result<Vec<_>, Error>>()?;
    if locations.is_empty() || effect < -1 {
        return Err(r.fail("invalid research record"));
    }
    Ok(Technology {
        id,
        offset: start,
        name,
        requires,
        cost,
        effect,
        icon,
        locations,
    })
}
