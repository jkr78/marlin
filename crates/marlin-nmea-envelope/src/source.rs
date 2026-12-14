//! The traits that generic code bounds on: a source of sentences, and
//! one that yields lines too.

use crate::{EnvelopeError, Line};

/// Push-bytes-in, pull-sentences-out abstraction over a sentence source.
///
/// One trait covers both single-sentence (UDP-style) and streaming
/// (TCP-style) sources. The two sources shipped with this crate,
/// [`OneShot`](crate::OneShot) and [`Streaming`](crate::Streaming), differ
/// in how they find where a sentence ends; both route through the same
/// parser core. [`Parser`](crate::Parser), which holds either, implements
/// the trait too.
///
/// # Usage shape
///
/// ```text
/// source.feed(&bytes);
/// while let Some(result) = source.next_sentence() {
///     match result {
///         Ok(sentence) => { /* ... */ }
///         Err(e) => { /* log and continue; the source has recovered */ }
///     }
/// }
/// ```
///
/// This loop is identical between modes. The choice of implementation is a
/// construction-time decision, typically driven by the caller's transport
/// (datagram vs. byte stream).
///
/// A caller that holds a concrete source needs no import of this trait:
/// [`OneShot`](crate::OneShot), [`Streaming`](crate::Streaming) and
/// [`Parser`](crate::Parser) have `feed` and `next_sentence` as inherent
/// methods, and their trait methods call those. The trait is what generic
/// code bounds on. Generic code that needs the lines, the lone TAG block
/// runs among them, bounds on [`LineSource`].
///
/// # Why a GAT, and why not object-safe
///
/// The associated type `Item<'a>` is a *generic associated type* (GAT). It
/// allows `next_sentence` to return a [`RawSentence<'_>`](crate::RawSentence)
/// that borrows from the source's internal buffer, so the bytes of a
/// sentence are not copied out of it.
///
/// The trade-off is that `SentenceSource` is **not** object-safe: the
/// lifetime-parameterized associated type cannot be expressed in a fixed
/// vtable, so `Box<dyn SentenceSource>` does not compile. This is
/// intentional. Use this trait in generic code (`fn drain<P:
/// SentenceSource>(p: &mut P)`). To choose the source mode at runtime
/// (config-driven), use the concrete [`Parser`](crate::Parser) enum: it
/// implements this trait, and its dispatch is zero-cost and exhaustive at
/// compile time.
///
/// # Contract
///
/// An implementor must uphold:
///
/// - `feed` never panics, regardless of the bytes supplied.
/// - `next_sentence` never panics, regardless of the state left by `feed`.
/// - After `next_sentence` returns `Some(_)`, the implementation has
///   advanced past the yielded (or failed) sentence and is ready to produce
///   the next one on the following call.
/// - After `next_sentence` returns `None`, the implementation has nothing
///   to yield until the caller feeds more bytes.
pub trait SentenceSource {
    /// The item produced by [`next_sentence`](Self::next_sentence). For
    /// the two sources of this crate and for [`Parser`](crate::Parser)
    /// it is [`RawSentence<'a>`](crate::RawSentence), and the typed
    /// parsers of the higher crates wrap any source that yields it.
    type Item<'a>
    where
        Self: 'a;

    /// Push raw bytes into the source.
    ///
    /// This method performs no I/O and never panics. What a source does
    /// with the bytes is its own: see
    /// [`OneShot::feed`](crate::OneShot::feed),
    /// [`Streaming::feed`](crate::Streaming::feed) and
    /// [`Parser::feed`](crate::Parser::feed).
    fn feed(&mut self, bytes: &[u8]);

    /// Attempt to pull the next complete sentence out of the source.
    ///
    /// Returns:
    ///
    /// - `Some(Ok(item))` — a well-formed sentence.
    /// - `Some(Err(e))` — a malformed or unverifiable sentence; the source
    ///   has advanced past it and is ready to continue.
    /// - `None` — nothing to yield until more bytes are fed.
    ///
    /// When a source gives each answer is its own: see
    /// [`OneShot::next_sentence`](crate::OneShot::next_sentence),
    /// [`Streaming::next_sentence`](crate::Streaming::next_sentence) and
    /// [`Parser::next_sentence`](crate::Parser::next_sentence).
    ///
    /// A lone TAG block run holds no sentence, so nothing is yielded for
    /// it here. The `next_line` of [`OneShot`](crate::OneShot),
    /// [`Streaming`](crate::Streaming) and [`Parser`](crate::Parser)
    /// yields it, and generic code reaches that through [`LineSource`].
    ///
    /// The returned item borrows from the source's internal buffer, so
    /// `next_sentence` takes `&mut self` and the item's lifetime is tied to
    /// that borrow. Only one item can be held at a time per source.
    fn next_sentence(&mut self) -> Option<Result<Self::Item<'_>, EnvelopeError>>;
}

/// A [`SentenceSource`] that also yields lines: what generic code bounds
/// on when it needs every [`Line`], the lone TAG block runs included.
///
/// [`OneShot`](crate::OneShot), [`Streaming`](crate::Streaming) and
/// [`Parser`](crate::Parser) implement it, and their trait method calls
/// the inherent `next_line`, so a caller that holds a concrete source
/// needs no import of this trait either.
///
/// ```
/// use marlin_nmea_envelope::{Line, LineSource, Streaming};
///
/// /// How many lone TAG block runs `source` holds.
/// fn lone_runs<P: LineSource>(source: &mut P) -> usize {
///     let mut count = 0;
///     while let Some(line) = source.next_line() {
///         if let Ok(Line::TagBlocks(_)) = line {
///             count += 1;
///         }
///     }
///     count
/// }
///
/// let mut source = Streaming::new();
/// source.feed(b"\\g:1-2-7*69\\\r\n$GPGGA,123519*77\r\n");
/// assert_eq!(lone_runs(&mut source), 1);
/// ```
///
/// # Why a trait of its own
///
/// [`SentenceSource`] asks for sentences alone, so a source that never
/// sees a lone TAG block run can implement it and stop there. A line is
/// always a [`Line`], whatever the source, so this trait needs no
/// associated type, and a bound on it is the plain `P: LineSource`.
///
/// # Contract
///
/// That of [`SentenceSource`], for lines: `next_line` never panics,
/// `Some(_)` means the source has advanced past the line it yielded or
/// failed on, and `None` means it has nothing to yield until more bytes
/// are fed.
pub trait LineSource: SentenceSource {
    /// Attempt to pull the next line out of the source: a sentence with
    /// the TAG block run before it, or a lone TAG block run, which
    /// [`next_sentence`](SentenceSource::next_sentence) does not yield.
    ///
    /// Returns `Some(Ok(line))` for a line, `Some(Err(e))` for a
    /// malformed one that the source has advanced past, and `None` when
    /// there is nothing to yield until more bytes are fed. When a source
    /// gives each answer is its own: see
    /// [`OneShot::next_line`](crate::OneShot::next_line),
    /// [`Streaming::next_line`](crate::Streaming::next_line) and
    /// [`Parser::next_line`](crate::Parser::next_line).
    ///
    /// The returned line borrows from the source's internal buffer, so
    /// only one can be held at a time per source.
    fn next_line(&mut self) -> Option<Result<Line<'_>, EnvelopeError>>;
}
