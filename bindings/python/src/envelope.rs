//! Python wrappers for `marlin-nmea-envelope`.

use pyo3::exceptions::{PyIndexError, PyOverflowError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyIterator, PyList, PyModule, PyTuple};
use pyo3::wrap_pyfunction;
use pyo3::IntoPyObjectExt;

use marlin_nmea_envelope::{
    parse as rust_parse, parse_line as rust_parse_line, ChecksumPolicy, DiscardedGroup,
    EnvelopeError, EnvelopeGroupError, GroupDiscardCause, Grouped, Grouping, Line, OneShot,
    RawSentence, Streaming, TagBlock, TagBlockGroup, TagBlockGroupAssembler, TagBlocks,
    DEFAULT_MAX_GROUP_LINES, DEFAULT_MAX_LINE_LEN, DEFAULT_MAX_OPEN_GROUPS,
};

use crate::errors::{envelope_err, envelope_group_err, MarlinError};
use crate::field::{name_and_document_variants, repr_value, unsupported_variant};

/// The checksum policy of a parser: what the parser demands of a
/// sentence's checksum before it yields the sentence. Passed as the
/// keyword argument `checksum` when a parser is built, and fixed for
/// its life.
///
/// `REQUIRED`, the default: a sentence must have a checksum. One with
/// none raises `EnvelopeError` with the variant
/// `"missing_checksum_delimiter"`.
///
/// `OPTIONAL`: a sentence may have no checksum, as some devices send
/// it. It is yielded with `checksum_ok` `False` and a `raw` that ends
/// at its last byte. Such a sentence ends at a line end: a one-shot
/// parser takes the first line of the frame, or all of a frame that
/// has no line end, and a streaming parser yields the sentence when a
/// CR or an LF arrives. In a stream, a `$`, `!` or backslash that
/// arrives before the line end still raises
/// `"missing_checksum_delimiter"`: a sentence with no checksum is not
/// yielded when the next sentence follows it with no line end between
/// them, or when the stream ends with no line end after it.
///
/// Under both, a checksum that is there must match
/// (`"checksum_mismatch"`), `*00` as any other, and a `*` must be
/// followed by two hex digits (`"invalid_checksum_digits"`). The
/// checksum of a TAG block rejects nothing under either: see
/// `TagBlock.checksum_ok`.
///
/// The variants named here are those of `EnvelopeError`. An `AisParser`
/// raises an `AisError` whose cause is that `EnvelopeError`.
///
/// The policy says what a parser yields. Lenient and strict iteration
/// say what happens to a failure, and are chosen apart from it.
#[pyclass(
    name = "ChecksumPolicy",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.envelope"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyChecksumPolicy {
    #[pyo3(name = "REQUIRED")]
    Required = 0,
    #[pyo3(name = "OPTIONAL")]
    Optional = 1,
}

impl From<PyChecksumPolicy> for ChecksumPolicy {
    fn from(policy: PyChecksumPolicy) -> Self {
        match policy {
            PyChecksumPolicy::Required => Self::Required,
            PyChecksumPolicy::Optional => Self::Optional,
        }
    }
}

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyTagBlock {
    content: Vec<u8>,
    checksum_ok: bool,
    // What the Rust readers gave for `content`, read once.
    source: Option<Vec<u8>>,
    unix_time: Option<u64>,
    fields: Vec<(Vec<u8>, Vec<u8>)>,
    grouping: Result<Option<Grouping>, EnvelopeGroupError>,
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
            grouping: tag_block.grouping(),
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
        fields_tuple(py, self.fields.iter().map(as_slices))
    }

    /// Where the line stands in its TAG block group: the last `g:` field
    /// of the TAG block, as a `Grouping`. `None` without a `g:` field.
    /// It is read wherever it stands in the TAG block, and whether or
    /// not the checksum matched. Raises `EnvelopeGroupError` when the
    /// last `g:` field does not read: an earlier one does not stand in
    /// for it.
    fn grouping(&self, py: Python<'_>) -> PyResult<Option<PyGrouping>> {
        grouping_answer(py, self.grouping.clone())
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "TagBlock(content={}, checksum_ok={})",
            repr_value(py, PyBytes::new(py, &self.content))?,
            repr_value(py, self.checksum_ok)?,
        ))
    }
}

