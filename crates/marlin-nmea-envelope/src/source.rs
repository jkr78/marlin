//! The unified sentence-source trait.

use crate::EnvelopeError;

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
/// code bounds on.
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
    /// yields it.
    ///
    /// The returned item borrows from the source's internal buffer, so
    /// `next_sentence` takes `&mut self` and the item's lifetime is tied to
    /// that borrow. Only one item can be held at a time per source.
    fn next_sentence(&mut self) -> Option<Result<Self::Item<'_>, EnvelopeError>>;
}
