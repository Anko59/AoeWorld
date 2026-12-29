use super::{Client, general_alone, map, pan};
use crate::playground::game::village::{construction, diplomacy, orders, selection};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, closure::Closure, prelude::wasm_bindgen};

// UI navigation stays bounded and never widens the detailed terrain subscription.
#[wasm_bindgen(inline_js = "
export function overview_active() { return window.aoeNavigation?.overview?.() ?? false; }
export function navigation_frame(state) {
  const output = window.aoeNavigation?.frame(state.subarray(0, 11));
  if (output) state.set(output, 11);
}
export function navigation_present(state) { window.aoeNavigation?.present(state); }
export function navigation_bind(callback) { window.aoeNavigation?.bindOrders?.(callback); }
export function flare_bind(callback) { window.aoeNavigation?.bindFlare?.(callback); }
export function navigation_hits(places) { window.aoeNavigation?.hits?.(places); }
export function navigation_stars(places) { window.aoeNavigation?.stars?.(places); }
export function navigation_report(kind, x, y, label, age) { window.aoeNavigation?.report?.(kind, x, y, label, age); }
export function navigation_fallen(x, y) { window.aoeNavigation?.fallen?.(x, y); }
export function navigation_alerts_world(world) { window.aoeAlertsWorld?.(world); }
export function navigation_alert(id, kind, urgency, role, text, x, y, age) {
  window.aoeAlerts?.({ id, kind, urgency, role: role || null, text, place: { tile: { x, y } } }, age);
}
export function navigation_interrupt(state) {
  const pose = window.aoeNavigation?.strategic?.interrupt();
  if (pose) state.set(pose);
}
export function camera_fragment(state) {
  const values = window.aoeNavigation?.fragment();
  if (values) state.set(values);
}
const presentations = new WeakMap();
export function capture_update(canvas, pending, failed, frame, painted, tick, presented) {
  // A skipped frame still has the preceding picture. A camera stepping a
  // paused game needs to know which update actually reached the canvas.
  if (presented >= 0 && window.aoePresented) window.aoePresented(Number(tick), presented);
  const previous = presentations.get(canvas) ?? [];
  const values = [pending, failed, frame, painted];
  const names = ['data-chunks-pending', 'data-chunks-failed', 'data-frame', 'data-view-painted'];
  for (let index = 0; index < values.length; index++) {
    if (previous[index] !== values[index]) canvas.setAttribute(names[index], String(values[index]));
  }
  presentations.set(canvas, values);
}
export function navigation_map(hash, keepGroups) { window.aoeNavigation?.clearWorld(keepGroups); window.aoeNavigation?.map(hash); }
export function control_group(action, selected, positions) {
  return Uint32Array.from(window.aoeNavigation?.group(action, selected, positions) ?? []);
}
export function groups_update(positions) { window.aoeNavigation?.groupsUpdate(positions); }
export function group_members() { return window.aoeNavigation?.groupMembers() ?? 0; }
export function gameplay_key(event) {
  if (event.type === 'blur') return 6;
  if (event.type === 'keyup') {
    if (event.key === 'Shift' && !event.shiftKey) return 6;
    if (event.key === 'Control' && !event.ctrlKey && !event.shiftKey) return 41;
    return 0;
  }
  if (document.querySelector('dialog[open]') || event.repeat || event.altKey || event.metaKey ||
      (event.target instanceof Element && event.target.closest('input:not([type=button]):not([type=checkbox]):not([type=radio]),textarea,select,[contenteditable]'))) return 0;
  if (event.key === 'Shift') return 44;
  if (/^Digit[0-9]$/.test(event.code)) {
    event.preventDefault();
    return Number(event.code.slice(5)) + (event.ctrlKey ? 20 : event.shiftKey ? 30 : 10);
  }
  if (event.ctrlKey && (event.key === '.' || event.key === ',')) {
    event.preventDefault();
    return event.key === '.' ? 42 : 43;
  }
  if (event.ctrlKey && event.key !== 'Escape') return 0;
  if (window.aoeBuildings?.key(event)) return 0;
  const action = event.key === 'Escape' ? 1 : event.key.toLowerCase() === 'g' ? 2 : event.key === 'Home' ? 3 : event.key.toLowerCase() === 'h' ? 5 : event.key === '.' ? 7 : event.key === ',' ? 8 : 0;
  if (action) event.preventDefault();
  return action;
}
")]
extern "C" {
    fn navigation_frame(state: &mut [f64]);
    fn navigation_present(state: &[f64]);
    fn navigation_bind(callback: &js_sys::Function);
    fn flare_bind(callback: &js_sys::Function);
    fn navigation_interrupt(state: &mut [f64]);
    /// World x and y of each new foreign hit of one tick that no screen shows.
    pub(in super::super) fn navigation_hits(places: &[f64]);
    /// Like `navigation_hits`, for the minimap alone.
    pub(in super::super) fn navigation_stars(places: &[f64]);
    /// A report of the far view: its kind, world x and y and the words for it.
    pub(in super::super) fn navigation_report(kind: &str, x: f64, y: f64, label: &str, age_ms: f64);
    /// One of the viewer's Generals died at this world tile.
    pub(in super::super) fn navigation_fallen(x: f64, y: f64);
    /// The world whose alerts follow; empty when it was reset.
    pub(in super::super) fn navigation_alerts_world(world: &str);
    /// One new hierarchy alert, for the slips and the chronicle: the variant names of its
    /// kind, urgency and role (empty for none), its words, tile and age.
    pub(in super::super) fn navigation_alert(
        id: f64,
        kind: &str,
        urgency: &str,
        role: &str,
        text: &str,
        x: f64,
        y: f64,
        age_ms: f64,
    );
    pub(in super::super) fn overview_active() -> bool;
    pub(in super::super) fn camera_fragment(state: &mut [f64]);
    pub(in super::super) fn capture_update(
        canvas: &web_sys::HtmlCanvasElement,
        pending: usize,
        failed: usize,
        frame: u64,
        painted: bool,
        tick: u64,
        presented: f64,
    );
    fn navigation_map(hash: &[u8], keep_groups: bool);
    pub(super) fn control_group(
        action: u32,
        selected: &[u32],
        positions: &[f64],
    ) -> js_sys::Uint32Array;
    pub(super) fn groups_update(positions: &[f64]);
    pub(in super::super) fn group_members() -> usize;
    pub(super) fn gameplay_key(event: &web_sys::Event) -> u32;
}