// Written out because the error of `grouping` has no `Hash`. The two
// parts hashed are the ones every other part is read from.
impl core::hash::Hash for PyTagBlock {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.content.hash(state);
        self.checksum_ok.hash(state);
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
    pub(crate) fn from_borrowed(run: TagBlocks<'_>) -> Self {
        Self {
            run: run.as_bytes().to_vec(),
            tag_blocks: run.iter().map(PyTagBlock::from_borrowed).collect(),
            source: run.source().map(<[u8]>::to_vec),
            unix_time: run.unix_time(),
            checksums_ok: run.checksums_ok(),
        }
    }

    /// The TAG block run as the Rust type, borrowed from the bytes held
    /// here.
    ///
    /// The bytes came from a parser, so they read back as a run. If they
    /// do not, that is a bug in the bindings, and it is raised, never
    /// read as an empty run.
    fn to_rust(&self) -> PyResult<TagBlocks<'_>> {
        TagBlocks::parse(&self.run).map_err(|_| {
            PyRuntimeError::new_err(
                "marlin bindings bug: the stored TAG block run does not read back as one",
            )
        })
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
        let fields = self.tag_blocks.iter().flat_map(|t| t.fields.iter());
        fields_tuple(py, fields.map(as_slices))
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

    /// Where the line stands in its TAG block group: the last `g:` field
    /// of the TAG block run, as a `Grouping`. `None` if no TAG block of
    /// it has one, as for a line that belongs to no group. A relay adds
    /// its TAG block last, so a `g:` it adds is the one read. Raises
    /// `EnvelopeGroupError` when the last `g:` field does not read: an
    /// earlier one does not stand in for it.
    fn grouping(&self, py: Python<'_>) -> PyResult<Option<PyGrouping>> {
        grouping_answer(py, self.to_rust()?.grouping())
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "TagBlocks({}, {})",
            count_of(self.tag_blocks.len(), "TAG block"),
            repr_value(py, PyBytes::new(py, &self.run))?,
        ))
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

    /// Reconstruct a borrowed `RawSentence<'_>` that borrows from `self`.
    /// Used by the `decode_*` pyfunctions in `nmea.rs` to hand the owned
    /// Python copy back to the Rust decoders as a `&RawSentence<'_>`.
    ///
    /// The returned view's lifetime is tied to `&self`, so the caller must
    /// consume it before the `PyRawSentence` is dropped.
    pub(crate) fn to_rust(&self) -> PyResult<RawSentence<'_>> {
        let mut sentence = RawSentence::new(
            &self.raw,
            self.start_delimiter,
            self.talker,
            &self.sentence_type,
            self.fields.iter().map(Vec::as_slice).collect(),
        );
        sentence.tag_blocks = self.tag_blocks.to_rust()?;
        sentence.checksum_ok = self.checksum_ok;
        Ok(sentence)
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

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "RawSentence(talker={}, sentence_type={}, {}, checksum_ok={})",
            repr_value(py, self.talker.map(|t| PyBytes::new(py, &t)))?,
            repr_value(py, self.sentence_type.as_str())?,
            count_of(self.fields.len(), "field"),
            repr_value(py, self.checksum_ok)?,
        ))
    }

    /// Dict view of all fields — useful for JSON serialization and tests.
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

/// The one-shot sentence source, for framed transports such as UDP
/// datagrams. A frame is the bytes fed before a call to `next_sentence`,
/// and holds one sentence.
///
/// `checksum` is the checksum policy: `ChecksumPolicy.REQUIRED` unless
/// given.
#[pyclass(name = "OneShotParser", module = "marlin.envelope")]
pub struct PyOneShotParser {
    inner: OneShot,
}

