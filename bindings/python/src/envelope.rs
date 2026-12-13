//! Python wrappers for `marlin-nmea-envelope`.

use pyo3::exceptions::{PyIndexError, PyOverflowError, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyIterator, PyList, PyModule, PyTuple};
use pyo3::wrap_pyfunction;

use marlin_nmea_envelope::{
    parse as rust_parse, parse_line as rust_parse_line, EnvelopeError, Line, OneShot, RawSentence,
    SentenceSource, Streaming, TagBlock, TagBlocks,
};

use crate::errors::{envelope_err, MarlinError};
use crate::field::unsupported_variant;

pub(crate) const DEFAULT_MAX_SIZE: usize = 65_536;

/// One NMEA 4.10 TAG block, as a TAG block run yields it.
///
/// `content` is what stands between the opening backslash and the `*`
/// of the TAG block's checksum, and `checksum_ok` says whether that
/// checksum matched. A mismatch never rejects the sentence, so a caller
/// that wants to drop or count such sentences reads it. `source`,
/// `unix_time` and `fields` are read from the content, whether or not
/// the checksum matched.
///
/// Two TAG blocks are equal when they have the same content and the
/// same checksum status.
#[pyclass(name = "TagBlock", frozen, eq, hash, module = "marlin.envelope")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTagBlock {
    content: Vec<u8>,
    checksum_ok: bool,
    // What the Rust readers gave for `content`, read once.
    source: Option<Vec<u8>>,
    unix_time: Option<u64>,
    fields: Vec<(Vec<u8>, Vec<u8>)>,
}

impl PyTagBlock {
    fn from_borrowed(tag_block: TagBlock<'_>) -> Self {
        Self {
            content: tag_block.content.to_vec(),
            checksum_ok: tag_block.checksum_ok,
            source: tag_block.source().map(<[u8]>::to_vec),
            unix_time: tag_block.unix_time(),
            fields: tag_block
                .fields()
                .map(|(code, value)| (code.to_vec(), value.to_vec()))
                .collect(),
        }
    }
}

#[pymethods]
impl PyTagBlock {
    /// The bytes between the opening backslash and the `*` of the
    /// checksum. Empty for a TAG block with no fields.
    #[getter]
    fn content<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.content)
    }

    /// Whether the TAG block's own checksum matched its content.
    #[getter]
    fn checksum_ok(&self) -> bool {
        self.checksum_ok
    }

    /// The `s:` field as sent, `None` without one; the last one if the
    /// TAG block has several.
    #[getter]
    fn source<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        self.source.as_deref().map(|s| PyBytes::new(py, s))
    }

    /// The last `c:` field as sent, in seconds or in milliseconds: the
    /// TAG block does not say which. `None` if the TAG block has none,
    /// or if the last one is not a whole number below 2**64.
    #[getter]
    fn unix_time(&self) -> Option<u64> {
        self.unix_time
    }

    /// The fields as `(code, value)` pairs, in the order sent. An entry
    /// without a `:` is left out.
    #[getter]
    fn fields<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        fields_tuple(py, self.fields.iter())
    }

    fn __repr__(&self) -> String {
        format!(
            "TagBlock(content=b\"{}\", checksum_ok={})",
            self.content.escape_ascii(),
            if self.checksum_ok { "True" } else { "False" }
        )
    }
}

/// A TAG block run: the TAG blocks that stood one after another before
/// a sentence, or with no sentence after them, as `TagBlock` objects in
/// the order sent. Empty for a sentence that had no TAG block.
///
/// It has a length, takes an integer index (one below zero counts from
/// the end), and can be iterated, reversed and searched with `in`. It
/// takes no slice: `tuple(run)` gives a tuple.
///
/// A process that relays a sentence adds its own TAG block after the
/// ones that were there, so the first TAG block is the oldest and the
/// last is the nearest hop. `source` and `unix_time` take the last `s:`
/// and `c:` of the TAG block run. On a relayed sentence that source is
/// the relay's; the receiver that heard the message is read from
/// `run[0].source`.
///
/// Two TAG block runs are equal when they were sent as the same bytes,
/// the checksum digits of each TAG block included.
#[pyclass(
    name = "TagBlocks",
    frozen,
    eq,
    hash,
    sequence,
    module = "marlin.envelope"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTagBlocks {
    /// The TAG block run as sent; empty for an empty one.
    run: Vec<u8>,
    // What the Rust type gave for `run`, read once.
    tag_blocks: Vec<PyTagBlock>,
    source: Option<Vec<u8>>,
    unix_time: Option<u64>,
    checksums_ok: bool,
}

