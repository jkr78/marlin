//! Python wrappers for `marlin-klv` (MISB ST 0601 KLV).

use std::fmt::Write as _;

use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyModule};
use pyo3::wrap_pyfunction;

use marlin_klv::KlvSplitError as RustKlvSplitError;
use marlin_klv::St0601 as RustSt0601;

use crate::errors::{klv_decode_err, klv_encode_err, klv_split_err, MarlinError};
use crate::field::{field_arg, from_py, repr_properties, to_py, PyFieldState};

/// The length of a key.
const KEY_LEN: usize = marlin_klv::UAS_LS_KEY.len();

/// Mutable MISB ST 0601 local set. Construct with the mandatory `timestamp_us`,
/// assign fields, then `marlin.klv.encode(...)`; or obtain one from
/// `marlin.klv.decode(...)`.
///
/// Every scaled tag is a `FieldState[float]` property in engineering units
/// (`sensor_latitude_deg`, `slant_range_m`, ...): an omitted tag reads
/// `FieldState.NotAvailable()`, the ST 0601 sentinel on a signed tag
/// `FieldState.SenderError(code)`, a known tag with the wrong wire length
/// `FieldState.Invalid(None)` with its bytes kept in `unknown`. A scaled tag
/// or Tag 65 that occurs more than once in one set also reads
/// `FieldState.Invalid(None)`, with every occurrence kept in `unknown`. A
/// setter takes a `FieldState`, a bare number (which becomes
/// `FieldState.Value`) or `None` (`FieldState.NotAvailable()`); nothing is
/// clamped, `encode` rejects a value outside the tag's range.
#[pyclass(name = "St0601", eq, module = "marlin.klv")]
#[derive(Clone, Debug, PartialEq)]
pub struct PySt0601 {
    inner: RustSt0601,
}

/// The `#[pymethods]` block of [`PySt0601`]: the hand-written members plus one
/// `FieldState[float]` property per scaled tag, generated from the list.
macro_rules! st0601_methods {
    ($({ $field:ident, $setter:ident, $doc:literal }),+ $(,)?) => {
        #[pymethods]
        impl PySt0601 {
            #[new]
            #[pyo3(signature = (*, timestamp_us, version = None))]
            fn new(timestamp_us: u64, version: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
                let mut inner = RustSt0601::new(timestamp_us);
                inner.version = field_arg(version)?;
                Ok(Self { inner })
            }

            /// Tag 2: precision timestamp, microseconds since the UNIX epoch
            /// (UTC).
            /// Mandatory: always encoded, always present in a decoded set.
            #[getter]
            fn timestamp_us(&self) -> u64 {
                self.inner.timestamp_us
            }
            #[setter]
            fn set_timestamp_us(&mut self, v: u64) {
                self.inner.timestamp_us = v;
            }

            /// Tag 65: UAS LS document version number, a `FieldState[int]`.
            #[getter]
            fn version(&self, py: Python<'_>) -> PyResult<PyFieldState> {
                to_py(py, self.inner.version)
            }
            #[setter]
            fn set_version(&mut self, v: &Bound<'_, PyAny>) -> PyResult<()> {
                self.inner.version = from_py(v)?;
                Ok(())
            }

            $(
                #[doc = $doc]
                #[getter]
                fn $field(&self, py: Python<'_>) -> PyResult<PyFieldState> {
                    to_py(py, self.inner.$field)
                }
                #[setter]
                fn $setter(&mut self, v: &Bound<'_, PyAny>) -> PyResult<()> {
                    self.inner.$field = from_py(v)?;
                    Ok(())
                }
            )+

            /// Tags the codec does not type, as `(tag, bytes)` in wire order,
            /// plus the bytes of any known tag that arrived with the wrong wire
            /// length, and every occurrence of a scaled tag or of Tag 65 that
            /// occurs more than once in the set. Read-only.
            #[getter]
            fn unknown(&self, py: Python<'_>) -> Vec<(u32, Py<PyAny>)> {
                self.inner
                    .unknown
                    .iter()
                    .map(|(t, v)| (*t, PyBytes::new(py, v).into_any().unbind()))
                    .collect()
            }

            /// A local set has setters, so it compares by what it holds and
            /// has no hash: one that changed inside a `set` would be lost
            /// there.
            #[classattr]
            const __hash__: Option<Py<PyAny>> = None;

            fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
                repr_properties(slf,
                    &["timestamp_us", "version", $(stringify!($field)),+, "unknown"],
                )
            }
        }
    };
}