#[pymethods]
impl PyOneShotParser {
    #[new]
    #[pyo3(signature = (*, checksum = PyChecksumPolicy::Required))]
    fn new(checksum: PyChecksumPolicy) -> Self {
        Self {
            inner: OneShot::new().with_checksum_policy(checksum.into()),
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

    fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<PyRawSentenceIterator>> {
        // `impl From<PyRef<T>> for Py<T>` lets us consume
        // the borrow directly into an owned handle. `Infallible`, no `?`.
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyRawSentenceIterator::new_oneshot(parser, false))
    }

    /// Iterate over the sentences. Lenient iteration, the default and what
    /// `for sentence in parser` does, skips a `MarlinError` and raises any
    /// other exception. Strict iteration (`strict=True`) raises the
    /// `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn iter(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyRawSentenceIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyRawSentenceIterator::new_oneshot(parser, strict))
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

/// The streaming sentence source: designed for byte-stream transports.
///
/// `max_line_len`, keyword-only, is the maximum line length in bytes,
/// 4096 unless given. A line that runs past it is an `EnvelopeError`
/// whose `variant` is `"line_too_long"`, and the parser scans on.
/// `feed` keeps every byte it is given, so no feed is too large.
///
/// `checksum` is the checksum policy: `ChecksumPolicy.REQUIRED` unless
/// given.
#[pyclass(name = "StreamingParser", module = "marlin.envelope")]
pub struct PyStreamingParser {
    inner: Streaming,
}

#[pymethods]
impl PyStreamingParser {
    #[new]
    #[pyo3(signature = (
        *,
        max_line_len = 4096,
        checksum = PyChecksumPolicy::Required,
    ))]
    fn new(max_line_len: usize, checksum: PyChecksumPolicy) -> Self {
        // The signature writes the number, for Python to show it.
        const _: () = assert!(DEFAULT_MAX_LINE_LEN == 4096);
        Self {
            inner: Streaming::new()
                .with_max_line_len(max_line_len)
                .with_checksum_policy(checksum.into()),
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

    fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<PyRawSentenceIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyRawSentenceIterator::new_streaming(parser, false))
    }

    /// Iterate over the sentences. Lenient iteration, the default and what
    /// `for sentence in parser` does, skips a `MarlinError` and raises any
    /// other exception. Strict iteration (`strict=True`) raises the
    /// `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn iter(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyRawSentenceIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyRawSentenceIterator::new_streaming(parser, strict))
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
#[pyclass(name = "RawSentenceIterator", module = "marlin.envelope")]
pub struct PyRawSentenceIterator {
    source: ParserRef,
    strict: bool,
}