impl PyTagBlocks {
    fn from_borrowed(run: TagBlocks<'_>) -> Self {
        Self {
            run: run.as_bytes().to_vec(),
            tag_blocks: run.iter().map(PyTagBlock::from_borrowed).collect(),
            source: run.source().map(<[u8]>::to_vec),
            unix_time: run.unix_time(),
            checksums_ok: run.checksums_ok(),
        }
    }
}

#[pymethods]
impl PyTagBlocks {
    fn __len__(&self) -> usize {
        self.tag_blocks.len()
    }

    fn __getitem__(&self, index: &Bound<'_, PyAny>) -> PyResult<PyTagBlock> {
        let out_of_range = || PyIndexError::new_err("TagBlocks index out of range");
        // An integer too large for the platform is out of range too, as
        // it is for a tuple. Anything that is no integer, a slice
        // included, is the `TypeError` the conversion raises.
        let index: isize = index.extract().map_err(|e: PyErr| {
            if e.is_instance_of::<PyOverflowError>(index.py()) {
                out_of_range()
            } else {
                e
            }
        })?;
        // An index below zero counts from the end, as in a tuple.
        let position = if index < 0 {
            self.tag_blocks.len().checked_add_signed(index)
        } else {
            Some(index.unsigned_abs())
        };
        position
            .and_then(|position| self.tag_blocks.get(position))
            .cloned()
            .ok_or_else(out_of_range)
    }

    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyIterator>> {
        PyTuple::new(py, self.tag_blocks.clone())?.try_iter()
    }

    /// The TAG block run as sent, from its first backslash to its last,
    /// with the checksum of every TAG block. Empty for an empty TAG
    /// block run.
    #[getter]
    fn bytes<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.run)
    }

    /// The last `s:` field of the TAG block run as sent. `None` if no
    /// TAG block of it has one.
    #[getter]
    fn source<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        self.source.as_deref().map(|s| PyBytes::new(py, s))
    }

    /// The last `c:` field of the TAG block run as sent, in seconds or
    /// in milliseconds. `None` if the TAG block run has none, or if the
    /// last one is not a whole number below 2**64: an earlier one does
    /// not stand in for it.
    #[getter]
    fn unix_time(&self) -> Option<u64> {
        self.unix_time
    }

    /// The fields of every TAG block of the TAG block run as
    /// `(code, value)` pairs, in the order sent.
    #[getter]
    fn fields<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        fields_tuple(py, self.tag_blocks.iter().flat_map(|t| t.fields.iter()))
    }

    /// Whether the checksum of every TAG block of the TAG block run
    /// matched. It holds for an empty one. NMEA 0183 rules that a line
    /// is in error when the checksum of any of its TAG blocks fails; the
    /// parsers yield the line all the same, and a caller that follows
    /// the rule drops a line for which this is `False`.
    #[getter]
    fn checksums_ok(&self) -> bool {
        self.checksums_ok
    }

    fn __repr__(&self) -> String {
        format!(
            "TagBlocks({} TAG block{}, b\"{}\")",
            self.tag_blocks.len(),
            if self.tag_blocks.len() == 1 { "" } else { "s" },
            self.run.escape_ascii()
        )
    }
}

/// Python-visible owned copy of `RawSentence<'a>`.
///
/// Borrowed fields (`&[u8]`, `&str`, `Vec<&[u8]>`) are cloned into owned
/// equivalents (`Vec<u8>`, `String`, `Vec<Vec<u8>>`) at construction time.
#[pyclass(name = "RawSentence", frozen, eq, hash, module = "marlin.envelope")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyRawSentence {
    start_delimiter: u8,
    talker: Option<[u8; 2]>,
    sentence_type: String,
    fields: Vec<Vec<u8>>,
    tag_blocks: PyTagBlocks,
    checksum_ok: bool,
    raw: Vec<u8>,
}

