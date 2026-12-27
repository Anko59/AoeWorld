//! Say at import which native effects the game leaves out.
use super::*;
use aoe_server::civilisations::{CivilisationPack, Dropped, KNOWN, WaitingBonus, unlisted};

/// Hidden bonuses that start neither with the match nor with an age. The pack
/// has no place for them; those it holds as research are looked at there.
pub(super) fn waiting(
    dat: &Dat<impl AsRef<[u8]>>,
    pack: &CivilisationPack,
) -> Result<Vec<WaitingBonus>, Failure> {
    let mut rows = Vec::new();
    for civ in &pack.civilisations {
        let source = dat
            .civs
            .get(usize::from(civ.id))
            .ok_or("missing DAT civilisation")?;
        rows.extend(
            unplaced(
                &dat.techs,
                civ.id as i16,
                &auto_grants(&dat.techs, effect(dat, source.tree_effect)),
            )
            .filter(|id| !civ.research.contains_key(id))
            .filter_map(|id| {
                let effect = effect(dat, dat.techs[usize::from(id)].effect)?;
                Some((civ.id, id, effect.commands.clone()))
            }),
        );
    }
    Ok(rows)
}

pub(super) fn unplaced<'a>(
    techs: &'a [Tech],
    civ: i16,
    grants: &'a BTreeSet<usize>,
) -> impl Iterator<Item = u16> + 'a {
    techs
        .iter()
        .enumerate()
        .filter(move |&(index, tech)| {
            (grants.contains(&index) || (tech.civ == civ && hidden(tech)))
                && game_pack::passive_age(tech).is_none()
        })
        .filter_map(|(index, _)| u16::try_from(index).ok())
}

pub(super) fn report(dat: &Dat<impl AsRef<[u8]>>, pack: &CivilisationPack) -> Result<(), Failure> {
    let dropped = pack.dropped_effects(&waiting(dat, pack)?)?;
    print!("{}", text(&dropped));
    Ok(())
}

pub(super) fn text(dropped: &[Dropped]) -> String {
    let mut text = format!(
        "The game leaves out {} effects of these civilisations:\n",
        dropped.len()
    );
    for row in dropped {
        let technology = row
            .technology
            .map_or(String::new(), |id| format!(", technology {id}"));
        let why = match row.kind {
            None => "nothing in the game it could act on".to_owned(),
            Some(kind) => {
                let reason = KNOWN
                    .iter()
                    .find(|entry| entry.covers(kind))
                    .map_or("NO REASON GIVEN", |entry| entry.reason);
                format!("{kind}: {reason}")
            }
        };
        text += &format!(
            "  {}{technology} {:?}: {why}\n",
            row.civilisation, row.command
        );
    }
    let unlisted = unlisted(dropped);
    if !unlisted.is_empty() {
        text += "The lines above name private game data: pass on only the ones below.\n";
    }
    for (kind, count) in unlisted {
        text += &format!("Not on the reasoned list: {kind} ({count} times)\n");
    }
    text
}