impl PyRawSentenceIterator {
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
impl PyRawSentenceIterator {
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
#[pyclass(name = "LineIterator", module = "marlin.envelope")]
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

enum ParserRef {
    OneShot(Py<PyOneShotParser>),
    Streaming(Py<PyStreamingParser>),
}

/// An owned `(code, value)` pair as the two slices `fields_tuple` takes.
fn as_slices(pair: &(Vec<u8>, Vec<u8>)) -> (&[u8], &[u8]) {
    (&pair.0, &pair.1)
}

/// `(code, value)` pairs as a tuple of pairs of `bytes`.
fn fields_tuple<'py, 'a>(
    py: Python<'py>,
    fields: impl Iterator<Item = (&'a [u8], &'a [u8])>,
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
pub(crate) fn pull_next<T>(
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

/// The value of a `g:` field: where a line stands in its TAG block
/// group. `line` is the number of the line within the group, counted
/// from 1, `total` is how many lines the group has, and `code` is the
/// group code, which tells the group from the others of its sender. The
/// code is read as a number: `05649` is 5649.
///
/// `grouping()` on a `TagBlock` or a `TagBlocks` returns one. Two are
/// equal when the three numbers are.
#[pyclass(name = "Grouping", frozen, eq, hash, module = "marlin.envelope")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyGrouping {
    line: u32,
    total: u32,
    code: u32,
}

#[pymethods]
impl PyGrouping {
    /// The number of this line within its TAG block group, counted from 1.
    #[getter]
    fn line(&self) -> u32 {
        self.line
    }

    /// How many lines the TAG block group has.
    #[getter]
    fn total(&self) -> u32 {
        self.total
    }

    /// The group code.
    #[getter]
    fn code(&self) -> u32 {
        self.code
    }

    fn __repr__(&self) -> String {
        format!(
            "Grouping(line={}, total={}, code={})",
            self.line, self.total, self.code
        )
    }
}

/// What a Rust `grouping()` gave, as the Python `grouping()` returns it.
fn grouping_answer(
    py: Python<'_>,
    answer: Result<Option<Grouping>, EnvelopeGroupError>,
) -> PyResult<Option<PyGrouping>> {
    match answer {
        Ok(grouping) => Ok(grouping.map(|grouping| PyGrouping {
            line: grouping.line,
            total: grouping.total,
            code: grouping.code,
        })),
        Err(e) => Err(envelope_group_err(py, e)),
    }
}

/// The lines of a group as a tuple of their Python objects, in the
/// order sent.
fn lines_tuple<'py, 'a>(
    py: Python<'py>,
    lines: impl Iterator<Item = Line<'a>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let lines = lines
        .map(|line| line_to_py(py, &line))
        .collect::<PyResult<Vec<_>>>()?;
    PyTuple::new(py, lines)
}

/// A count and its noun, `"1 field"` or `"14 fields"`, for a `repr` that
/// says how many of a thing an object holds and does not print them.
fn count_of(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

/// A complete TAG block group: its lines, in the order sent, and what
/// their TAG blocks say when read as one sequence.
///
/// `lines` is a tuple of the lines as the parser yielded them, each a
/// `RawSentence` or a `TagBlocks`, and `len(group)` is how many there
/// are, never 0. `code` is the group code. `source`, `unix_time`,
/// `fields` and `checksums_ok` read every TAG block of every line in
/// the order sent, the last `s:` and the last `c:` winning: a sender
/// gives them once for the group, so a sentence of it whose own TAG
/// block has `g:` alone reads them here.
///
/// Two groups are equal when they have the same group code and the same
/// lines, as sent.
#[pyclass(name = "TagBlockGroup", frozen, eq, hash, module = "marlin.envelope")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyTagBlockGroup {
    inner: TagBlockGroup,
}

#[pymethods]
impl PyTagBlockGroup {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    /// The group code its lines gave.
    #[getter]
    fn code(&self) -> u32 {
        self.inner.code()
    }

    /// The lines of the TAG block group in the order sent, each a
    /// `RawSentence` or a `TagBlocks`.
    #[getter]
    fn lines<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        lines_tuple(py, self.inner.lines())
    }

    /// The last `s:` field among the lines of the TAG block group, as
    /// sent. `None` if no line has one.
    #[getter]
    fn source<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        self.inner.source().map(|s| PyBytes::new(py, s))
    }

    /// The last `c:` field among the lines of the TAG block group, in
    /// seconds or in milliseconds. `None` if no line has one, or if the
    /// last one is not a whole number below 2**64: an earlier one does
    /// not stand in for it.
    #[getter]
    fn unix_time(&self) -> Option<u64> {
        self.inner.unix_time()
    }

    /// The fields of every TAG block of every line of the TAG block
    /// group as `(code, value)` pairs, in the order sent.
    #[getter]
    fn fields<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        fields_tuple(py, self.inner.fields())
    }

    /// Whether the checksum of every TAG block of every line matched.
    /// NMEA 0183 rules that a TAG block group is in error when any of
    /// them fails; the assembler returns the group all the same, and a
    /// caller that follows the rule drops a group for which this is
    /// `False`.
    #[getter]
    fn checksums_ok(&self) -> bool {
        self.inner.checksums_ok()
    }

    fn __repr__(&self) -> String {
        format!(
            "TagBlockGroup(code={}, {})",
            self.inner.code(),
            count_of(self.inner.len(), "line")
        )
    }
}