impl PyRawSentence {
    /// Clone from a borrowed Rust `RawSentence` into the owned Python form.
    pub(crate) fn from_borrowed(s: &RawSentence<'_>) -> Self {
        Self {
            start_delimiter: s.start_delimiter,
            talker: s.talker,
            sentence_type: s.sentence_type.to_string(),
            fields: s.fields.iter().map(|f| f.to_vec()).collect(),
            tag_blocks: PyTagBlocks::from_borrowed(s.tag_blocks),
            checksum_ok: s.checksum_ok,
            raw: s.raw.to_vec(),
        }
    }
}

#[pymethods]
impl PyRawSentence {
    #[getter]
    fn start_delimiter<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &[self.start_delimiter])
    }

    #[getter]
    fn talker<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        self.talker.map(|t| PyBytes::new(py, &t))
    }

    #[getter]
    fn sentence_type(&self) -> &str {
        &self.sentence_type
    }

    #[getter]
    fn fields<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        let items: Vec<Bound<'py, PyBytes>> =
            self.fields.iter().map(|f| PyBytes::new(py, f)).collect();
        PyTuple::new(py, items)
    }

    /// The TAG block run that stood directly before the sentence: every
    /// TAG block of it, in the order sent. Empty for a sentence that had
    /// no TAG block.
    #[getter]
    fn tag_blocks(&self) -> PyTagBlocks {
        self.tag_blocks.clone()
    }

    #[getter]
    fn checksum_ok(&self) -> bool {
        self.checksum_ok
    }

    #[getter]
    fn raw<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.raw)
    }

    fn __repr__(&self) -> String {
        let talker_repr = match self.talker {
            Some(t) => format!("b{:?}", core::str::from_utf8(&t).unwrap_or("??")),
            None => "None".to_string(),
        };
        format!(
            "RawSentence(talker={}, sentence_type={:?}, fields={}, checksum_ok={})",
            talker_repr,
            self.sentence_type,
            self.fields.len(),
            self.checksum_ok
        )
    }

    /// Dict view of all fields — useful for JSON serialisation and tests.
    fn as_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let tag_blocks = PyList::empty(py);
        for tag_block in &self.tag_blocks.tag_blocks {
            let entry = PyDict::new(py);
            entry.set_item("content", tag_block.content(py))?;
            entry.set_item("checksum_ok", tag_block.checksum_ok)?;
            entry.set_item("source", tag_block.source(py))?;
            entry.set_item("unix_time", tag_block.unix_time)?;
            entry.set_item("fields", tag_block.fields(py)?)?;
            tag_blocks.append(entry)?;
        }
        let d = PyDict::new(py);
        d.set_item("start_delimiter", self.start_delimiter(py))?;
        d.set_item("talker", self.talker(py))?;
        d.set_item("sentence_type", self.sentence_type())?;
        d.set_item("fields", self.fields(py)?)?;
        d.set_item("tag_blocks", tag_blocks)?;
        d.set_item("checksum_ok", self.checksum_ok)?;
        d.set_item("raw", self.raw(py))?;
        Ok(d)
    }
}

/// One-shot envelope parser, for framed transports such as UDP datagrams.
/// A frame is the bytes fed before a call to `next_sentence`, and holds
/// one sentence.
#[pyclass(name = "OneShotParser", module = "marlin.envelope")]
pub struct PyOneShotParser {
    inner: OneShot,
}

#[pymethods]
impl PyOneShotParser {
    #[new]
    fn new() -> Self {
        Self {
            inner: OneShot::new(),
        }
    }

    fn feed(&mut self, data: &[u8]) {
        self.inner.feed(data);
    }

    /// Answer for the frame fed since the last answer: its sentence, or
    /// `None` when nothing was fed or the frame holds no sentence (it is
    /// blank, or holds only well-formed TAG blocks). Raises
    /// `EnvelopeError` for any other frame, a truncated sentence included.
    /// The frame is then released, so it never affects the next one.
    fn next_sentence(&mut self, py: Python<'_>) -> PyResult<Option<PyRawSentence>> {
        match self.inner.next_sentence() {
            None => Ok(None),
            Some(Ok(raw)) => Ok(Some(PyRawSentence::from_borrowed(&raw))),
            Some(Err(e)) => Err(envelope_err(py, e)),
        }
    }

