use super::*;
use crate::playground::game::village::{diplomacy, owner};
use aoe_protocol::{DiplomacySeat, DiplomacyView, DiplomaticStance};

pub(super) fn verify_attackability(client: &mut Client, enemy: PlayerId, point: ScreenPoint) {
    let viewer = owner(client);
    for (stance, attackable, colour) in [
        (DiplomaticStance::Neutral, true, [245, 188, 94]),
        (DiplomaticStance::Ally, false, [92, 218, 180]),
    ] {
        diplomacy::sync(
            client,
            DiplomacyView {
                viewer,
                seats: vec![DiplomacySeat {
                    player: enemy,
                    name: None,
                    stance,
                    offer: aoe_protocol::AllianceOffer::None,
                    truce_seconds: 0,
                }],
                ..Default::default()
            },
        );
        assert_eq!(diplomacy::map_colour(client, enemy, viewer), colour);
        assert_eq!(
            picking::actor(client, point),
            Some((EntityId(1), false, attackable))
        );
    }
}
