//! Python wrappers for `marlin-field`: the decoded-field state.
//!
//! One runtime class, `marlin.field.FieldState`, carries every payload
//! type as an untyped Python object. Its five nested variant classes are
//! the five field states of the Rust `FieldState<T>`; the `kind` strings
//! come from `marlin_field::Kind::name()`, so the two languages share one
//! table.
//!
//! The decoder bindings convert each field-state property with
//! [`to_py`] on the way out and [`from_py`] on the way in.

use pyo3::prelude::*;
use pyo3::types::{PyModule, PyTuple, PyType};
use pyo3::IntoPyObjectExt;

use marlin_field::{FieldState, Invalid, Kind, RawCode};

/// The decoded outcome of one wire field: the field state.
///
/// Not instantiable. One of five variant classes:
/// `FieldState.Value(value)`, `FieldState.AtLeast(bound)`,
/// `FieldState.NotAvailable()`, `FieldState.SenderError(code)` or
/// `FieldState.Invalid(code)`, where `Invalid.code` is `None` for a field
/// with no wire integer. Construct a variant class, and read a field with
/// `isinstance`, `match` on the variant class, or the shared `kind`,
/// `value` and `value_or_bound` properties. Every state is truthy,
/// `FieldState.NotAvailable()` included: test the state, never the object.
#[pyclass(name = "FieldState", frozen, module = "marlin.field")]
#[derive(Debug)]
pub enum PyFieldState {
    /// Variant class `Value`; its docstring is in `variant_doc`.
    #[pyo3(name = "Value")]
    Value {
        /// The decoded value.
        value: Py<PyAny>,
    },
    /// Variant class `AtLeast`; its docstring is in `variant_doc`.
    #[pyo3(name = "AtLeast")]
    AtLeast {
        /// The over-range bound, which is not a value.
        bound: Py<PyAny>,
    },
    /// Variant class `NotAvailable`; its docstring is in `variant_doc`.
    #[pyo3(name = "NotAvailable")]
    NotAvailable {},
    /// Variant class `SenderError`; its docstring is in `variant_doc`.
    #[pyo3(name = "SenderError")]
    SenderError {
        /// The raw code.
        code: i64,
    },
    /// Variant class `Invalid`; its docstring is in `variant_doc`.
    #[pyo3(name = "Invalid")]
    Invalid {
        /// The raw code, or `None` for an unparsable field.
        code: Option<i64>,
    },
}

impl PyFieldState {
    /// The state with the value erased, for the shared `kind` table.
    fn rust_kind(&self) -> Kind {
        match self {
            Self::Value { .. } => Kind::Value,
            Self::AtLeast { .. } => Kind::AtLeast,
            Self::NotAvailable {} => Kind::NotAvailable,
            Self::SenderError { code } => Kind::SenderError(RawCode(*code)),
            Self::Invalid { code: Some(code) } => Kind::Invalid(Invalid::Undefined(RawCode(*code))),
            Self::Invalid { code: None } => Kind::Invalid(Invalid::Unparsable),
        }
    }

    /// The Python name of this state's variant class.
    fn variant_name(&self) -> &'static str {
        match self {
            Self::Value { .. } => "Value",
            Self::AtLeast { .. } => "AtLeast",
            Self::NotAvailable {} => "NotAvailable",
            Self::SenderError { .. } => "SenderError",
            Self::Invalid { .. } => "Invalid",
        }
    }

    /// The docstring of this state's variant class.
    fn variant_doc(&self) -> &'static str {
        match self {
            Self::Value { .. } => "The wire gave the field a meaning and the decoder accepted it.",
            Self::AtLeast { .. } => "Over-range: the true value is at or beyond `bound`.",
            Self::NotAvailable {} => "The sender supplied no value. Not an error.",
            Self::SenderError { .. } => {
                "The sender knows it has no usable value; `code` is the raw code."
            }
            Self::Invalid { .. } => {
                "The decoder could not give the wire field a meaning.\n\n\
                 `code` is the raw code of an undefined number, or `None` when no\n\
                 wire integer could be read."
            }
        }
    }

    /// The payload object, if the state carries one: the value or the
    /// bound.
    fn payload(&self) -> Option<&Py<PyAny>> {
        match self {
            Self::Value { value } => Some(value),
            Self::AtLeast { bound } => Some(bound),
            Self::NotAvailable {} | Self::SenderError { .. } | Self::Invalid { .. } => None,
        }
    }
}

