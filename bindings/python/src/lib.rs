//! Python bindings for the marlin suite: NMEA 0183, AIS and MISB ST 0601 KLV.

#![allow(clippy::needless_pass_by_value)]

use pyo3::prelude::*;

mod ais;
mod envelope;
mod errors;
mod field;
mod klv;
mod nmea;

// The function's name is the extension module's import name, `marlin._core`;
// the `#[pymodule]` expansion is what refers to it.
#[allow(clippy::used_underscore_items)]
#[pymodule]
fn _core(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    errors::register(py, m)?;
    ais::register(py, m)?;
    envelope::register(py, m)?;
    nmea::register(py, m)?;
    field::register(py, m)?;
    klv::register(py, m)?;
    Ok(())
}
