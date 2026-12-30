//! Startup rules load from JSON; actor rows must match the compiled DAT catalog.
use aoe_assets::catalog::units::{
    ActorSource,
    wildlife::{AnimalClip, with_clips},
};
use aoe_simulation::{BrowserContent, civilisation::NativeBrowserContent};
use js_sys::{Array, Int32Array, Uint32Array};
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, OnceLock},
};
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

struct Content {
    rules: Arc<BrowserContent>,
    actors: &'static [ActorSource],
}
static CONTENT: OnceLock<Content> = OnceLock::new();
/// The actors with the pack's regional animals, once a pack that has them loads.
static ANIMALS: OnceLock<Vec<ActorSource>> = OnceLock::new();
thread_local! {
    static SEAT: RefCell<Option<Arc<BrowserContent>>> = const { RefCell::new(None) };
    static NATIVE: RefCell<Option<Arc<NativeBrowserContent>>> = const { RefCell::new(None) };
    static EXPECTED_SEAT: Cell<Option<(u64, u32)>> = const { Cell::new(None) };
}

#[wasm_bindgen(module = "/src/game_assets/manifest.js")]
extern "C" {
    fn install_research_tooltips(tooltips: &JsValue);
    fn install_civilisation_world(world: Option<u64>);
    #[wasm_bindgen(catch)]
    fn parse_content(bytes: &[u8], actor_count: usize) -> Result<Array, JsValue>;
}

fn get() -> &'static Content {
    #[cfg(test)]
    CONTENT.get_or_init(|| Content {
        rules: Arc::new(BrowserContent::decode(&aoe_simulation::browser_content()).unwrap()),
        actors: &aoe_assets::catalog::units::SPRITES,
    });
    CONTENT
        .get()
        .expect("game content must load before the scene")
}

pub(crate) fn rules() -> &'static BrowserContent {
    &get().rules
}

pub(crate) fn menu_rules() -> Arc<BrowserContent> {
    SEAT.with_borrow(|seat| seat.as_ref().unwrap_or(&get().rules).clone())
}

use aoe_protocol::UnitKind;

pub(crate) fn training_kinds() -> Vec<UnitKind> {
    menu_rules()
        .training_kinds()
        .filter_map(|kind| UnitKind::from_code(kind as u16))
        .collect()
}

/// Animation, targeting and orders use the same weapon and speed. A unit
/// can belong to another seat or arrive before its catalogue has loaded.
pub(crate) fn combat(kind: UnitKind) -> aoe_simulation::UnitCombat {
    let code = aoe_simulation::UnitKind::CODES[kind as usize];
    SEAT.with_borrow(|seat| {
        seat.as_deref()
            .unwrap_or_else(|| rules())
            .unit(code)
            .map(|row| row.combat)
    })
    .or_else(|| {
        NATIVE.with_borrow(|catalogue| {
            catalogue
                .as_ref()?
                .civilisations()
                .find_map(|seat| seat.unit(code).map(|row| row.combat))
        })
    })
    .unwrap_or_else(|| aoe_simulation::UnitCombat::unbound(code))
}

pub(crate) fn attack(kind: UnitKind) -> u16 {
    combat(kind).attack
}

pub(crate) fn unit_class(kind: UnitKind) -> aoe_core::UnitClass {
    let code = aoe_simulation::UnitKind::CODES[kind as usize];
    let rules = menu_rules();
    if let Some(row) = rules.unit(code) {
        return row.class;
    }
    let dat = native_roster()
        .as_ref()
        .and_then(|native| native.any_class(code));
    code.class(dat)
}

pub(crate) fn current(kind: UnitKind, researched: u128) -> UnitKind {
    let code = aoe_simulation::UnitKind::CODES[kind as usize];
    UnitKind::CODES[menu_rules().current(code, researched) as usize]
}

pub(crate) fn line(kind: UnitKind) -> UnitKind {
    let code = aoe_simulation::UnitKind::CODES[kind as usize];
    UnitKind::CODES[menu_rules().line(code) as usize]
}

pub(super) fn observed_building(
    menu: &BrowserContent,
    code: aoe_simulation::BuildingKind,
) -> aoe_simulation::BrowserBuilding {
    NATIVE.with_borrow(|roster| menu.observed_building(code, roster.as_deref()))
}

