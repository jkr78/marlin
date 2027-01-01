# A tagged message has its TAG blocks beside it, and a group is used whole

`AisFragmentParser::next_message` yields an `AisMessage` and nothing of
the TAG blocks its sentences came with. Until 0.4.0 a caller that
wanted the receiver (`s:`) or the time (`c:`) of a message ran the
pipeline by hand: a source, the wrapper parser, `AisReassembler` and
the decode, and on a feed that groups its lines a
`TagBlockGroupAssembler` and its queue of discard records as well
(ADR-0019). From 0.4.0 a second pull, `next_tagged_message`, yields a
`TaggedAisMessage`: the message and the TAG blocks of the lines that
carried it. What it does is decided here:

- The TAG blocks travel beside the message, and `AisMessage` is
  unchanged. `decode_message` reads bits and could not fill a field
  there; one report heard by two receivers would stop comparing equal;
  and every message would pay for a copy that most callers never read.
- Each fragment brings the TAG block run of its line, or of every line
  of its TAG block group when its line is in one: of the lone TAG
  block runs and of the sentences that are not AIS too. The message
  reads them as one run in the order sent, the last occurrence of a
  TAG block field winning, as `TagBlocks` and `TagBlockGroup` read. A
  group stands once for a message and whole for each message in it.
- The run of a fragment waits in the reassembler, with the partial.
  `AivdmHeader` carries it, `feed_fragment` keeps its signature, and a
  partial that is discarded, for any cause, takes its TAG blocks with
  it in the one place that gives up its fragments. A caller that
  drives the reassembler by hand reads them from `ReassembledPayload`.
- It is a second pull, and `next_message` is as it was: it reads
  sentences, yields no TAG block and ignores `g:`. The tagged pull
  reads lines, through `LineSource`, a trait apart from
  `SentenceSource` so that a source of sentences alone still
  implements only that one. A parser is driven by one of the two.
- A group is used whole or not at all, as NMEA 0183 4.10 (7.7) and IEC
  61162-450 (edition 1.1, 8.9.4) rule, with no switch. The lines of a
  discarded group are not decoded: `AisError::GroupDiscarded` carries
  the record, which has the lines. A line whose `g:` field cannot be
  used is not decoded: `AisError::Group`. A caller that would sooner
  have every message than the TAG blocks of its group has
  `next_message`.
- The TAG blocks come with a decoded message only. An error is what it
  was.
- The record of a discarded group is boxed in `AisError`: it owns its
  lines. The error is 16 bytes where the test that ADR-0011 names held
  it to 8; the error of a line alone takes it to 12, and unboxed the
  record would take it to 56. A payload below its floor has since
  taken it to 24: that error names a message type and two bit counts,
  each a `usize` as every bit count of the crate is, so that a caller
  compares one with a `*_BITS` constant as it is.
- A TAG block checksum stays advisory in a group that is used
  (ADR-0006). `TaggedAisMessage::tag_blocks` gives the run, and its
  `checksums_ok` is the strict rule of the standard as one test for the
  caller.
- What a line gives comes before the discard records it queued, as it
  does for the reassembler (ADR-0011) and for the assembler fed by
  hand (ADR-0019): a group of one line that replaces an open group
  yields its messages, then the record of that group.
- `Nmea0183Parser` has no such pull. A sentence there needs no
  reassembly, so a caller pulls lines, feeds an assembler and calls
  `decode_with` with the TAG blocks in hand, in a loop of about ten
  lines; and no consumer read a TAG block there.

Consequences: `next_message` copies the run of each tagged fragment
and never reads it. A message of a group comes out after the messages
that arrived between the lines of that group. A feed that groups two
fragments with a status sentence loses the position report on the
tagged pull when the status line is lost. One parser still takes the
lines of one receiver and of one sender, as the reassembler and the
assembler each ask. No
consumer had a feed with groups when this was decided: the group half
rests on the feeds that ADR-0019 was decided on, which were read and
not run.

## Considered options

- A field on `AisMessage`. One pull, and `is_own_ship` is a fact of the
  envelope that already sits there. Turned down for the three reasons
  above.
- An accessor on the parser, read after a pull. No copy, but state
  that a caller can read at the wrong moment.
- TAG blocks on errors too. The one consumer that carried a time
  beside an error never read it.
- A decoder that the caller pushes lines into. It breaks the `feed`
  and pull loop every layer shares.
- Documentation of the hand loop, as ADR-0019 chose for the envelope.
  There the loop is short. Here it is an assembler, a reassembler, two
  queues of discard records and the decode.
- A generic `Tagged<T>` in the envelope. It would serve a second
  typed parser, and that one has no such pull.
- `next_line` on `SentenceSource`. It breaks an outside implementor
  and asks lines of a source that has none.
- A mode set at construction, or a second parser type. One method
  would mean two things, or every constructor would exist twice.
- Decode the lines of a discarded group with the TAG blocks they have,
  or a switch for it. ADR-0019 hands the lines back so that a caller
  may choose; a parser has to choose, and it follows the standard.
- A second feed on the reassembler for a fragment with its run. The
  untagged pull would pay for no copy, and two feeds would have to be
  kept alike.
