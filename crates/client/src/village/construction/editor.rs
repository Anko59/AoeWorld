//! The window in which a player lays out war camps. The page keeps the plan it
//! shows; every step on it is asked for here, so that one set of rules decides.
use super::{compound::shape, *};
use aoe_core::{Camp, CampRefusal, CampSite, Camps};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
export function bind_camps(save, kinds) { window.aoeCamps?.bind(save, kinds); }
export function update_camps(names, sites) { window.aoeCamps?.update(names, sites); }
")]
extern "C" {
    fn bind_camps(save: &js_sys::Function, kinds: &js_sys::Function);
    fn update_camps(names: &js_sys::Array, sites: &js_sys::Array);
}

/// The page names a camp's buildings by four numbers each.
fn read(numbers: &[i32]) -> Vec<CampSite> {
    let rows = numbers.chunks_exact(4);
    rows.filter_map(|row| {
        Some(CampSite {
            kind: u8::try_from(row[0]).ok()?,
            at: TileCoord::new(row[1], row[2]),
            turned: row[3] != 0,
        })
    })
    .collect()
}

fn write(sites: &[CampSite]) -> Vec<i32> {
    let rows = sites.iter();
    rows.flat_map(|site| {
        [
            i32::from(site.kind),
            site.at.x,
            site.at.y,
            i32::from(site.turned),
        ]
    })
    .collect()
}

pub(crate) fn sync(client: &mut Client, camps: Camps) {
    let (names, sites) = (js_sys::Array::new(), js_sys::Array::new());
    for camp in &camps.0 {
        names.push(&JsValue::from_str(&camp.name));
        sites.push(&js_sys::Int32Array::from(&write(&camp.sites)[..]).into());
    }
    client.village.camps = camps;
    update_camps(&names, &sites);
}

/// A new world: the page forgets the camps of the last one.
pub(crate) fn clear() {
    update_camps(&js_sys::Array::new(), &js_sys::Array::new());
}

/// Saves the camp at `index`, or takes it away when it has no name. The camps
/// come back from the server once it kept them.
fn save(client: &mut Client, index: u32, name: String, sites: &[i32]) -> bool {
    let camp = (!name.is_empty()).then(|| Camp {
        name,
        sites: read(sites),
    });
    let sound = camp.as_ref().is_none_or(|camp| camp.valid(shape));
    let (true, Ok(index)) = (sound, u8::try_from(index)) else {
        return false;
    };
    let sequence = client.next_sequence;
    let order = Message::CampOrder {
        sequence,
        index,
        camp,
    };
    send(client, order)
}

/// The player's colour, then for every kind by code: its size, its picture
/// along x and along y, and its status. -1 excludes it from camps, 0
/// reserves a place for later and 1 allows placement immediately.
fn kinds(client: &Client) -> Vec<i32> {
    let own = owner(client);
    let [red, green, blue] =
        aoe_rendering::player_colour(own, own, client.team_colour).map(i32::from);
    let mut values = vec![red << 16 | green << 8 | blue];
    let players = &client.village.players;
    let player = players.iter().find(|p| p.player == owner(client));
    let (age, completed) = (
        player.map_or(aoe_protocol::Age::Dark, |p| p.age),
        completed(client),
    );
    for kind in BuildingKind::CODES {
        if shape(kind as u8).is_none() {
            values.extend([0, 0, 0, 0, -1]);
            continue;
        }
        let [side, depth] = compound::size(kind);
        let picture =
            |turned| map::scene::building_picture(owner(client), kind, age, [side, depth], turned);
        let open = building_ui::availability::unlocked(
            kind,
            completed,
            age,
            player.map_or(0, |p| p.researched),
        );
        values.extend([side, depth, picture(false), picture(true), i32::from(open)]);
    }
    values
}

