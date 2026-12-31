use super::{Client, orders};
use aoe_core::{EntityId, MatchChatEntry, PlayerId, TileCoord};
use aoe_protocol::{
    CommandResult, DiplomacyEntry, DiplomacyMessage, DiplomacyNotice, DiplomacyView,
    DiplomaticStance, GameplayClientMessage, ResourceKind,
};
use wasm_bindgen::prelude::*;

mod chat;
pub(crate) mod deals;
pub(in super::super) use chat::install as install_chat;

pub(super) const ALLIED_VICTORY_ACTION: u32 = 28;

#[wasm_bindgen(inline_js = "
export function update_diplomacy(info, names, markets) { window.aoeDiplomacy?.update(info, names, markets); }
export function scoreboard(points) { window.aoeDiplomacy?.scoreboard(points); }
export function diplomacy_log(log) { window.aoeDiplomacy?.log(log); }
export function diplomacy_result(accepted, unmet) { window.aoeDiplomacy?.result(accepted, unmet); }
export function allied_flares(flares, ready) { window.aoeNavigation?.flares?.(flares, ready); }
")]
extern "C" {
    fn update_diplomacy(info: &[u32], names: &js_sys::Array, markets: &[u32]);
    fn scoreboard(points: &[u32]);
    fn diplomacy_log(log: &js_sys::Array);
    fn diplomacy_result(accepted: bool, unmet: bool);
    fn allied_flares(flares: &[f64], ready: bool);
}

#[derive(Default)]
pub(super) struct Diplomacy {
    pub(super) crown: Option<aoe_core::CrownState>,
    deals: (Vec<f64>, Vec<f64>, Vec<f64>),
    pub(super) opponents: Vec<PlayerId>,
    relations: Vec<(PlayerId, DiplomaticStance)>,
    market: Option<EntityId>,
    /// Allied Markets and Docks by position, the only way to name them.
    trade_sites: Vec<(aoe_protocol::BuildingKind, TileCoord)>,
    pending: Option<u64>,
    pending_chat: Option<u64>,
    log: Vec<DiplomacyEntry>,
    chat: Option<Vec<MatchChatEntry>>,
}

/// Only a player the viewer is at war with: neutral and allied seats are not.
pub(crate) fn at_war(client: &Client, player: PlayerId) -> bool {
    player != super::owner(client) && stance(client, player) == DiplomaticStance::Enemy
}

pub(super) fn attackable(client: &Client, player: PlayerId) -> bool {
    player != super::owner(client) && stance(client, player) != DiplomaticStance::Ally
}

/// The allied Market or Dock of `kind` whose centre lies within three tiles of `at`.
pub(super) fn trade_site(
    client: &Client,
    kind: aoe_protocol::BuildingKind,
    at: TileCoord,
) -> Option<TileCoord> {
    client
        .village
        .diplomacy
        .trade_sites
        .iter()
        .filter(|&&(k, tile)| k == kind && (tile.x - at.x).abs() <= 3 && (tile.y - at.y).abs() <= 3)
        .map(|&(_, tile)| tile)
        .min_by_key(|tile| (tile.x - at.x).pow(2) + (tile.y - at.y).pow(2))
}

fn stance(client: &Client, player: PlayerId) -> DiplomaticStance {
    let relations = &client.village.diplomacy.relations;
    relations
        .binary_search_by_key(&player, |&(id, _)| id)
        .map_or(DiplomaticStance::Enemy, |index| relations[index].1)
}

pub(crate) fn map_colour(client: &Client, player: PlayerId, owner: PlayerId) -> [u8; 3] {
    if player != owner {
        match stance(client, player) {
            DiplomaticStance::Ally => return [92, 218, 180],
            DiplomaticStance::Neutral => return [245, 188, 94],
            DiplomaticStance::Enemy => {}
        }
    }
    aoe_rendering::player_colour(player, owner, client.team_colour)
}

