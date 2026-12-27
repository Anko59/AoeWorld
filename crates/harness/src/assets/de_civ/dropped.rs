//! Say at import which native effects the game leaves out.
use super::*;
use aoe_server::civilisations::{CivilisationPack, Dropped, KNOWN, WaitingBonus, unlisted};

/// Hidden bonuses that start neither with the match nor with an age. The pack
/// has no place for them; a hidden technology that it holds because it brings
/// an offered unit is looked at there.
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
        let surveyed = civ.surveyed_technologies()?;
        let lost = unplaced(
            &dat.techs,
            &dat.effects,
            civ.id as i16,
            effect(dat, source.tree_effect),
            effect(dat, source.team_effect),
        );
        for index in lost {
            let id = u16::try_from(index)?;
            let tech = &dat.techs[index];
            if hidden(tech) && surveyed.contains(&id) {
                continue;
            }
            if let Some(effect) = effect(dat, tech.effect) {
                rows.push((civ.id, id, effect.commands.clone()));
            }
        }
    }
    Ok(rows)
}

/// The bonuses of a civilisation that the importer applies nowhere: those with
/// a trigger it does not know, and those that another bonus grants, as it
/// follows the grants of the tree only.
pub(super) fn unplaced(
    techs: &[Tech],
    effects: &[Effect],
    civ: i16,
    tree: Option<&Effect>,
    team: Option<&Effect>,
) -> BTreeSet<usize> {
    let grants = auto_grants(techs, tree);
    let (placed, mut lost): (BTreeSet<_>, BTreeSet<_>) = techs
        .iter()
        .enumerate()
        .filter(|(index, tech)| grants.contains(index) || (tech.civ == civ && hidden(tech)))
        .map(|(index, _)| index)
        .partition(|&index| game_pack::passive_age(&techs[index]).is_some());
    let given_by = |index: usize| effects.get(usize::try_from(techs[index].effect).ok()?);
    let mut pending: Vec<_> = placed
        .iter()
        .chain(&lost)
        .filter_map(|&index| given_by(index))
        .chain(team)
        .collect();
    while let Some(effect) = pending.pop() {
        for index in auto_grants(techs, Some(effect)) {
            if !placed.contains(&index) && lost.insert(index) {
                pending.extend(given_by(index));
            }
        }
    }
    lost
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