pub(super) fn map_changed(hash: Option<[u8; 32]>, keep_groups: bool) {
    let hash = hash.as_ref().map_or(&[][..], |hash| hash.as_slice());
    navigation_map(hash, keep_groups);
}

type Press = dyn FnMut(f64, f64, bool, bool, bool) -> u32;

// Minimap presses enter through this callback, as they happen.
#[inline(never)]
pub(super) fn install(shared: Rc<RefCell<Client>>) {
    let flare_client = shared.clone();
    let flare = Closure::<dyn FnMut(f64, f64)>::new(move |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            diplomacy::signal(&mut flare_client.borrow_mut(), [x, y]);
        }
    });
    flare_bind(flare.as_ref().unchecked_ref());
    flare.forget();
    let callback = Closure::<Press>::new(move |x, y, left, queued, alt| {
        press(&mut shared.borrow_mut(), [x, y], left, queued, alt)
    });
    navigation_bind(callback.as_ref().unchecked_ref());
    callback.forget();
}

/// What the map does with a press: 0 drags or jumps, 1 shows nothing, and 2, 3
/// and 4 ping a move, an attack-move and a patrol. NaN is outside the world.
fn press(client: &mut Client, world: [f64; 2], left: bool, queued: bool, alt: bool) -> u32 {
    let placing = client.village.placement.is_some();
    if client.village.role_order.is_some() {
        if left {
            super::super::village::steward::targeting::confirm(client, world);
        } else {
            orders::cancel_move_mode(client);
        }
        return 1;
    }
    if left {
        if placing || !client.village.move_cursor {
            return 0;
        }
        if selection::commanded(client).is_empty() {
            orders::cancel_move_mode(client);
            return 0;
        }
    } else if placing {
        construction::cancel(client);
        return 1;
    }
    if world.iter().any(|value| value.is_nan()) {
        return 1;
    }
    if !left {
        general_alone(client, alt);
    }
    let ping = if client.village.patrol_move {
        4
    } else if client.village.attack_move {
        3
    } else {
        2
    };
    if orders::at_world(client, world, queued) {
        ping
    } else {
        1
    }
}

pub(super) fn interrupt_reveal(client: &mut Client) {
    let mut pose = [f64::NAN; 3];
    navigation_interrupt(&mut pose);
    if pose.iter().all(|n| n.is_finite()) {
        client.camera.zoom = pose[2].clamp(1.0 / 4096.0, 3.0);
        map::center_on_world(client, [pose[0], pose[1]]);
    }
}

// A restored seat can outlive its scout, or have it inside a building.
pub(in super::super) fn primary_position(client: &Client) -> Option<[f64; 2]> {
    let unit = client.units.get(&client.primary?)?;
    (unit.hp > 0).then(|| super::super::position_of(client, unit))
}

pub(in super::super) fn center_on_primary(client: &mut Client) {
    if let Some(position) = primary_position(client) {
        map::center_on_world(client, position);
    } else {
        orders::focus_town_center(client, false);
    }
}

fn frame_state(client: &Client, delta_ms: f64, pixel_scale: f64) -> [f64; 16] {
    let primary = primary_position(client).unwrap_or([f64::NAN; 2]);
    [
        f64::from(client.config.width_tiles),
        f64::from(client.config.height_tiles),
        client.camera.center[0],
        client.camera.center[1],
        primary[0],
        primary[1],
        client.camera.viewport[0],
        client.camera.viewport[1],
        client.camera.zoom,
        delta_ms,
        pixel_scale,
        0.0,
        0.0,
        f64::NAN,
        f64::NAN,
        f64::NAN,
    ]
}

#[inline(never)]
pub(super) fn frame(client: &mut Client, delta_ms: f64, pixel_scale: f64) {
    let mut input = frame_state(client, delta_ms, pixel_scale);
    navigation_frame(&mut input);
    if input[15].is_finite() {
        client.camera.zoom = input[15].clamp(1.0 / 4096.0, 3.0);
    }
    let destination = [input[13], input[14]];
    if destination.iter().all(|value| value.is_finite()) {
        map::center_on_world(client, destination);
        client.pointer = None;
    }
    let delta = [input[11], input[12]];
    if delta.iter().all(|value| value.is_finite()) && delta != [0.0; 2] {
        pan(client, delta);
    }
}

pub(in super::super) fn present(client: &Client, pixel_scale: f64) {
    // Publish the same final camera used by this frame, after keyboard,
    // minimap and edge panning have all been applied.
    navigation_present(&frame_state(client, 0.0, pixel_scale)[..11]);
}
