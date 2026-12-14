use super::*;

/// Joins the slot `slot_token` belongs to. `decision_hz` is how many decision
/// points per game second the bot gets (the game runs 20 ticks a second);
/// `view_padding` and `view_size` bound the map window the server describes.
#[pyfunction]
#[pyo3(signature = (url, slot_token, decision_hz=2.0, view_padding=28, view_size=128, fetch_terrain=true, orders_per_second=90))]
pub fn connect(
    py: Python<'_>,
    url: String,
    slot_token: String,
    decision_hz: f32,
    view_padding: i32,
    view_size: i32,
    fetch_terrain: bool,
    orders_per_second: usize,
) -> PyResult<Client> {
    let options = ConnectOptions {
        decision_hz,
        view: ViewPolicy::Follow {
            padding: view_padding,
            max_side: view_size,
        },
        fetch_terrain,
        orders_per_second: orders_per_second.max(1),
        ..ConnectOptions::default()
    };
    let rt = runtime()?;
    let client = py
        .allow_threads(move || rt.block_on(aoe_sdk::Client::connect(&url, &slot_token, options)))
        .map_err(error)?;
    Ok(Client {
        inner: Arc::new(client),
    })
}
