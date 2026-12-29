//! Number and text formats shared by the page and the event descriptions.

/// `9.70G`, `97.0M`, `970k`, `970`: three significant digits.
pub(crate) fn si(value: f64) -> String {
    let (scaled, unit) = [(1e9, "G"), (1e6, "M"), (1e3, "k")]
        .into_iter()
        .find(|(size, _)| value.abs() >= *size)
        .map_or((value, ""), |(size, unit)| (value / size, unit));
    let decimals = match scaled.abs() {
        v if v >= 100.0 || unit.is_empty() => 0,
        v if v >= 10.0 => 1,
        _ => 2,
    };
    format!("{scaled:.decimals$}{unit}")
}

/// `1,045,308`.
pub(crate) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `+1.2%`, `−3.4%` (a true minus sign), `0.0%`.
pub(crate) fn signed(percent: f64) -> String {
    let rounded = (percent * 10.0).round() / 10.0;
    match rounded {
        v if v > 0.0 => format!("+{v:.1}%"),
        v if v < 0.0 => format!("−{:.1}%", -v),
        _ => "0.0%".to_owned(),
    }
}

/// Text safe inside HTML, attribute values included.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
