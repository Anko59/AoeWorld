//! Startup rules load from JSON; actor rows must match the compiled DAT catalog.
use aoe_assets::catalog::units::ActorSource;
use aoe_simulation::{
    BrowserContent,
    civilisation::{MAX_NATIVE_ROSTER_BYTES, NativeBrowserContent},
};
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
    let cleared = NATIVE.take().is_some();
    if SEAT.take().is_some() || cleared {
        refresh();
    }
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
        if bytes.is_empty() || bytes.len() > 32_768 {
            return;
        }
        let (words, trailer) = bytes.as_chunks::<4>();
        if !trailer.is_empty() {
            return;
        }
        let words: Vec<_> = words.iter().copied().map(i32::from_le_bytes).collect();
        if let Ok(content) = BrowserContent::decode(&words) {
            SEAT.replace(Some(Arc::new(content)));
            refresh();
            let path = format!("/civilisations/match/native/{world}/{primary}");
            if let Ok(bytes) = crate::game_assets::fetch(&path).await
                && bytes.len() <= MAX_NATIVE_ROSTER_BYTES
                && EXPECTED_SEAT.get() == key
                && let Ok(native) = NativeBrowserContent::decode(&bytes)
            {
                NATIVE.replace(Some(Arc::new(native)));
                refresh();
            }
        }
    });
}

pub(crate) fn clear_civilisation_world() {
    install_civilisation_world(None);
}
pub(crate) fn sprites() -> &'static [ActorSource] {
    get().actors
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