pub(crate) fn sync(client: &mut Client, view: DiplomacyView) {
    if !client.watching.spectator {
        deals::sync(client, &view);
    }
    let can_signal = !view.defeated && !view.seats.is_empty();
    client.village.diplomacy.crown = view.crown;
    client.village.diplomacy.market = view.tribute_market;
    // The view holds the Markets of one seat's alliance: a watcher marks none.
    let sites = view.markets.iter().filter(|_| !client.watching.spectator);
    client.village.diplomacy.trade_sites = sites.map(|m| (m.kind, m.tile)).collect();
    let previous = std::mem::take(&mut client.village.diplomacy.relations);
    client.village.diplomacy.opponents.clear();
    // A watcher is nobody here: every realm is named, none is "you", and no
    // stance of the seat whose view it receives colours another.
    let watching = client.watching.spectator;
    let viewer = if watching {
        super::mine(client)
    } else {
        view.viewer
    };
    let names = js_sys::Array::new();
    let mut rows = vec![
        u32::from(viewer.0),
        u32::from(view.tribute_market.is_some()),
        u32::from(view.tribute_fee_permyriad),
        client.config.width_tiles as u32,
        client.config.height_tiles as u32,
        u32::from(view.allied_victory),
        u32::from(!view.defeated),
    ];
    for mut seat in view.seats {
        if watching {
            seat.stance = DiplomaticStance::Enemy;
        }
        if !watching
            && seat.stance == DiplomaticStance::Enemy
            && seat.truce_seconds == 0
            && seat.player != viewer
            && !view
                .scoreboard
                .binary_search_by_key(&seat.player, |r| r.player)
                .is_ok_and(|i| view.scoreboard[i].surrendered)
        {
            client.village.diplomacy.opponents.push(seat.player);
        }
        if seat.stance != DiplomaticStance::Enemy {
            client
                .village
                .diplomacy
                .relations
                .push((seat.player, seat.stance));
        }
        if let Some(name) = seat.name {
            names.push(&JsValue::from_str(&name));
        } else {
            names.push(&JsValue::NULL);
        }
        let [r, g, b] =
            aoe_rendering::player_colour(seat.player, viewer, client.team_colour).map(u32::from);
        let their_stance = view
            .scoreboard
            .binary_search_by_key(&seat.player, |record| record.player)
            .ok()
            .map_or(u32::MAX, |index| {
                view.scoreboard[index].toward_viewer as u32
            });
        rows.extend([
            u32::from(seat.player.0),
            seat.stance as u32,
            their_stance,
            seat.offer as u32,
            r << 16 | g << 8 | b,
        ]);
    }
    if previous != client.village.diplomacy.relations {
        client.village.sites_sent.set(None);
    }
    // Append first contacts after the fixed-width public score roster.
    let met = view.met.iter().filter(|_| !watching);
    rows.extend(met.map(|player| u32::from(player.0)));
    let markets: Vec<_> = view
        .markets
        .into_iter()
        .filter(|market| !watching && market.kind == aoe_protocol::BuildingKind::Market)
        .flat_map(|market| {
            [
                u32::from(market.player.0),
                market.tile.x as u32,
                market.tile.y as u32,
            ]
        })
        .collect();
    update_diplomacy(&rows, &names, &markets);
    // Flares, the log and chat are between the players.
    let flares: Vec<_> = view
        .flares
        .into_iter()
        .filter(|_| !watching)
        .map(|flare| {
            [
                f64::from(flare.player.0),
                f64::from(flare.tile.x),
                f64::from(flare.tile.y),
                flare.expires_at as f64,
            ]
        })
        .collect();
    allied_flares(flares.as_flattened(), can_signal && !watching);
    let points: Vec<_> = view
        .scoreboard
        .into_iter()
        .flat_map(|score| {
            let [military, economy, technology, society] = score.points;
            [
                u32::from(score.player.0),
                u32::from(score.team.0),
                score.toward_viewer as u32,
                u32::from(score.surrendered),
                military,
                economy,
                technology,
                society,
            ]
        })
        .collect();
    scoreboard(&points);
    if !watching && client.village.diplomacy.log != view.log {
        let log = view.log.iter().map(log_row).collect::<js_sys::Array>();
        client.village.diplomacy.log = view.log;
        diplomacy_log(&log);
    }
    if !watching && client.village.diplomacy.chat.as_ref() != Some(&view.chat) {
        chat::update(&view.chat);
        client.village.diplomacy.chat = Some(view.chat);
    }
}

pub(crate) fn clear() {
    update_diplomacy(&[], &js_sys::Array::new(), &[]);
    scoreboard(&[]);
    diplomacy_log(&js_sys::Array::new());
    allied_flares(&[], false);
    chat::update(&[]);
}

pub(in super::super) fn signal(client: &mut Client, [x, y]: [f64; 2]) {
    let message = GameplayClientMessage::AlliedFlareOrder {
        sequence: client.next_sequence,
        tile: TileCoord::new(x.floor() as i32, y.floor() as i32),
    };
    orders::send(client, message);
}

/// Whether the order was the diplomacy panel's, which words its own refusal.
pub(crate) fn acknowledge(client: &mut Client, sequence: u64, result: CommandResult) -> bool {
    if client.village.diplomacy.pending_chat == Some(sequence) {
        client.village.diplomacy.pending_chat = None;
        chat::match_chat_result(
            result == CommandResult::Accepted,
            result == CommandResult::RejectedUnmetRealm,
        );
    }
    if client.village.diplomacy.pending == Some(sequence) {
        client.village.diplomacy.pending = None;
        diplomacy_result(
            result == CommandResult::Accepted,
            result == CommandResult::RejectedUnmetRealm,
        );
        return true;
    }
    false
}

