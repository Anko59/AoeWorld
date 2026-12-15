//! Each browser app has its own current bundle; numeric presentation is shared.
#[path = "web/numeric.rs"]
pub(crate) mod numeric;

#[cfg(feature = "diagnostics")]
#[path = "web/lab.rs"]
mod lab;

#[cfg(test)]
mod tests;

#[cfg(not(feature = "diagnostics"))]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
export function report_client_stop(reason, error) {
    const health = window.aoeClientHealth;
    if (!health) return false;
    health.fail(reason, error);
    return true;
}
")]
extern "C" {
    fn report_client_stop(reason: &str, error: &wasm_bindgen::JsValue) -> bool;
}

#[cfg(not(feature = "diagnostics"))]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    // wasm32 panics abort silently; every later callback then traps too.
    // Report the first panic's message and stack, and tell the player.
    std::panic::set_hook(Box::new(|info| {
        let message = info.to_string();
        let stack =
            js_sys::Reflect::get(&js_sys::Error::new("panic"), &"stack".into()).unwrap_or_default();
        web_sys::console::error_2(&format!("AoeWorld client panic: {message}").into(), &stack);
        let stack_text = stack.as_string().unwrap_or_default();
        let first_lines = stack_text.lines().take(5).collect::<Vec<_>>().join("\n");
        let detail = if first_lines.is_empty() {
            message.clone()
        } else {
            format!("{message}\n{first_lines}")
        };
        if report_client_stop("panic", &detail.into()) {
            return;
        }
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        if let Some(status) = document.get_element_by_id("connection") {
            status.set_text_content(Some("Client crashed; reload"));
        }
        // The connection notice is transparent once connected: show the error banner too.
        if let Some(message) = document.get_element_by_id("game-error-message") {
            message.set_text_content(Some(
                "The game client crashed. Reload the page to continue.",
            ));
        }
        if let Some(banner) = document.get_element_by_id("game-error") {
            let _ = banner.remove_attribute("hidden");
        }
    }));
    wasm_bindgen_futures::spawn_local(async {
        let result = async {
            let document = web_sys::window()
                .and_then(|w| w.document())
                .ok_or("No document")?;
            crate::playground::initialize(document).await
        }
        .await;
        if let Err(error) = result {
            if report_client_stop("startup", &error) {
                return;
            }
            if let Some(document) = web_sys::window().and_then(|w| w.document()) {
                if let Some(status) = document.get_element_by_id("connection") {
                    status.set_text_content(Some("Unavailable"));
                }
                if let Some(message) = document.get_element_by_id("unsupported") {
                    message.set_text_content(Some(&format!(
                        "Unable to start AoeWorld: {error:?}. Reload to retry."
                    )));
                }
            }
        }
    });
}