    /// Answer for the frame fed since the last answer with the line it
    /// holds: its sentence, as `next_sentence` returns it, or a
    /// `TagBlocks` when the frame holds only well-formed TAG blocks, a
    /// lone TAG block run, for which `next_sentence` returns `None`.
    /// `None` when nothing was fed or the frame is blank. Raises
    /// `EnvelopeError` for any other frame. The frame is then released,
    /// and a lone TAG block run is not attached to the sentence of the
    /// next frame.
    fn next_line(&mut self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        line_answer(py, self.inner.next_line())
    }

    /// Iterate over the lines: each sentence, and each lone TAG block
    /// run as a `TagBlocks`. Lenient iteration, the default, skips a
    /// `MarlinError` and raises any other exception. Strict iteration
    /// (`strict=True`) raises the `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn lines(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyLineIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(
            py,
            PyLineIterator {
                source: ParserRef::OneShot(parser),
                strict,
            },
        )
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<PyEnvelopeIterator>> {
        // PyO3 0.27 idiom: `impl From<PyRef<T>> for Py<T>` lets us consume
        // the borrow directly into an owned handle. `Infallible`, no `?`.
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyEnvelopeIterator::new_oneshot(parser, false))
    }

    /// Iterate over the sentences. Lenient iteration, the default and what
    /// `for sentence in parser` does, skips a `MarlinError` and raises any
    /// other exception. Strict iteration (`strict=True`) raises the
    /// `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn iter(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyEnvelopeIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyEnvelopeIterator::new_oneshot(parser, strict))
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (_exc_type, _exc_val, _exc_tb))]
    #[allow(clippy::unused_self)] // __exit__ protocol requires &self; body is stateless
    fn __exit__(
        &self,
        _exc_type: Option<&Bound<'_, PyAny>>,
        _exc_val: Option<&Bound<'_, PyAny>>,
        _exc_tb: Option<&Bound<'_, PyAny>>,
    ) -> bool {
        false // do not suppress exceptions
    }
}

/// Streaming envelope parser: designed for byte-stream transports.
#[pyclass(name = "StreamingParser", module = "marlin.envelope")]
pub struct PyStreamingParser {
    inner: Streaming,
}

#[pymethods]
impl PyStreamingParser {
    #[new]
    #[pyo3(signature = (max_size = DEFAULT_MAX_SIZE))]
    fn new(max_size: usize) -> Self {
        Self {
            inner: Streaming::with_capacity(max_size),
        }
    }

    fn feed(&mut self, data: &[u8]) {
        self.inner.feed(data);
    }

    /// Discard every buffered byte, so a truncated datagram never joins
    /// the next one. Returns how many unconsumed bytes were dropped.
    fn clear(&mut self) -> usize {
        self.inner.clear()
    }

    fn next_sentence(&mut self, py: Python<'_>) -> PyResult<Option<PyRawSentence>> {
        match self.inner.next_sentence() {
            None => Ok(None),
            Some(Ok(raw)) => Ok(Some(PyRawSentence::from_borrowed(&raw))),
            Some(Err(e)) => Err(envelope_err(py, e)),
        }
    }

    /// Pull the next line: a sentence, as `next_sentence` returns it, or
    /// a `TagBlocks` for a lone TAG block run, which `next_sentence`
    /// skips. The lines and the errors come in the order sent. A run is
    /// lone once a line end follows it; at the end of the buffer it
    /// waits for what follows. `None` when there is nothing to yield
    /// until more bytes are fed. A lone TAG block run is not attached
    /// to the sentence after it.
    fn next_line(&mut self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        line_answer(py, self.inner.next_line())
    }