/// A discard record: the report of one open group, a TAG block group
/// whose lines had not all arrived, that a `TagBlockGroupAssembler`
/// gave up.
///
/// `cause` says why: `"replaced"` (a new first line arrived on its group
/// code), `"timed_out"` (it waited longer than the age limit for its
/// next line), `"evicted"` (it was the oldest when a new group opened
/// with every slot full) or `"out_of_order"` (a line arrived on its
/// group code with a line number or a total it did not expect; a first
/// line is never out of order, see `"replaced"`). A later version can
/// add a string. `code` is its group code. `lines` is a tuple of the
/// lines it held, in the order sent, and `len(record)` is how many,
/// never 0; a line that was out of order is not among them, it raised
/// its own `EnvelopeGroupError`.
///
/// NMEA 0183 rules that no line of a group is used unless the whole
/// group is. The lines are handed back all the same: a caller that
/// follows the rule drops them.
///
/// Two records are equal when they have the same cause, the same group
/// code and the same lines, as sent.
#[pyclass(name = "DiscardedGroup", frozen, eq, hash, module = "marlin.envelope")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyDiscardedGroup {
    inner: DiscardedGroup,
}

impl PyDiscardedGroup {
    /// Wrap a record that a Rust assembler gave.
    pub(crate) fn from_rust(inner: DiscardedGroup) -> Self {
        Self { inner }
    }

    /// The `cause` string, or the error for an unsupported variant.
    fn cause_name(&self) -> PyResult<&'static str> {
        Ok(match self.inner.cause() {
            GroupDiscardCause::Replaced => "replaced",
            GroupDiscardCause::TimedOut => "timed_out",
            GroupDiscardCause::Evicted => "evicted",
            GroupDiscardCause::OutOfOrder => "out_of_order",
            other => return Err(unsupported_variant("GroupDiscardCause", &other)),
        })
    }
}

#[pymethods]
impl PyDiscardedGroup {
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    /// Why the open group was discarded: `"replaced"`, `"timed_out"`,
    /// `"evicted"` or `"out_of_order"`. A later version can add a string.
    #[getter]
    fn cause(&self) -> PyResult<&'static str> {
        self.cause_name()
    }

    /// The group code of the open group.
    #[getter]
    fn code(&self) -> u32 {
        self.inner.code()
    }

    /// The lines the open group held, in the order sent, each a
    /// `RawSentence` or a `TagBlocks`.
    #[getter]
    fn lines<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        lines_tuple(py, self.inner.lines())
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "DiscardedGroup(cause='{}', code={}, {})",
            self.cause_name()?,
            self.inner.code(),
            count_of(self.inner.len(), "line")
        ))
    }
}

/// What a `TagBlockGroupAssembler` answers for a fed line.
///
/// Not instantiable. One of three variant classes: `Grouped.NotGrouped()`
/// (the line has no `g:` field and belongs to no TAG block group),
/// `Grouped.Held()` (the line is held in an open group that waits for
/// more lines) or `Grouped.Complete(group)` (the line was the last of its
/// group, a `TagBlockGroup`). Read an answer with `isinstance`, `match` on
/// the variant class, or `kind`.
#[pyclass(name = "Grouped", frozen, module = "marlin.envelope")]
#[derive(Debug)]
pub enum PyGrouped {
    /// Variant class `NotGrouped`; its docstring is in `VARIANTS`.
    #[pyo3(name = "NotGrouped")]
    NotGrouped {},
    /// Variant class `Held`; its docstring is in `VARIANTS`.
    #[pyo3(name = "Held")]
    Held {},
    /// Variant class `Complete`; its docstring is in `VARIANTS`.
    #[pyo3(name = "Complete")]
    Complete {
        /// The complete group.
        group: Py<PyTagBlockGroup>,
    },
}

impl PyGrouped {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 3] = [
        (
            "NotGrouped",
            "The line has no `g:` field and belongs to no TAG block group.",
        ),
        (
            "Held",
            "The line is held in an open group that waits for more lines.",
        ),
        (
            "Complete",
            "The line was the last of its TAG block group; `group` is the\n\
             complete `TagBlockGroup`.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::NotGrouped {} => "NotGrouped",
            Self::Held {} => "Held",
            Self::Complete { .. } => "Complete",
        }
    }
}