#[pymethods]
impl PyFieldState {
    /// The snake-case state tag: `"value"`, `"at_least"`,
    /// `"not_available"`, `"sender_error"` or `"invalid"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.rust_kind().name()
    }

    /// The value, if the field holds one; `None` in every other state. An
    /// over-range bound is not a value.
    #[getter]
    fn value(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        match self {
            Self::Value { value } => Some(value.clone_ref(py)),
            _ => None,
        }
    }

    /// The value or the over-range bound, if the field holds either;
    /// `None` in every other state.
    #[getter]
    fn value_or_bound(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        self.payload().map(|obj| obj.clone_ref(py))
    }

    fn __eq__(&self, py: Python<'_>, other: &Self) -> PyResult<bool> {
        match (self, other) {
            (Self::Value { value: a }, Self::Value { value: b })
            | (Self::AtLeast { bound: a }, Self::AtLeast { bound: b }) => a.bind(py).eq(b.bind(py)),
            (Self::NotAvailable {}, Self::NotAvailable {}) => Ok(true),
            (Self::SenderError { code: a }, Self::SenderError { code: b }) => Ok(a == b),
            (Self::Invalid { code: a }, Self::Invalid { code: b }) => Ok(a == b),
            _ => Ok(false),
        }
    }

    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let payload = match self {
            Self::Value { value } | Self::AtLeast { bound: value } => value.clone_ref(py),
            Self::NotAvailable {} => py.None(),
            Self::SenderError { code } => code.into_py_any(py)?,
            Self::Invalid { code } => code.into_py_any(py)?,
        };
        PyTuple::new(py, [self.rust_kind().name().into_py_any(py)?, payload])?.hash()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let payload = match self {
            Self::Value { value } | Self::AtLeast { bound: value } => {
                value.bind(py).repr()?.to_string()
            }
            Self::NotAvailable {} => String::new(),
            Self::SenderError { code } | Self::Invalid { code: Some(code) } => code.to_string(),
            Self::Invalid { code: None } => String::from("None"),
        };
        Ok(format!("FieldState.{}({payload})", self.variant_name()))
    }
}

/// Converts a decoded `FieldState<T>` into its Python class, for the
/// getters of the decoder bindings.
pub(crate) fn to_py<'py, T: IntoPyObject<'py>>(
    py: Python<'py>,
    state: FieldState<T>,
) -> PyResult<PyFieldState> {
    Ok(match state {
        FieldState::Value(value) => PyFieldState::Value {
            value: value.into_py_any(py)?,
        },
        FieldState::AtLeast(bound) => PyFieldState::AtLeast {
            bound: bound.into_py_any(py)?,
        },
        FieldState::NotAvailable => PyFieldState::NotAvailable {},
        FieldState::SenderError(RawCode(code)) => PyFieldState::SenderError { code },
        FieldState::Invalid(Invalid::Undefined(RawCode(code))) => {
            PyFieldState::Invalid { code: Some(code) }
        }
        FieldState::Invalid(Invalid::Unparsable) => PyFieldState::Invalid { code: None },
    })
}

/// Coerces a constructor or setter argument into a `FieldState<T>`: a
/// `FieldState` passes through, `None` becomes `NotAvailable`, and any
/// other object becomes `Value`. The payload is extracted to `T` and the
/// extraction error, if any, is raised as is: `TypeError` for an object
/// of the wrong type, `OverflowError` for an integer outside the field's
/// width.
pub(crate) fn from_py<'py, T: FromPyObjectOwned<'py>>(
    obj: &Bound<'py, PyAny>,
) -> PyResult<FieldState<T>> {
    if obj.is_none() {
        return Ok(FieldState::NotAvailable);
    }
    let Ok(state) = obj.cast::<PyFieldState>() else {
        return Ok(FieldState::Value(extract_payload(obj)?));
    };
    Ok(match state.get() {
        PyFieldState::Value { value } => FieldState::Value(extract_payload(value.bind(obj.py()))?),
        PyFieldState::AtLeast { bound } => {
            FieldState::AtLeast(extract_payload(bound.bind(obj.py()))?)
        }
        PyFieldState::NotAvailable {} => FieldState::NotAvailable,
        PyFieldState::SenderError { code } => FieldState::SenderError(RawCode(*code)),
        PyFieldState::Invalid { code: Some(code) } => {
            FieldState::Invalid(Invalid::Undefined(RawCode(*code)))
        }
        PyFieldState::Invalid { code: None } => FieldState::Invalid(Invalid::Unparsable),
    })
}

/// The `repr` of a binding class that prints every property:
/// `Class(name=value, ...)`, the names in the order given.
///
/// Each value is read through Python and printed with its own `repr`, so
/// what a name shows is what the property of that name returns. A name
/// that is no property of the class raises `AttributeError`.
pub(crate) fn repr_properties<T>(obj: &Bound<'_, T>, names: &[&str]) -> PyResult<String> {
    let obj = obj.as_any();
    let mut text = obj.get_type().qualname()?.to_string();
    text.push('(');
    for (position, name) in names.iter().enumerate() {
        if position > 0 {
            text.push_str(", ");
        }
        text.push_str(name);
        text.push('=');
        text.push_str(&obj.getattr(*name)?.repr()?.to_string());
    }
    text.push(')');
    Ok(text)
}