    /// Iterate over the lines: each sentence, and each lone TAG block
    /// run as a `TagBlocks`. Lenient iteration, the default, skips a
    /// `MarlinError` and raises any other exception. Strict iteration
    /// (`strict=True`) raises the `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn lines(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyLineIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(
            py,
            PyLineIterator {
                source: ParserRef::Streaming(parser),
                strict,
            },
        )
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<PyEnvelopeIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyEnvelopeIterator::new_streaming(parser, false))
    }

    /// Iterate over the sentences. Lenient iteration, the default and what
    /// `for sentence in parser` does, skips a `MarlinError` and raises any
    /// other exception. Strict iteration (`strict=True`) raises the
    /// `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn iter(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyEnvelopeIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyEnvelopeIterator::new_streaming(parser, strict))
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (_exc_type, _exc_val, _exc_tb))]
    #[allow(clippy::unused_self)] // __exit__ protocol requires &self; body is stateless
    fn __exit__(
        &self,
        _exc_type: Option<&Bound<'_, PyAny>>,
        _exc_val: Option<&Bound<'_, PyAny>>,
        _exc_tb: Option<&Bound<'_, PyAny>>,
    ) -> bool {
        false // do not suppress exceptions
    }
}

/// The iterator a parser's `iter()` and a `for` loop over it return.
#[pyclass(module = "marlin.envelope")]
pub struct PyEnvelopeIterator {
    source: ParserRef,
    strict: bool,
}

enum ParserRef {
    OneShot(Py<PyOneShotParser>),
    Streaming(Py<PyStreamingParser>),
}

impl PyEnvelopeIterator {
    fn new_oneshot(p: Py<PyOneShotParser>, strict: bool) -> Self {
        Self {
            source: ParserRef::OneShot(p),
            strict,
        }
    }

    fn new_streaming(p: Py<PyStreamingParser>, strict: bool) -> Self {
        Self {
            source: ParserRef::Streaming(p),
            strict,
        }
    }
}

#[pymethods]
impl PyEnvelopeIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<PyRawSentence> {
        pull_next(py, self.strict, || match &self.source {
            ParserRef::OneShot(p) => p.borrow_mut(py).next_sentence(py),
            ParserRef::Streaming(p) => p.borrow_mut(py).next_sentence(py),
        })
    }
}

/// The iterator a parser's `lines()` returns.
#[pyclass(module = "marlin.envelope")]
pub struct PyLineIterator {
    source: ParserRef,
    strict: bool,
}

#[pymethods]
impl PyLineIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        pull_next(py, self.strict, || match &self.source {
            ParserRef::OneShot(p) => p.borrow_mut(py).next_line(py),
            ParserRef::Streaming(p) => p.borrow_mut(py).next_line(py),
        })
    }
}

impl PyRawSentence {
    /// Reconstruct a borrowed `RawSentence<'_>` that borrows from `self`.
    /// Used by the `decode_*` pyfunctions in `nmea.rs` to hand the owned
    /// Python copy back to the Rust decoders as a `&RawSentence<'_>`.
    ///
    /// The returned view's lifetime is tied to `&self`, so the caller must
    /// consume it before the `PyRawSentence` is dropped.
    ///
    /// The bytes held for the TAG block run came from a parser, so they
    /// read back as one. If they do not, that is a bug in the bindings,
    /// and it is raised, never read as an empty run.
    pub(crate) fn to_rust(&self) -> PyResult<RawSentence<'_>> {
        let mut sentence = RawSentence::new(
            &self.raw,
            self.start_delimiter,
            self.talker,
            &self.sentence_type,
            self.fields.iter().map(Vec::as_slice).collect(),
        );
        sentence.tag_blocks = TagBlocks::parse(&self.tag_blocks.run).map_err(|_| {
            PyRuntimeError::new_err(
                "marlin bindings bug: the stored TAG block run does not read back as one",
            )
        })?;
        sentence.checksum_ok = self.checksum_ok;
        Ok(sentence)
    }
}

/// `(code, value)` pairs as a tuple of pairs of `bytes`.
fn fields_tuple<'py, 'a>(
    py: Python<'py>,
    fields: impl Iterator<Item = &'a (Vec<u8>, Vec<u8>)>,
) -> PyResult<Bound<'py, PyTuple>> {
    let pairs: Vec<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)> = fields
        .map(|(code, value)| (PyBytes::new(py, code), PyBytes::new(py, value)))
        .collect();
    PyTuple::new(py, pairs)
}

