# A TAG block group is held whole, and its discard hands the lines back

NMEA 0183 4.10 (7.7) links lines into a TAG block group with a `g:`
field: a line number, a total and a group code. A parameter such as
`s:` or `d:` is given once for the group, on any line of it (7.9.6,
7.9.2), and feeds send `c:` on the first line alone. `OneShot`,
`Streaming` and `Parser` yield each line as sent, so the second
fragment of a grouped AIS message arrives with no `s:` and no `c:`.
Until 0.4.0 a caller that wanted the group linked the lines itself.

From 0.4.0 `TagBlockGroupAssembler` links them. What it does is decided
here:

- It is a type of its own, fed with every `Line` by the caller.
  `OneShot`, `Streaming` and `Parser` are unchanged. A held line is a
  copy, since a `Line` borrows from the buffer of the parser that
  yielded it. A line with no `g:` is answered `NotGrouped` and is not
  copied, so a feed with no groups pays for none. A group may also
  span the frames of `OneShot`, whose state ends with each frame.
- It holds the lines of a group until the last one arrives and returns
  them as one `TagBlockGroup`. The standard rules that no line of a
  group is used until all of it is checked (7.7). The cost is order:
  a group comes out after the ungrouped lines that arrived between its
  lines.
- A group is known by its group code alone. The later lines of a group
  usually carry `g:` and nothing else, so `s:` cannot be part of the
  key. One assembler takes the lines of one sender, as one
  `AisReassembler` takes the sentences of one receiver.
- The lines arrive in order, as fragments do for `AisReassembler`: the
  first line opens a group and replaces one open on its code, each
  later line is the next number with the same total, and anything else
  is an error for that line and discards the open group.
- A TAG block checksum stays advisory inside a group (ADR-0006). The
  standard voids a group when any TAG block checksum in it fails (7.5).
  The assembler yields the group and `TagBlockGroup::checksums_ok` says
  whether every one matched, so the strict rule is one test for the
  caller. A sentence whose own checksum fails never reaches the
  assembler, and its group does not complete.
- A discarded group is a queued record, `DiscardedGroup`, that carries
  the cause, the group code and the lines the group held. ADR-0011
  gives a discarded partial a count of fragments, because the fragments
  of half a message are of no use. The lines of half a group are whole
  lines that the caller would have had with no assembler: a feed that
  groups two AIS fragments with a status sentence loses a position
  report when the status line is lost, if the record only counts. The
  caller that follows 7.7 drops the lines, and the choice is its own.
- The record is not an error variant. It owns its lines, and no parser
  loop carries it, so it has its own method, `take_discard`. The errors
  of a fed line are `EnvelopeGroupError`, apart from `EnvelopeError`,
  which stays what parsing yields.
- Two limits bound the memory: the number of open groups, the oldest
  evicted when a new one opens with every slot full, and the number of
  lines in one group, a first line with a larger total being an error.
  The standard gives no limit. Time enters through `tick`, as it does
  for the reassembler (ADR-0004), with no age limit unless one is set.

The guarantee is the reassembler's, for lines: every line fed is
answered as not grouped, or ends in a complete group, in an error for
that line, in the lines of a discard record, or in an open group still
held.

Consequences: the queue of discard records has no limit and its
records own lines, so a caller drains it after every feed and every
tick, and a feed discards at most one group. A feed that interleaves
the groups of two senders on one group code yields replacements and
lines out of order, and is split by sender first. Whether real feeds
interleave so was not confirmed when this was decided.
`AisFragmentParser::next_tagged_message` in `marlin-ais` feeds an
assembler of its own (ADR-0022). `next_message` there and the parser of
`marlin-nmea-0183` pull sentences, never lines, and use none.

## Considered options

- Pass each line through at once with the parameters of its group
  filled in. It keeps the order sent and holds nothing. But `s:` may
  stand on any line, so the first line can leave before its `s:` is
  known, and a group that never completes is already half delivered.
- A `next_group` on `OneShot`, `Streaming` and `Parser`. Each would
  carry the state, `OneShot` across its frames, and every line would
  be copied or pulled by two paths.
- `s:` in the key. Only the first line of a group has it in the feeds
  seen.
- Lines in any order, counted until the total is reached, as two
  decoders in other languages do. A lost line then shows only when the
  group never completes, and a line of another group on the same code
  completes the wrong one.
- Void a group on a TAG block checksum mismatch, as 7.5 rules. ADR-0006
  turned that down for a line, for a reason that holds for a group.
- A record that counts the lines, as ADR-0011 has it. It throws away
  lines the caller had before it used the assembler.
- A limit on the queue of discard records, the oldest dropped. It
  trades a duty the caller can see for a loss it cannot, and breaks the
  guarantee.
- Owned twins of `Line`, `RawSentence` and `TagBlocks` for the held
  lines. The group holds the bytes as sent and reads them again, so a
  caller reads a held line with the types it knows.