#[pymethods]
impl PyGrouped {
    /// The snake-case tag of the answer: `"not_grouped"`, `"held"` or
    /// `"complete"`.
    #[getter]
    fn kind(&self) -> &'static str {
        match self {
            Self::NotGrouped {} => "not_grouped",
            Self::Held {} => "held",
            Self::Complete { .. } => "complete",
        }
    }

    fn __eq__(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::NotGrouped {}, Self::NotGrouped {}) | (Self::Held {}, Self::Held {}) => true,
            (Self::Complete { group: a }, Self::Complete { group: b }) => a.get() == b.get(),
            _ => false,
        }
    }

    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let group = match self {
            Self::NotGrouped {} | Self::Held {} => py.None(),
            Self::Complete { group } => group.bind(py).hash()?.into_py_any(py)?,
        };
        PyTuple::new(py, [self.kind().into_py_any(py)?, group])?.hash()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let payload = match self {
            Self::NotGrouped {} | Self::Held {} => String::new(),
            Self::Complete { group } => group.bind(py).repr()?.to_string(),
        };
        Ok(format!("Grouped.{}({payload})", self.variant_name()))
    }
}

/// Assembler of TAG block groups: the lines that NMEA 0183 4.10 links
/// with a `g:` field.
///
/// Feed it every line a parser yields, in the order sent. `feed` returns
/// a `Grouped`: `Grouped.NotGrouped()` for a line with no `g:` field,
/// `Grouped.Held()` for a line of a group that waits for more, and
/// `Grouped.Complete(group)` for the last line of a group, with the
/// group as one `TagBlockGroup`. The lines of a group arrive in order:
/// the line numbered 1 opens the group and each later line is the next
/// number with the same total.
///
/// `feed` raises `EnvelopeGroupError` for a line that claims a group and
/// cannot join it. An open group that is given up is reported apart from
/// that, as a `DiscardedGroup` from `take_discard()`. Call it until it
/// returns `None` after every `feed` and every `tick`: the records hold
/// the lines of the groups they report and wait in a queue with no
/// limit. Every line fed is then accounted for: answered as not grouped,
/// in a complete group, an `EnvelopeGroupError`, in a discard record, or
/// in an open group, which `held_lines` counts.
///
/// The constructor takes its three arguments by keyword only.
/// `max_open_groups` is how many groups may be open before the oldest
/// is evicted, and `max_lines` how many lines one group may have. Each
/// is 16 unless given, and 0 is taken as 1. `timeout_ms` is the age
/// limit in milliseconds past which `tick` discards an open group that
/// waits for its next line; `None`, the default, means no group times
/// out. The assembler reads no clock: `tick(now_ms)` is how time enters.
///
/// A group is known by its group code alone, so one assembler takes the
/// lines of one sender.
#[pyclass(name = "TagBlockGroupAssembler", module = "marlin.envelope")]
pub struct PyTagBlockGroupAssembler {
    inner: TagBlockGroupAssembler,
}