st0601_methods! {
    { platform_heading_deg, set_platform_heading_deg,
      "Tag 5: platform heading in degrees (0 to 360)." },
    { platform_pitch_deg, set_platform_pitch_deg,
      "Tag 6: platform pitch in degrees (-20 to 20); \
       the sentinel reads `FieldState.SenderError(-32768)`." },
    { platform_roll_deg, set_platform_roll_deg,
      "Tag 7: platform roll in degrees (-50 to 50); \
       the sentinel reads `FieldState.SenderError(-32768)`." },
    { platform_true_airspeed_mps, set_platform_true_airspeed_mps,
      "Tag 8: platform true airspeed in m/s (0 to 255)." },
    { sensor_latitude_deg, set_sensor_latitude_deg,
      "Tag 13: sensor latitude in degrees WGS84 (-90 to 90); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { sensor_longitude_deg, set_sensor_longitude_deg,
      "Tag 14: sensor longitude in degrees WGS84 (-180 to 180); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { sensor_true_altitude_m, set_sensor_true_altitude_m,
      "Tag 15: sensor true altitude in meters MSL (-900 to 19000)." },
    { sensor_horizontal_fov_deg, set_sensor_horizontal_fov_deg,
      "Tag 16: sensor horizontal field of view in degrees (0 to 180)." },
    { sensor_vertical_fov_deg, set_sensor_vertical_fov_deg,
      "Tag 17: sensor vertical field of view in degrees (0 to 180)." },
    { sensor_relative_azimuth_deg, set_sensor_relative_azimuth_deg,
      "Tag 18: sensor relative azimuth in degrees (0 to 360)." },
    { sensor_relative_elevation_deg, set_sensor_relative_elevation_deg,
      "Tag 19: sensor relative elevation in degrees (-180 to 180, negative = below horizon); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { sensor_relative_roll_deg, set_sensor_relative_roll_deg,
      "Tag 20: sensor relative roll in degrees (0 to 360, clockwise from behind the camera)." },
    { slant_range_m, set_slant_range_m,
      "Tag 21: slant range in meters (0 to 5000000)." },
    { target_width_m, set_target_width_m,
      "Tag 22: target width in meters (0 to 10000)." },
    { frame_center_latitude_deg, set_frame_center_latitude_deg,
      "Tag 23: frame center latitude in degrees WGS84 (-90 to 90); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { frame_center_longitude_deg, set_frame_center_longitude_deg,
      "Tag 24: frame center longitude in degrees WGS84 (-180 to 180); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { frame_center_elevation_m, set_frame_center_elevation_m,
      "Tag 25: frame center elevation in meters MSL (-900 to 19000)." },
    { target_location_latitude_deg, set_target_location_latitude_deg,
      "Tag 40: target location latitude in degrees WGS84 (-90 to 90); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { target_location_longitude_deg, set_target_location_longitude_deg,
      "Tag 41: target location longitude in degrees WGS84 (-180 to 180); \
       the sentinel reads `FieldState.SenderError(-2147483648)`." },
    { target_location_elevation_m, set_target_location_elevation_m,
      "Tag 42: target location elevation in meters MSL (-900 to 19000)." },
}

/// Read-only metadata for one typed ST 0601 tag: its wire `number`, the
/// `St0601` field base `name` (e.g. `"sensor_latitude"`), and its engineering
/// `unit` as the token that ends the property name (`"deg"`, `"m"`, `"mps"`,
/// `"us"`, or `None`). For a tag that has a unit, `f"{name}_{unit}"` is the
/// name of its `St0601` property.
#[pyclass(name = "TagInfo", frozen, eq, hash, module = "marlin.klv")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTagInfo {
    #[pyo3(get)]
    number: u32,
    #[pyo3(get)]
    name: String,
    #[pyo3(get)]
    unit: Option<String>,
}

#[pymethods]
impl PyTagInfo {
    fn __repr__(&self) -> String {
        let unit = match &self.unit {
            Some(u) => format!("'{u}'"),
            None => "None".into(),
        };
        format!(
            "TagInfo(number={}, name='{}', unit={unit})",
            self.number, self.name
        )
    }
}

