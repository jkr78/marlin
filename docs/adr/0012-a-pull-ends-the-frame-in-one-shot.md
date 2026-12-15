# A pull ends the frame in one-shot

Until 0.4.0 `OneShot` waited. A pull on bytes that held no whole sentence
yielded `None` and kept them, on the reasoning that one frame might arrive
over several feeds. The next frame was then appended to the kept bytes, so
a truncated sentence took the next sentence with it, both lost to one
`ChecksumMismatch`, and a frame that opened a TAG block and never closed
it stopped every later frame from being yielded until one carried a
backslash, with no error and a buffer that grew meanwhile. `OneShot` had
no way to release the kept bytes, and `EnvelopeError::Truncated`,
documented as its answer for such a frame, was never constructed.

From 0.4.0 a pull ends the frame. `next_sentence` answers for the bytes
fed since the last answer and releases them: the sentence, or the error
`parse` gives for the same bytes. The one-shot source mode is the one
where the transport or the caller marks where a frame ends, so the parser
has nothing to wait for; "feed more bytes" is the streaming mode's answer
and stays there.

`None` means that nothing was fed since the last answer, or that the
frame holds no sentence and no fault: it is blank, empty once its
trailing terminator is stripped, or it holds only well-formed TAG
blocks. NMEA 0183 4.10 allows one TAG block or several with no sentence
after them (sections 7.3 and 7.4.3), so such a frame is not an error.
It holds no sentence, which is why `next_sentence` has nothing to
yield for it; `next_line` yields its TAG blocks as a lone TAG block
run, and `None` only for a blank frame or when nothing was fed. Its
bytes are released all the same. Before, a frame of one TAG block
passed it to the next frame, whose sentence was yielded with it. Section
7.4.3 rules that out: anything between the closing backslash of the last
TAG block and the sentence, a line end included, breaks the link between
them.

`Truncated` is removed, not emitted. The parser cannot tell a sentence
that was cut from a sender that omits the checksum, and `Streaming` and
`parse` already report these bytes as `MissingChecksumDelimiter`,
`InvalidChecksumDigits` or `MalformedTagBlock`. A fourth variant would
give one condition two names across the source modes.

Two more alternatives were considered. Keeping the wait and adding
`OneShot::clear()`, as `Streaming` has, leaves the default unsafe: a
caller must remember the call after every pull loop, and one that forgets
loses sentences silently. Making each feed replace the buffer, so that a
feed is a frame, was rejected because `feed; feed; pull` would then drop
the first feed without a word. Feeds made before a pull are joined
instead, which keeps a frame that arrives over two reads working when the
caller pulls after the second.

Consequences: a caller that feeds half a frame, pulls, and feeds the rest
no longer gets the sentence. Each pull answers for the half fed before
it, as a frame of its own, where the first pull yielded `None` and the
second the sentence; the caller must pull once the frame is whole. When
the first half is the TAG block alone, the sentence fed next is yielded
without it and without an error. A frame of two or more well-formed TAG
blocks and no sentence, `MalformedTagBlock` before, yields `None`.

When `OneShot` answers, it answers as `parse` does for the same bytes,
because it takes its answer from the same parser; a frame with no
sentence in it is the one input on which they differ under the default
checksum policy, since `parse` must return a `Result` and says
`MissingStartDelimiter`. `OneShot` keeps one check of its own, for TAG
blocks alone. So that `OneShot` keeps the
answer it gave for junk after a TAG block, `MalformedTagBlock`, which is
also `Streaming`'s, `parse` now reports it that way and no longer as
`MissingStartDelimiter`. A sentence sent with no checksum is now a frame
`OneShot` answers for: with `MissingChecksumDelimiter`, or with the
sentence when the checksum policy of the `OneShot` is `Optional`
(ADR-0023). Under that policy the two differ on that frame too, and
on one with a line end before its `*`, of which `OneShot` takes the
first line: `parse` takes no policy and requires the checksum.
