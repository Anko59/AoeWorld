//! Read before the next draw. Dense probes share a single synchronous readback.
use super::*;

#[wasm_bindgen(inline_js = "
export function webgl_test_pixels(canvas, x, y, width, height) {
    const gl = canvas.getContext('webgl2');
    if (!gl || gl.isContextLost()) throw new Error('WebGL2 test context unavailable');
    const output = new Uint8Array(width * height * 4);
    gl.readPixels(x, canvas.height - y - height, width, height, gl.RGBA, gl.UNSIGNED_BYTE, output);
    const code = gl.getError();
    if (code !== gl.NO_ERROR) throw new Error('WebGL2 test readPixels error ' + code);
    return output;
}
")]
extern "C" {
    #[wasm_bindgen(catch)]
    fn webgl_test_pixels(
        canvas: &HtmlCanvasElement,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, JsValue>;
}

pub(super) fn pixel(canvas: &HtmlCanvasElement, x: u32, y: u32) -> [u8; 4] {
    webgl_test_pixels(canvas, x, y, 1, 1)
        .expect("actual rendered WebGL2 pixel")
        .try_into()
        .unwrap()
}

pub(in crate::game_renderer) fn snapshot(
    canvas: &HtmlCanvasElement,
) -> impl Fn(u32, u32) -> [u8; 4] {
    let (width, height) = (canvas.width(), canvas.height());
    let bytes =
        webgl_test_pixels(canvas, 0, 0, width, height).expect("actual rendered WebGL2 frame");
    move |x, y| {
        assert!(x < width && y < height);
        // WebGL rows start at the bottom. Test probes count down from the top.
        let i = ((height - 1 - y) * width + x) as usize * 4;
        bytes[i..i + 4].try_into().unwrap()
    }
}

pub(super) fn assert_pixel(canvas: &HtmlCanvasElement, x: u32, y: u32, expected: [u8; 4]) {
    check_pixel(pixel(canvas, x, y), x, y, expected);
}

pub(in crate::game_renderer) fn check_pixel(actual: [u8; 4], x: u32, y: u32, expected: [u8; 4]) {
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!(
            actual.abs_diff(expected) <= 1,
            "pixel {x},{y}: channel {actual}, expected {expected}"
        );
    }
}