impl From<marlin_klv::TagInfo> for PyTagInfo {
    fn from(t: marlin_klv::TagInfo) -> Self {
        Self {
            number: t.number,
            name: t.name.into(),
            unit: t.unit.map(Into::into),
        }
    }
}

/// One packet of a buffer, as `packets` yields it: the 16-byte key, the outer
/// length, and the value that length covers. The value is not read, so the
/// packet may be of any set, and nothing says that `decode` accepts it.
///
/// `key` is the 16-byte key; it equals `UAS_LS_KEY` for a packet `decode`
/// takes. `value` is the bytes the outer length covers. `bytes` is the whole
/// packet, the input `decode` takes. `offset` is where the packet starts in
/// the buffer given to `packets`.
#[pyclass(name = "Packet", frozen, eq, hash, module = "marlin.klv")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyPacket {
    bytes: Vec<u8>,
    /// Where the value starts in `bytes`.
    value_start: usize,
    offset: usize,
}

#[pymethods]
impl PyPacket {
    #[getter]
    fn key<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        // A packet is never shorter than its key, so the fallback is not reached.
        PyBytes::new(py, self.bytes.get(..KEY_LEN).unwrap_or(&[]))
    }

    #[getter]
    fn value<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        // The value starts inside the packet or at its end, so the fallback is
        // not reached.
        PyBytes::new(py, self.bytes.get(self.value_start..).unwrap_or(&[]))
    }

    #[getter]
    fn bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.bytes)
    }

    #[getter]
    fn offset(&self) -> usize {
        self.offset
    }

    fn __repr__(&self) -> String {
        let mut key = String::with_capacity(2 * KEY_LEN);
        for byte in self.bytes.iter().take(KEY_LEN) {
            // Writing to a `String` cannot fail.
            let _ = write!(key, "{byte:02x}");
        }
        // The key in hex is not what the property `key` returns, so it
        // stands with no `key=` before it, as the length does.
        format!(
            "Packet(offset={}, key {key}, {} bytes)",
            self.offset,
            self.bytes.len()
        )
    }
}

/// The iterator `packets` returns.
#[pyclass(name = "PacketIterator", module = "marlin.klv")]
pub struct PyPacketIterator {
    data: Py<PyBytes>,
    items: std::vec::IntoIter<Result<Span, RustKlvSplitError>>,
    strict: bool,
}

#[pymethods]
impl PyPacketIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<PyPacket> {
        for item in self.items.by_ref() {
            match item {
                Ok(span) => {
                    let data = self.data.as_bytes(py);
                    // The span was cut from this buffer, which `bytes` cannot
                    // change, so the fallback is not reached.
                    let bytes = data.get(span.offset..span.offset + span.len).unwrap_or(&[]);
                    return Ok(PyPacket {
                        bytes: bytes.to_vec(),
                        value_start: span.value_start,
                        offset: span.offset,
                    });
                }
                Err(err) => {
                    let err = klv_split_err(py, &err);
                    if self.strict || !err.is_instance_of::<MarlinError>(py) {
                        return Err(err);
                    }
                    // Lenient: skip the bytes that are not a packet.
                }
            }
        }
        Err(pyo3::exceptions::PyStopIteration::new_err(()))
    }
}

/// Where one packet lies in the buffer of a [`PyPacketIterator`].
struct Span {
    offset: usize,
    len: usize,
    /// Where the value starts, counted from `offset`.
    value_start: usize,
}

/// Every ST 0601 tag the codec decodes into a typed field, in ascending tag
/// order (Tag 2 timestamp and Tag 65 version included; Tag 1 checksum is not).
#[pyfunction]
fn tags() -> Vec<PyTagInfo> {
    marlin_klv::tags().iter().copied().map(Into::into).collect()
}

/// Wire tag number for a field base name (e.g. `"sensor_latitude"`), or `None`.
#[pyfunction]
fn tag_number(name: &str) -> Option<u32> {
    marlin_klv::tag_number(name)
}

/// Field base name for a wire tag number, or `None` if untyped by this codec.
#[pyfunction]
fn tag_name(number: u32) -> Option<String> {
    marlin_klv::tag_name(number).map(Into::into)
}