/// The hash of a binding class that compares by what it holds: Python's
/// hash of the tuple of its properties, the names being the list its
/// `__repr__` prints.
///
/// Equal objects hash alike, since equal fields give equal property
/// values and Python hashes equal values alike, `0.0` and `-0.0`
/// included. A property that holds an unhashable object raises
/// `TypeError`, as hashing a tuple of it does.
///
/// An object that holds a NaN has no stable hash: Python hashes a NaN
/// by the identity of the float object, and each read of a property
/// makes a new one. Such an object is unequal to itself, so no equal
/// pair hashes apart.
pub(crate) fn hash_properties<T>(obj: &Bound<'_, T>, names: &[&str]) -> PyResult<isize> {
    let obj = obj.as_any();
    let values = names
        .iter()
        .map(|name| obj.getattr(*name))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(obj.py(), values)?.hash()
}

/// A value as Python's `repr()` prints it, for a `__repr__` that is
/// built in Rust.
pub(crate) fn repr_value<'py>(py: Python<'py>, value: impl IntoPyObject<'py>) -> PyResult<String> {
    Ok(value.into_bound_py_any(py)?.repr()?.to_string())
}

/// A constructor argument for a field-state property: absent or `None`
/// is `NotAvailable`, a `FieldState` passes through, a bare value is
/// `Value`; the payload is extracted to `T` and the extraction error is
/// raised as is.
pub(crate) fn field_arg<'py, T: FromPyObjectOwned<'py>>(
    obj: Option<&Bound<'py, PyAny>>,
) -> PyResult<FieldState<T>> {
    obj.map_or(Ok(FieldState::NotAvailable), from_py)
}

/// A decoded state whose payload is a Rust enum, converted to the
/// binding enum. The Rust enums are `#[non_exhaustive]`, so a variant
/// these bindings do not know is an error, never a fabricated member.
pub(crate) fn enum_state<R, P: TryFrom<R, Error = PyErr>>(
    state: FieldState<R>,
) -> PyResult<FieldState<P>> {
    Ok(match state {
        FieldState::Value(v) => FieldState::Value(P::try_from(v)?),
        FieldState::AtLeast(v) => FieldState::AtLeast(P::try_from(v)?),
        FieldState::NotAvailable => FieldState::NotAvailable,
        FieldState::SenderError(code) => FieldState::SenderError(code),
        FieldState::Invalid(why) => FieldState::Invalid(why),
    })
}

/// The error for an unsupported variant: a Rust enum variant these
/// bindings have no member for. A `RuntimeError`, since it is a bug in the
/// bindings and never a bad value from the caller.
pub(crate) fn unsupported_variant(enum_name: &str, variant: &dyn core::fmt::Debug) -> PyErr {
    pyo3::exceptions::PyRuntimeError::new_err(format!(
        "marlin Python bindings encountered an unsupported {enum_name} variant {variant:?} — bindings need updating"
    ))
}

/// Name the variant classes of a sum-type binding class after their
/// variants and give each its docstring. `variants` pairs each variant
/// name with the docstring of its class.
///
/// `type(x).__name__` is the bare variant name (`Value`), which the
/// dataclass converter keys on, and `__qualname__` is dotted
/// (`FieldState.Value`). The macros of pyo3 0.27 named each variant
/// class after the Rust enum and variant (`PyFieldState_Value`) and gave
/// it no docstring. Those of pyo3 0.30 give it both names themselves,
/// so the two set here are the ones it has, and take its docstring from
/// the doc comment on the Rust variant, which only points at
/// `variants`: `__doc__` is set here in its place.
pub(crate) fn name_and_document_variants(
    base: &Bound<'_, PyType>,
    variants: &[(&str, &str)],
) -> PyResult<()> {
    let base_name = base.name()?;
    for (name, doc) in variants {
        let cls = base.getattr(name)?;
        cls.setattr("__name__", name)?;
        cls.setattr("__qualname__", format!("{base_name}.{name}"))?;
        cls.setattr("__doc__", doc)?;
    }
    Ok(())
}

/// Extracts a payload to the field's Rust type. The extraction error type
/// is only `Into<PyErr>`, not `From`, so `?` needs this adapter.
fn extract_payload<'py, T: FromPyObjectOwned<'py>>(obj: &Bound<'py, PyAny>) -> PyResult<T> {
    obj.extract::<T>().map_err(Into::into)
}

/// Register the `field` submodule on the given parent. Called from `lib.rs`.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = PyModule::new(py, "field")?;
    m.add_class::<PyFieldState>()?;
    let one_of_each = [
        PyFieldState::Value { value: py.None() },
        PyFieldState::AtLeast { bound: py.None() },
        PyFieldState::NotAvailable {},
        PyFieldState::SenderError { code: 0 },
        PyFieldState::Invalid { code: None },
    ];
    let variants = one_of_each
        .each_ref()
        .map(|state| (state.variant_name(), state.variant_doc()));
    name_and_document_variants(&py.get_type::<PyFieldState>(), &variants)?;
    parent.add_submodule(&m)?;
    Ok(())
}
