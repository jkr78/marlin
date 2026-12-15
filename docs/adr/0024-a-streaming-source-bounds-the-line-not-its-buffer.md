# A streaming source bounds the line, not its buffer

Until 0.4.0 `Streaming` had a maximum buffer size, 64 KiB unless the
caller set another. A feed that passed it together with the unconsumed
bytes dropped the oldest of them and queued a `BufferOverflow`. The
bound kept a stream that never completes a sentence from taking memory
without end. It also made what a stream yields depend on how the stream
was split into feeds. A capture of 709,858 bytes and 9,047 sentences,
fed whole to a source with the default maximum, yielded 837 sentences
and one error; fed in reads of 4 KiB with a pull after each, it yielded
all 9,047 (measured 2026-12-15). The lenient iteration of the Python
bindings skips the one error, so the loss was silent there.

From 0.4.0 the maximum is a maximum line length, set with
`Streaming::with_max_line_len` and 4096 bytes unless set. `feed` keeps
every byte it is given. An attempt that has not ended within the maximum
yields one `EnvelopeError::LineTooLong`, and scanning resumes at the
first byte past the maximum. `LinesCodec` of tokio-util bounds a line
protocol the same way, with its `max_length`.

What is decided beside that:

- Nothing bounds the buffer. A caller that pulls until `None` after
  every feed has one unfinished attempt and one feed unconsumed at
  most, and the buffer holds at most as many consumed bytes again. A
  caller that feeds without pulling holds all it has fed: its own read
  loop is the backpressure. A second bound for that caller would bring back the
  loss that depends on the split, for the one caller it serves.
- The maximum holds for every line, one that stands whole in the buffer
  included. A source reads an attempt through a window of the maximum
  and one byte more, as `LinesCodec` looks for its newline, so the
  answer is the same whether the rest of the attempt has arrived or
  not. Checking only the unfinished attempt would bound memory as well,
  and would yield a line of 70 KiB fed whole and report it fed in
  pieces. A fixed bound on every line also bounds what holds lines
  further on, such as a TAG block group assembler.
- Only an attempt counts. Bytes that begin none are skipped at the next
  pull, as before, however many they are.
- After the error the rest of the line is read as any bytes are, so it
  is skipped up to the next `$`, `!` or backslash. `LinesCodec` discards
  through the next line end. That takes a flag held across feeds, and
  it costs a good sentence that follows with no line end between; a
  faulty line already cost only itself here. The price is that a TAG
  block past the maximum is followed by a `MalformedTagBlock` and by
  its sentence with no TAG block, as for a stream that starts inside a
  TAG block.
- The error carries the maximum and no count of the bytes given up. The
  length of the line is not known when the error is raised, and a count
  of the bytes so far would depend on when the pull came.
- The default is 4096 bytes. The 64 KiB of the buffer was sized for
  feeds, since the buffer had to hold a read and a line; nothing ties
  the number to the read size now. The longest line of the capture is
  108 bytes, and NMEA 0183 limits a sentence to 82 characters. A source
  scans an unfinished attempt from its first byte at every pull, so the
  cost of one that never ends grows with the square of the maximum: fed
  a byte at a time with a pull after each, 3.5 ms at 4096 bytes and
  0.86 s at 64 KiB.
- `usize::MAX` sets no maximum, and a small value is taken as given: a
  maximum shorter than the lines of a stream makes each of them an
  error, and never a panic.
- The old names are removed, not given the new meaning.
  `Streaming::with_capacity` and `Parser::streaming_with_capacity` no
  longer compile, so a caller that passed a buffer size finds out. In
  the Python bindings `max_line_len` is keyword-only for the same
  reason: a positional `max_size` of 0.3 raises `TypeError`.
  `OneShot::with_capacity` stays, since there the name is true: an
  initial allocation.
- `feed` releases the consumed bytes when they are more than half of the
  buffer, which no longer has a maximum to measure against. A
  compaction then moves fewer bytes than it releases. The allocation
  does not shrink on its own.
- `OneShot`, `parse` and `parse_line` have no maximum. There the caller
  delimits the frame, so its length is the caller's choice already.

## Considered options

- Keep the buffer bound and document that a feed larger than it loses
  its own front. This is what 0.3 did. Dropped for the measurement
  above: a caller reading a file in one call loses nine sentences in
  ten.
- A maximum line length and a hard bound on the buffer, two settings.
  Dropped: see the first point above.

## Consequences

A caller that never pulls is no longer told so by an error; its memory
grows instead. A line longer than 4096 bytes, which 0.3 yielded under
its default, is `LineTooLong` until the caller raises the maximum.