#[pymethods]
impl PyTagBlockGroupAssembler {
    #[new]
    #[pyo3(signature = (
        *,
        max_open_groups = 16,
        max_lines = 16,
        timeout_ms = None,
    ))]
    fn new(max_open_groups: usize, max_lines: u32, timeout_ms: Option<u64>) -> Self {
        // The signature writes the number, for Python to show it.
        const _: () = assert!(DEFAULT_MAX_OPEN_GROUPS == 16);
        const _: () = assert!(DEFAULT_MAX_GROUP_LINES == 16);
        let mut inner = TagBlockGroupAssembler::with_limits(max_open_groups, max_lines);
        inner.set_timeout_ms(timeout_ms);
        Self { inner }
    }

    /// How many TAG block groups may be open before the oldest is
    /// evicted.
    #[getter]
    fn max_open_groups(&self) -> usize {
        self.inner.max_open_groups()
    }

    /// How many lines one TAG block group may have.
    #[getter]
    fn max_lines(&self) -> u32 {
        self.inner.max_lines()
    }

    /// The age limit in milliseconds past which an open group, a TAG
    /// block group that waits for more lines, times out. `None` means no
    /// timeout. It can be assigned: the open groups keep their stamps,
    /// and the next `tick` applies the new limit.
    #[getter]
    fn timeout_ms(&self) -> Option<u64> {
        self.inner.timeout_ms()
    }

    #[setter]
    fn set_timeout_ms(&mut self, timeout_ms: Option<u64>) {
        self.inner.set_timeout_ms(timeout_ms);
    }

    /// How many TAG block groups are open.
    #[getter]
    fn open_groups(&self) -> usize {
        self.inner.open_groups()
    }

    /// How many lines the open groups hold: the TAG block groups that
    /// wait for more lines.
    #[getter]
    fn held_lines(&self) -> usize {
        self.inner.held_lines()
    }

    /// Feed one line, as a parser yielded it, and return the `Grouped`
    /// answer for it. A `RawSentence` is a sentence with its TAG block
    /// run, and a `TagBlocks` is taken as a lone TAG block run: feed the
    /// sentence, never its `tag_blocks`.
    ///
    /// Raises `EnvelopeGroupError` for a line that claims a TAG block
    /// group and cannot join it, `TypeError` for anything that is not a
    /// line, and `ValueError` for an empty `TagBlocks`, which is the
    /// TAG block run of a sentence that had none and no line.
    fn feed(&mut self, py: Python<'_>, line: &Bound<'_, PyAny>) -> PyResult<PyGrouped> {
        let answer = if let Ok(sentence) = line.cast::<PyRawSentence>() {
            self.inner.feed(&Line::Sentence(sentence.get().to_rust()?))
        } else if let Ok(run) = line.cast::<PyTagBlocks>() {
            let run = run.get().to_rust()?;
            if run.is_empty() {
                return Err(PyValueError::new_err(
                    "feed takes a line, and an empty TagBlocks is none: \
                     feed the RawSentence it came from",
                ));
            }
            self.inner.feed(&Line::TagBlocks(run))
        } else {
            return Err(PyTypeError::new_err(
                "feed takes a line: a RawSentence or a TagBlocks",
            ));
        };
        match answer {
            Ok(Grouped::NotGrouped) => Ok(PyGrouped::NotGrouped {}),
            Ok(Grouped::Held) => Ok(PyGrouped::Held {}),
            Ok(Grouped::Complete(group)) => Ok(PyGrouped::Complete {
                group: Py::new(py, PyTagBlockGroup { inner: group })?,
            }),
            Err(e) => Err(envelope_group_err(py, e)),
        }
    }

    /// Advance the clock to `now_ms`, in milliseconds of a clock the
    /// caller chooses, and discard every open group that waited longer
    /// than `timeout_ms` for its next line. Lines fed after this call
    /// are stamped with `now_ms`. A group opened before the first tick
    /// has no stamp and does not time out until a line joins it after a
    /// tick.
    fn tick(&mut self, now_ms: u64) {
        self.inner.tick(now_ms);
    }

    /// The oldest discard record not yet taken, or `None` when there is
    /// none. Call it until it returns `None` after every `feed` and
    /// every `tick`.
    fn take_discard(&mut self) -> Option<PyDiscardedGroup> {
        self.inner.take_discard().map(PyDiscardedGroup::from_rust)
    }
}

/// Register the envelope submodule on the `_core` module.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = PyModule::new(py, "envelope")?;
    m.add_class::<PyChecksumPolicy>()?;
    m.add_class::<PyRawSentence>()?;
    m.add_class::<PyTagBlock>()?;
    m.add_class::<PyTagBlocks>()?;
    m.add_class::<PyLineIterator>()?;
    m.add_class::<PyOneShotParser>()?;
    m.add_class::<PyStreamingParser>()?;
    m.add_class::<PyRawSentenceIterator>()?;
    m.add_class::<PyGrouping>()?;
    m.add_class::<PyTagBlockGroup>()?;
    m.add_class::<PyDiscardedGroup>()?;
    m.add_class::<PyTagBlockGroupAssembler>()?;
    m.add_class::<PyGrouped>()?;
    name_and_document_variants(&py.get_type::<PyGrouped>(), &PyGrouped::VARIANTS)?;
    m.add_function(wrap_pyfunction!(py_parse, &m)?)?;
    m.add_function(wrap_pyfunction!(py_parse_line, &m)?)?;
    parent.add_submodule(&m)?;
    Ok(())
}