pub(crate) fn install(shared: Rc<RefCell<Client>>) {
    let viewer = shared.clone();
    let known = Closure::<dyn FnMut() -> Vec<i32>>::new(move || kinds(&viewer.borrow()));
    let callback = Closure::<dyn FnMut(u32, String, Vec<i32>) -> bool>::new(
        move |index, name: String, sites: Vec<i32>| {
            save(&mut shared.borrow_mut(), index, name, &sites)
        },
    );
    bind_camps(
        callback.as_ref().unchecked_ref(),
        known.as_ref().unchecked_ref(),
    );
    callback.forget();
    known.forget();
}

/// The game's own war camp with `count` buildings and their houses.
#[wasm_bindgen]
pub fn camp_default(count: usize) -> Vec<i32> {
    // Keep later ages in the plan, but skip buildings absent from this tree
    // before distributing the plots and pairing each with its house.
    let kinds: Vec<_> = compound::CHOICES[0]
        .iter()
        .copied()
        .filter(|&kind| shape(kind as u8).is_some())
        .collect();
    write(&compound::block(&kinds, count.min(100)))
}

/// One step on the plan `sites`: 0 puts down kind, x, y; 1 draws a wall of kind
/// from x, y to x, y; 2 takes away what stands on x, y; 3 moves it by x, y;
/// 4 turns the gate there; 5 turns the whole camp. Answers why it was refused,
/// or 0, and then the plan.
#[wasm_bindgen]
pub fn camp_edit(sites: &[i32], step: u32, values: &[i32]) -> Vec<i32> {
    let mut camp = Camp {
        name: String::new(),
        sites: read(sites),
    };
    let result = edit(&mut camp, step, values);
    let refusal = match result {
        Ok(()) => 0,
        Err(CampRefusal::Kind) => 1,
        Err(CampRefusal::Taken) => 2,
        Err(CampRefusal::TooFar) => 3,
        Err(CampRefusal::Full) => 4,
        Err(CampRefusal::Nothing) => 5,
    };
    let mut answer = vec![refusal];
    answer.extend(write(&camp.sites));
    answer
}

/// The free ground around the building `placed` (kind, x, y, turned) among
/// `sites`: for each gap both its ends in half tiles, its free tiles, and 1
/// where units can walk through.
#[wasm_bindgen]
pub fn camp_gaps(sites: &[i32], placed: &[i32]) -> Vec<i32> {
    let Some(&placed) = read(placed).first() else {
        return Vec::new();
    };
    let solid = |code: u8, rect: TileRect| {
        aoe_simulation::BuildingKind::from_code(code)?.collision_rect(rect, true)
    };
    let gaps = aoe_core::camp_gaps(&read(sites), placed, shape, solid);
    let numbers = gaps.into_iter().flat_map(|gap| {
        let ([x0, y0], [x1, y1]) = (gap.from, gap.to);
        [x0, y0, x1, y1, gap.tiles, i32::from(gap.passes)]
    });
    numbers.collect()
}

fn edit(camp: &mut Camp, step: u32, values: &[i32]) -> Result<(), CampRefusal> {
    let kind = |code: i32| u8::try_from(code).map_err(|_| CampRefusal::Kind);
    match (step, values) {
        (0, &[code, x, y]) => camp.add(kind(code)?, TileCoord::new(x, y), shape),
        (1, &[code, x0, y0, x1, y1]) => {
            let ends = [TileCoord::new(x0, y0), TileCoord::new(x1, y1)];
            camp.add_line(kind(code)?, ends, shape).map(|_| ())
        }
        (2, &[x, y]) => camp
            .take(TileCoord::new(x, y), shape)
            .map(|_| ())
            .ok_or(CampRefusal::Nothing),
        (3, &[x, y, dx, dy]) => camp.shift(TileCoord::new(x, y), TileCoord::new(dx, dy), shape),
        (4, &[x, y]) => camp.turn_gate(TileCoord::new(x, y), shape),
        (5, _) => {
            *camp = camp.turned(shape);
            Ok(())
        }
        _ => Err(CampRefusal::Kind),
    }
}

#[cfg(test)]
mod tests;
