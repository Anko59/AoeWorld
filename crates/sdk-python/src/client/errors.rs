//! The SDK's Python exceptions, the shared network runtime and the error mapping.
use aoe_sdk::SdkError;
use pyo3::{exceptions::PyException, prelude::*};
use std::sync::OnceLock;
use tokio::runtime::Runtime;

pyo3::create_exception!(_native, AoeError, PyException, "Any SDK failure.");
pyo3::create_exception!(
    _native,
    ConnectionClosed,
    AoeError,
    "The connection to the server ended."
);
pyo3::create_exception!(
    _native,
    Refused,
    AoeError,
    "The server refused the slot token or the request."
);

/// The one network runtime of the process, started on first use.
pub(crate) fn runtime() -> PyResult<&'static Runtime> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .thread_name("aoeworld-net")
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| AoeError::new_err(format!("cannot start the network runtime: {error}")))
}

pub(crate) fn error(error: SdkError) -> PyErr {
    match error {
        SdkError::Closed(reason) => ConnectionClosed::new_err(reason),
        SdkError::Refused { .. } | SdkError::InvalidToken => Refused::new_err(error.to_string()),
        other => AoeError::new_err(other.to_string()),
    }
}