/// Decode one KLV packet into an `St0601`. `data` is exactly one packet:
/// bytes after the end the outer length declares, a second packet included,
/// raise `KlvDecodeError`. Raises it for a fault only, a structural defect
/// of the packet: in the framing, the Tag 1 checksum, a repeated Tag 1 or
/// Tag 2, or the mandatory Tag 2 timestamp. A field's value never fails the
/// set. A packet with several faults raises one of them, picked by the fault
/// order of the Rust `decode`:
/// <https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors>
#[pyfunction]
fn decode(py: Python<'_>, data: &[u8]) -> PyResult<PySt0601> {
    marlin_klv::decode(data)
        .map(|inner| PySt0601 { inner })
        .map_err(|err| klv_decode_err(py, err))
}

/// Encode an `St0601` into a KLV packet (`bytes`). Raises `KlvEncodeError`
/// for a field in a state the wire cannot carry, or a value outside its tag's
/// range or NaN.
#[pyfunction]
fn encode<'py>(py: Python<'py>, set: &PySt0601) -> PyResult<Bound<'py, PyBytes>> {
    let mut out = Vec::new();
    marlin_klv::encode(&set.inner, &mut out).map_err(|err| klv_encode_err(py, err))?;
    Ok(PyBytes::new(py, &out))
}

/// Cheap Tag 2 peek: return the precision timestamp (microseconds) without
/// verifying the checksum. `None` when Tag 2 is absent. Returns the first
/// Tag 2 and checks nothing after it, so it answers for a set with a second
/// Tag 2, which `decode` refuses. `data` is exactly one packet, as for
/// `decode`. What it raises for is in the Rust doc:
/// <https://docs.rs/marlin-klv/latest/marlin_klv/fn.precision_timestamp_us.html#errors>
#[pyfunction]
fn precision_timestamp_us(py: Python<'_>, data: &[u8]) -> PyResult<Option<u64>> {
    marlin_klv::precision_timestamp_us(data).map_err(|err| klv_decode_err(py, err))
}

/// Split a buffer into its packets: the step before `decode`, which takes
/// exactly one. A PES payload or a file of recorded metadata holds several
/// back to back. Iterate the result for each `Packet`, in the order they lie
/// in `data`.
///
/// It reads the key and the outer length of each packet and no item. So it
/// yields every packet whatever its key, and a packet that fails `decode`
/// does not lose the ones after it: keep the packets whose `key` is
/// `UAS_LS_KEY` and pass each one's `bytes` to `decode`.
///
/// Bytes that cannot be framed as a packet are skipped by lenient iteration,
/// the default, a packet cut short at the end of `data` included. With
/// `strict=True` they raise `KlvSplitError`, which says where they are, and
/// calling `next()` again on the iterator resumes after them. Where each
/// skipped span starts and ends is in the Rust doc:
/// <https://docs.rs/marlin-klv/latest/marlin_klv/fn.packets.html>
#[pyfunction]
#[pyo3(signature = (data, *, strict = false))]
fn packets(data: Bound<'_, PyBytes>, strict: bool) -> PyPacketIterator {
    let items: Vec<_> = marlin_klv::packets(data.as_bytes())
        .map(|item| {
            item.map(|packet| Span {
                offset: packet.offset(),
                len: packet.as_bytes().len(),
                value_start: packet.as_bytes().len() - packet.value().len(),
            })
        })
        .collect();
    PyPacketIterator {
        data: data.unbind(),
        items: items.into_iter(),
        strict,
    }
}

pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = PyModule::new(py, "klv")?;
    m.add_class::<PySt0601>()?;
    m.add_class::<PyTagInfo>()?;
    m.add_class::<PyPacket>()?;
    m.add_class::<PyPacketIterator>()?;
    m.add("UAS_LS_KEY", PyBytes::new(py, &marlin_klv::UAS_LS_KEY))?;
    m.add_function(wrap_pyfunction!(decode, &m)?)?;
    m.add_function(wrap_pyfunction!(encode, &m)?)?;
    m.add_function(wrap_pyfunction!(precision_timestamp_us, &m)?)?;
    m.add_function(wrap_pyfunction!(packets, &m)?)?;
    m.add_function(wrap_pyfunction!(tags, &m)?)?;
    m.add_function(wrap_pyfunction!(tag_number, &m)?)?;
    m.add_function(wrap_pyfunction!(tag_name, &m)?)?;
    parent.add_submodule(&m)?;
    Ok(())
}