pub(crate) fn native_roster() -> Option<Arc<NativeBrowserContent>> {
    NATIVE.with_borrow(Clone::clone)
}

#[cfg(test)]
pub(crate) fn replace_seat_rules(seat: Option<Arc<BrowserContent>>) -> Option<Arc<BrowserContent>> {
    SEAT.replace(seat)
}

#[cfg(test)]
pub(crate) fn replace_native_roster(
    roster: Option<Arc<NativeBrowserContent>>,
) -> Option<Arc<NativeBrowserContent>> {
    NATIVE.replace(roster)
}

pub(crate) fn load_seat(world: u64, primary: u32, refresh: fn()) {
    install_civilisation_world(Some(world));
    let key = Some((world, primary));
    if EXPECTED_SEAT.replace(key) == key {
        return;
    }
    clear_seat(refresh);
    wasm_bindgen_futures::spawn_local(async move {
        let path = format!("/civilisations/match/rules/{world}/{primary}");
        let result = crate::game_assets::fetch(&path).await;
        if EXPECTED_SEAT.get() != key {
            return;
        }
        let Ok(bytes) = result else {
            EXPECTED_SEAT.set(None);
            return;
        };
        if bytes.is_empty() {
            return;
        }
        let path = format!("/civilisations/match/native/{world}/{primary}");
        let roster = crate::game_assets::fetch(&path).await;
        install_seat((world, primary), &bytes, roster.as_deref().ok(), refresh);
    });
}

fn install_seat(key: (u64, u32), rules: &[u8], roster: Option<&[u8]>, refresh: fn()) {
    // The player can enter another world during the second fetch.
    if EXPECTED_SEAT.get() != Some(key) {
        return;
    }
    let Some((menu, native)) = roster
        .filter(|bytes| bytes.len() <= aoe_simulation::civilisation::MAX_NATIVE_ROSTER_BYTES)
        .and_then(|bytes| BrowserContent::decode_seat(rules, bytes).ok())
    else {
        EXPECTED_SEAT.set(None);
        return;
    };
    NATIVE.replace(Some(Arc::new(native)));
    SEAT.replace(Some(Arc::new(menu)));
    refresh();
}

fn clear_seat(refresh: fn()) {
    let cleared = NATIVE.take().is_some();
    if SEAT.take().is_some() || cleared {
        refresh();
    }
}

pub(crate) fn clear_civilisation_world(refresh: fn()) {
    EXPECTED_SEAT.set(None);
    install_civilisation_world(None);
    clear_seat(refresh);
}
pub(crate) fn sprites() -> &'static [ActorSource] {
    ANIMALS.get().map_or(get().actors, Vec::as_slice)
}

pub(crate) fn install_animals(clips: &[AnimalClip]) -> Result<(), JsValue> {
    if !clips.is_empty() && ANIMALS.get().is_none() {
        let _ = ANIMALS.set(with_clips(clips).map_err(JsValue::from_str)?);
    }
    Ok(())
}

pub(crate) async fn load() -> Result<(), JsValue> {
    if CONTENT.get().is_some() {
        return Ok(());
    }
    let bytes = crate::game_assets::fetch("/pkg/content.json").await?;
    let (content, tooltips) = decode(&bytes)?;
    let _ = CONTENT.set(content);
    install_research_tooltips(&tooltips);
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<(Content, JsValue), JsValue> {
    let fields = parse_content(bytes, aoe_assets::catalog::units::SPRITES.len())?;
    let rules = BrowserContent::decode(&Int32Array::new(&fields.get(0)).to_vec())
        .map_err(JsValue::from_str)?;
    let words = Uint32Array::new(&fields.get(1)).to_vec();
    let rows = words.as_chunks::<4>();
    let expected = &aoe_assets::catalog::units::SPRITES;
    if !rows.1.is_empty() || rows.0.len() != expected.len() {
        return Err(JsValue::from_str("Unsupported native actor count"));
    }
    for (row, source) in rows.0.iter().zip(expected) {
        if *row
            != [
                source.id,
                u32::from(source.stride),
                u32::from(source.millis),
                u32::from(source.phases),
            ]
        {
            return Err(JsValue::from_str("Unsupported native actor content"));
        }
    }
    let actors = expected.as_slice();
    Ok((
        Content {
            rules: Arc::new(rules),
            actors,
        },
        fields.get(2),
    ))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::fixture_roster;
