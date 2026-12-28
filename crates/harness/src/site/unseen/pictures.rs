//! Small silhouettes drawn for the site, in the same order as the scene groups.
pub(super) fn picture(group: usize) -> String {
    let path = match group {
        // Roofs around the town hall
        0 => {
            "M5 38V25L15 17L25 25V38H18V29H12V38ZM24 20V12L34 4L44 12V38H36V26H30V38H27V23ZM46 38V22L53 16L61 23V38H55V29H51V38Z"
        }
        // Columns following a banner
        1 => {
            "M8 38V4H11V6L28 10L11 16V38ZM17 25a4 4 0 1 1 8 0a4 4 0 1 1-8 0M16 38V30H26V38ZM32 21a4 4 0 1 1 8 0a4 4 0 1 1-8 0M31 34V26H41V34ZM47 17a4 4 0 1 1 8 0a4 4 0 1 1-8 0M46 30V22H56V30Z"
        }
        2 => {
            "M9 4L18 6L46 29L51 24L54 27L49 32L56 38L52 42L45 35L40 40L37 37L42 32L11 11ZM55 4L53 11L38 24L33 19L46 6ZM26 21L31 26L22 32L27 37L24 40L19 35L12 42L8 38L15 32L10 27L13 24L18 29Z"
        }
        3 => {
            "M5 39V8H10V13H14V8H19V13H23V8H27V21H37V8H41V13H45V8H50V13H54V8H59V39H38V31A6 6 0 0 0 26 31V39ZM14 19V26H18V19ZM46 19V26H50V19Z"
        }
        4 => "M4 28Q31 34 60 26L49 38H15ZM30 3V27H10ZM33 5L54 25H33Z",
        5 => {
            "M3 11L22 4L42 11L61 4V34L42 41L22 34L3 41ZM21 9L18 10V31L21 30ZM43 15L40 14V35L43 36ZM28 16L35 18L32 27Z"
        }
        _ => {
            "M2 23Q32-11 62 23Q32 57 2 23ZM20 23a12 12 0 1 0 24 0a12 12 0 1 0-24 0M26 23a6 6 0 1 0 12 0a6 6 0 1 0-12 0"
        }
    };
    format!(
        r#"<svg class="scene-art" viewBox="0 0 64 46" aria-hidden="true"><path fill-rule="evenodd" d="{path}"/></svg>"#
    )
}