pub(super) fn command(client: &mut Client, action: u32, code: u32, target: u32, amount: u32) {
    if action == ALLIED_VICTORY_ACTION {
        send(
            client,
            GameplayClientMessage::AlliedVictoryOrder {
                sequence: client.next_sequence,
                enabled: code == 1,
            },
        );
        return;
    }
    if action >= 23 {
        if let Some(message) = message_order(client, action, code, target, amount) {
            send(client, message);
        } else {
            diplomacy_result(false, false);
        }
        return;
    }
    let Ok(target) = u16::try_from(target) else {
        return;
    };
    let player = PlayerId(target);
    let sequence = client.next_sequence;
    let message = if action == 21 {
        let Some(&stance) = [
            DiplomaticStance::Enemy,
            DiplomaticStance::Neutral,
            DiplomaticStance::Ally,
        ]
        .get(code as usize) else {
            return;
        };
        GameplayClientMessage::DiplomacyOrder {
            sequence,
            player,
            stance,
        }
    } else {
        let Some(&resource) = [
            ResourceKind::Food,
            ResourceKind::Wood,
            ResourceKind::Gold,
            ResourceKind::Stone,
        ]
        .get(code as usize) else {
            return;
        };
        let Some(market) = client.village.diplomacy.market else {
            diplomacy_result(false, false);
            return;
        };
        GameplayClientMessage::TributeOrder {
            sequence,
            player,
            market,
            resource,
            amount,
        }
    };
    send(client, message);
}

fn send(client: &mut Client, message: GameplayClientMessage) {
    let sequence = client.next_sequence;
    if orders::send(client, message) {
        client.village.diplomacy.pending = Some(sequence);
    } else {
        diplomacy_result(false, false);
    }
}

fn log_row(entry: &DiplomacyEntry) -> JsValue {
    use DiplomacyMessage::*;
    let (kind, detail, extra) = match entry.message {
        RequestStance(stance) => (0, stance as u32, 0),
        RequestTribute { resource, amount } => (1, resource as u32, amount),
        AttackPlayer(player) => (2, u32::from(player.0), 0),
        Defend(at) => (3, at.x as u32, at.y as u32),
        Reply { request, accepted } => (
            if accepted { 4 } else { 5 },
            request as u32,
            (request >> 32) as u32,
        ),
        Notice(DiplomacyNotice::Deal { offer, outcome }) => (16, offer, outcome as u32),
        Conquest(event) => (6, event.kind as u32, event.entity.0),
        Notice(DiplomacyNotice::Challenge) => (7, 0, 0),
        Notice(DiplomacyNotice::AllianceOffered) => (8, 0, 0),
        Notice(DiplomacyNotice::StanceChanged(stance)) => (9, stance as u32, 0),
        Notice(DiplomacyNotice::TributeSent { resource, amount }) => (10, resource as u32, amount),
        HoldOffensive => (11, 0, 0),
    };
    [
        entry.id as u32,
        (entry.id >> 32) as u32,
        u32::from(entry.from.0),
        u32::from(entry.to.0),
        kind,
        detail,
        extra,
    ]
    .into_iter()
    .map(JsValue::from)
    .collect::<js_sys::Array>()
    .into()
}

fn message_order(
    client: &Client,
    action: u32,
    code: u32,
    target: u32,
    amount: u32,
) -> Option<GameplayClientMessage> {
    use DiplomacyMessage::*;
    let (player, message) = if action == 24 {
        let request = u64::from(target) | (u64::from(amount) << 32);
        let entry = client
            .village
            .diplomacy
            .log
            .iter()
            .find(|entry| entry.id == request)?;
        (
            entry.from,
            Reply {
                request,
                accepted: code == 1,
            },
        )
    } else {
        let player = PlayerId(u16::try_from(target).ok()?);
        let message = match code {
            0 => RequestStance(DiplomaticStance::Enemy),
            1 => RequestStance(DiplomaticStance::Neutral),
            2 => RequestStance(DiplomaticStance::Ally),
            3 => AttackPlayer(PlayerId(u16::try_from(amount).ok()?)),
            4 => {
                let [x, y] = client.camera.center;
                Defend(aoe_core::TileCoord::new(x.floor() as i32, y.floor() as i32))
            }
            5..=8 => RequestTribute {
                resource: [
                    ResourceKind::Food,
                    ResourceKind::Wood,
                    ResourceKind::Gold,
                    ResourceKind::Stone,
                ][(code - 5) as usize],
                amount,
            },
            9 => Notice(DiplomacyNotice::Challenge),
            10 => HoldOffensive,
            _ => return None,
        };
        (player, message)
    };
    Some(GameplayClientMessage::DiplomacyMessageOrder {
        sequence: client.next_sequence,
        player,
        message,
    })
}