/// A line as its Python object: a `RawSentence`, or a `TagBlocks` for a
/// lone TAG block run.
///
/// A line is the plain union of the two binding classes and has no
/// class of its own. ADR-0009 gives a sum type variant classes when it
/// stands in a field position; a line is what a pull returns, and both
/// of its cases are binding classes already, as with the union of the
/// NMEA message classes.
fn line_to_py(py: Python<'_>, line: &Line<'_>) -> PyResult<Py<PyAny>> {
    match line {
        Line::Sentence(sentence) => {
            Ok(Py::new(py, PyRawSentence::from_borrowed(sentence))?.into_any())
        }
        Line::TagBlocks(run) => Ok(Py::new(py, PyTagBlocks::from_borrowed(*run))?.into_any()),
        other => Err(unsupported_variant("Line", other)),
    }
}

/// What a parser's `next_line` answered, as `next_line()` returns it.
fn line_answer(
    py: Python<'_>,
    answer: Option<Result<Line<'_>, EnvelopeError>>,
) -> PyResult<Option<Py<PyAny>>> {
    match answer {
        None => Ok(None),
        Some(Ok(line)) => line_to_py(py, &line).map(Some),
        Some(Err(e)) => Err(envelope_err(py, e)),
    }
}

/// Pull until something is yielded, for a parser's iterators. Lenient
/// iteration (`strict` false) skips a `MarlinError` and pulls again;
/// strict iteration raises it. Any other exception is raised either
/// way, and `StopIteration` when the pull has nothing left.
fn pull_next<T>(
    py: Python<'_>,
    strict: bool,
    mut pull: impl FnMut() -> PyResult<Option<T>>,
) -> PyResult<T> {
    loop {
        match pull() {
            Ok(Some(item)) => return Ok(item),
            Ok(None) => return Err(pyo3::exceptions::PyStopIteration::new_err(())),
            Err(e) if strict || !e.is_instance_of::<MarlinError>(py) => return Err(e),
            // Lenient: skip the `MarlinError` and pull again.
            Err(_) => {}
        }
    }
}

/// Convenience: parse a single complete sentence from `bytes`.
/// Equivalent to constructing an `OneShotParser`, feeding the bytes, and
/// taking the first result, except for input with no sentence in it
/// (blank, or holding only well-formed TAG blocks): the parser returns
/// `None` for it, and this raises. Raises `EnvelopeError` on parse
/// failure.
#[pyfunction]
#[pyo3(name = "parse")]
fn py_parse(py: Python<'_>, data: &[u8]) -> PyResult<PyRawSentence> {
    match rust_parse(data) {
        Ok(raw) => Ok(PyRawSentence::from_borrowed(&raw)),
        Err(e) => Err(envelope_err(py, e)),
    }
}

/// Parse one line from `bytes`: a sentence, as `parse` returns it, or a
/// `TagBlocks` when the bytes hold only well-formed TAG blocks, a lone
/// TAG block run, for which `parse` raises. One trailing terminator is
/// stripped. Raises `EnvelopeError` for any other input, blank input
/// included.
#[pyfunction]
#[pyo3(name = "parse_line")]
fn py_parse_line(py: Python<'_>, data: &[u8]) -> PyResult<Py<PyAny>> {
    match rust_parse_line(data) {
        Ok(line) => line_to_py(py, &line),
        Err(e) => Err(envelope_err(py, e)),
    }
}

/// Register the envelope submodule on the `_core` module.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = PyModule::new(py, "envelope")?;
    m.add_class::<PyRawSentence>()?;
    m.add_class::<PyTagBlock>()?;
    m.add_class::<PyTagBlocks>()?;
    m.add_class::<PyLineIterator>()?;
    m.add_class::<PyOneShotParser>()?;
    m.add_class::<PyStreamingParser>()?;
    m.add_class::<PyEnvelopeIterator>()?;
    m.add_function(wrap_pyfunction!(py_parse, &m)?)?;
    m.add_function(wrap_pyfunction!(py_parse_line, &m)?)?;
    parent.add_submodule(&m)?;
    Ok(())
}
