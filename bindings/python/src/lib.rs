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
//
// `gil_used = true`: pyo3 0.28 and later declare a module safe to run
// without the GIL unless it says otherwise. No test runs the bindings on a
// free-threaded Python, so the module keeps asking for the GIL, as it did
// under pyo3 0.27: such an interpreter turns the GIL on when it imports it.
// It cannot load the abi3 wheels, so this acts in a build from source alone.
#[allow(clippy::used_underscore_items)]
#[pymodule(gil_used = true)]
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
