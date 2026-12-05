use super::*;
use aoe_core::{CivicGoal, CivicReceiver, TileCoord};
use aoe_protocol::GameplayBuildingState;

#[wasm_bindgen(
    inline_js = "export function civic_site(id, x, y, hz) { window.aoeCivic?.select(id, x, y, hz); } export function civic_bind(callback) { window.aoeCivic?.bind(callback); }"
)]
extern "C" {
    fn civic_site(id: Option<u32>, x: i32, y: i32, tick_hz: u32);
    fn civic_bind(callback: &js_sys::Function);
}

fn headquarters(client: &Client, building: &GameplayBuildingState) -> bool {
    building.player == owner(client)
        && matches!(
            building.kind,
            BuildingKind::TownCenter | BuildingKind::Castle
        )
        && building.construction == ConstructionState::Complete
        && building.hp > 0
}

pub(super) fn present(client: &Client, selected: Option<&GameplayBuildingState>) {
    if let Some(building) = selected.filter(|building| headquarters(client, building)) {
        let at = building.footprint.max;
        civic_site(Some(building.id.0), at.x, at.y, client.config.tick_hz);
    } else {
        civic_site(None, 0, 0, client.config.tick_hz);
    }
}

pub(super) fn install(shared: Rc<RefCell<Client>>) {
    let callback = Closure::<dyn FnMut(u32, i32, i32, u32, i32, i32)>::new(
        move |code, x, y, level, home_x, home_y| {
            let origin = TileCoord::new(home_x, home_y);
            let receiver = match level {
                0 => CivicReceiver::Realm,
                1 => CivicReceiver::Region(origin),
                2 => CivicReceiver::Local(origin),
                _ => return,
            };
            order(
                &mut shared.borrow_mut(),
                code as usize,
                TileCoord::new(x, y),
                receiver,
            );
        },
    );
    civic_bind(callback.as_ref().unchecked_ref());
    callback.forget();
}

fn order(client: &mut Client, code: usize, at: TileCoord, receiver: CivicReceiver) {
    let Some(&goal) = CivicGoal::ALL.get(code) else {
        return;
    };
    let Some(hq) = super::super::production::selected(client)
        .filter(|building| headquarters(client, building))
        .map(|building| building.id)
    else {
        return;
    };
    if (0..client.config.width_tiles).contains(&at.x)
        && (0..client.config.height_tiles).contains(&at.y)
    {
        send(
            client,
            Message::CivicOrder {
                sequence: client.next_sequence,
                headquarters: hq,
                goal,
                at,
                receiver,
            },
        );
    }
}
