#![cfg(not(feature = "diagnostics"))]

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen(inline_js = "
export async function collect_startup_reports(start) {
    const previous = window.aoeClientHealth;
    const reports = [];
    window.aoeClientHealth = { fail: (reason, error) => reports.push([reason, error]) };
    try {
        start();
        await new Promise(resolve => setTimeout(resolve, 0));
        return reports;
    } finally {
        if (previous === undefined) delete window.aoeClientHealth;
        else window.aoeClientHealth = previous;
    }
}
")]
extern "C" {
    fn collect_startup_reports(start: &js_sys::Function) -> js_sys::Promise;
}

#[wasm_bindgen_test]
async fn rust_startup_failure_reaches_browser_health() {
    // The test runner document has no game canvas, so the real Rust startup
    // path returns an error before creating a renderer or connecting.
    let start = Closure::<dyn Fn()>::new(super::start);
    let previous_hook = std::panic::take_hook();
    let reports = JsFuture::from(collect_startup_reports(start.as_ref().unchecked_ref())).await;
    std::panic::set_hook(previous_hook);
    let reports = reports.unwrap().dyn_into::<js_sys::Array>().unwrap();
    assert_eq!(reports.length(), 1);
    let report = reports.get(0).dyn_into::<js_sys::Array>().unwrap();
    assert_eq!(report.get(0).as_string().as_deref(), Some("startup"));
    assert_eq!(report.get(1).as_string().as_deref(), Some("No canvas"));
}
