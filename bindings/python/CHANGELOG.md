# Changelog

All notable changes to `marlin-py` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `marlin.ais.BaseStationReport`, the body class of a Type 4 and of a
  Type 11, with the type tags `"type4"` and `"type11"`. Both message
  types arrived as `Other`. `utc_date_time` is a
  `marlin.ais.UtcDateTime`, a value type of six field states (`year`,
  `month`, `day`, `hour`, `minute`, `second`) that takes its arguments
  in position too, as `Eta` does. `transmission_control` is a
  `marlin.ais.TransmissionControl`, `STOP` (0) or `REQUEST` (1).
  `marlin.dataclasses` has the mirrors `BaseStationReport` and
  `UtcDateTime`. See the `marlin-ais` changelog.
- `marlin.ais.SatelliteMessage`, the body class of a Type 27, the AIS
  satellite message, with the type tag `"type27"`. The message type
  arrived as `Other`. `speed_over_ground_kn` and
  `course_over_ground_deg` are `FieldState[int]` in whole knots and
  whole degrees, where `PositionReportA` has `FieldState[float]` under
  the same names. `position_latency` is a `marlin.ais.PositionLatency`,
  `LESS_THAN_5_SECONDS` (0) or `GREATER_THAN_5_SECONDS` (1), and the
  constructor defaults it to `LESS_THAN_5_SECONDS`, the wire code 0.
  `marlin.dataclasses` has the mirror `SatelliteMessage`. A payload
  longer than 96 bits decodes to the body of its first 96: receivers
  also hand the message over at 168 bits. See the `marlin-ais`
  changelog.
- `marlin.ais.TypeTag`, the `Literal` of the fourteen strings that
  `AisMessage.type_tag` returns and the constructor takes: `"type1"`,
  `"type2"`, `"type3"`, `"type4"`, `"type5"`, `"type9"`, `"type11"`,
  `"type18"`, `"type19"`, `"type21"`, `"type24a"`, `"type24b"`,
  `"type27"` and `"other"`. It is an alias to
  annotate with, as `marlin.field.Kind` is. A later version can add a
  string, for a message whose type tag is `"other"` today.
- `marlin.nmea.PrdidVariant`, the `Literal` of the three strings that
  `Prdid.variant` returns: `"pitch_roll_heading"`, `"roll_pitch_heading"`
  and `"raw"`. It is an alias to annotate with, as `marlin.field.Kind`
  is.
- `marlin.envelope.ChecksumPolicy`, the checksum policy of a parser,
  with `REQUIRED` and `OPTIONAL`, and a keyword-only argument `checksum`
  on `OneShotParser`, `StreamingParser`, `AisParser.one_shot`,
  `AisParser.streaming`, `Nmea0183Parser.one_shot` and
  `Nmea0183Parser.streaming`. A parser built with
  `checksum=ChecksumPolicy.OPTIONAL` yields a sentence that has no
  checksum, with `checksum_ok` `False`. Such a sentence raised
  `EnvelopeError` with the variant `"missing_checksum_delimiter"`, from
  an `AisParser` as the cause of an `AisError`. It ends at a line end,
  and in a one-shot parser at the end of the frame too. A checksum that
  is there must match under either checksum policy.
  `ChecksumPolicy.REQUIRED` is the default, and a parser built without
  the argument answers as it did. `parse` and `parse_line` take no
  checksum policy and require the checksum.
- `AisParser.next_tagged_message()` and `AisParser.tagged(strict=False)`
  yield each message as a `marlin.ais.TaggedAisMessage`: `message`, the
  `AisMessage`, and `tag_blocks`, a `marlin.envelope.TagBlocks` with the
  TAG blocks of the lines that carried the message. `tag_blocks.source`
  and `tag_blocks.unix_time` are the `s:` and the `c:` of the message.
  A parser is driven by one of the two pulls; `next_message()` and
  `for msg in parser` are unchanged, yield no TAG block and ignore `g:`.
  - The pull assembles TAG block groups, the lines a `g:` field links.
    The lines of a group are held until its last line arrives, and each
    message of the group comes with the TAG blocks of every line of it,
    so a feed that sends `s:` and `c:` on one line of a group gives
    them to the message.
  - A group is used whole or not at all. A line that cannot join the
    group its `g:` field claims raises
    `marlin.envelope.EnvelopeGroupError` and is not decoded. An open
    group that is discarded raises `marlin.ais.GroupDiscardedError`, an
    `AisError` whose `group` is the discard record, a
    `DiscardedGroup` with the lines the group held; none of them is
    decoded. Lenient iteration skips both.
  - `AisParser.one_shot` and `AisParser.streaming` take the
    keyword-only arguments `max_open_groups`, `max_group_lines` and
    `group_timeout_ms`, the limits and the age limit of the groups.
    One clock serves `timeout_ms` and `group_timeout_ms`:
    `tick(now_ms)` discards the partials and the open groups past
    their age limits, and the auto clock is read by a tagged pull when
    either is set. `next_message()` reads it for `timeout_ms` alone, as
    before.
  - `TaggedAisMessage` has no dataclass mirror:
    `marlin.dataclasses.to_dataclass` raises `TypeError` for one. Its
    `message` and its `tag_blocks` each convert.
- `marlin.ais.TransmitPower` (`HIGH = 0`, `LOW = 1`) and the plain
  property `transmit_power` on `PositionReportA` and
  `PositionReportB`: the transmit power bit that edition 6 of ITU-R
  M.1371 takes from the spare bits of Types 1 to 3 and of Type 18. The
  keyword defaults to `TransmitPower.HIGH`. A station built to an
  earlier edition sends zero there and reads as `HIGH`, whatever its
  power.
- `marlin.ais.VdesCapabilities` (`AIS_ONLY`, `ASM`, `ASM_VDE_TER`,
  `ASM_VDE_TER_VDE_SAT`, ints 0 to 3) and the plain property
  `StaticDataB24B.vdes_capabilities`: which parts of the VHF data
  exchange system a station declares it supports, in the last two bits
  of Type 24 Part B, which were spare before edition 6. The keyword
  defaults to `VdesCapabilities.AIS_ONLY`.
- `marlin.ais.ManufacturerId` and the property
  `StaticDataB24B.manufacturer_id`: the 42-bit identification field of
  Type 24 Part B read as edition 4 of ITU-R M.1371 and later define it.
  Its properties are `mnemonic_code` (`FieldState[str]`, up to three
  characters), `unit_model_code` (`FieldState[int]`, 1 to 15) and
  `unit_serial_number` (`FieldState[int]`), the last two not available
  on 0. The class is frozen and hashable, compares by value, and each
  keyword takes `FieldState[T] | T | None` and defaults to
  `FieldState.NotAvailable()`. `vendor_id` is unchanged and reads the
  same bits as the seven characters of text a station of edition 2 or
  3 sends; both are decoded every time, and nothing in the message
  says which the station meant. `marlin.dataclasses.ManufacturerId` is
  the dataclass mirror.
- `AidToNavigationReport.label` (`FieldState[str]`): the text a Type 21
  report asks to be shown in place of the name. Edition 6 makes a name
  extension that starts with `@@@` a label; the property holds what
  follows the `@@@` and is `FieldState.NotAvailable()` otherwise, which
  is also the keyword's default.
- `marlin.ais.ShipType`, `ShipCategory`, `HazardCategory` and
  `ShipSubtype`: the ship type of ITU-R M.1371-6 Table 51.
  `ShipType(code)` takes a code from 1 to 99 and raises `ValueError` for
  any other. `category` is one of 27 `ShipCategory` members (what the
  ship is, or what it is engaged in). `hazard` is the `HazardCategory`
  `X`, `Y`, `Z` or `OS`, and `subtype` one of 24 `ShipSubtype` members
  (an ice breaker, a cruise ship, a container ship); each is `None`
  where the code states none. `code` and `int(ship_type)` are the code.
  A `ShipCategory` member's int is the lowest code of its ship
  category, a `HazardCategory` member's int is the second digit, and a
  `ShipSubtype` member's int is its code.
- `marlin.klv.packets(data, *, strict=False)`: splits a buffer that
  holds several packets, a PES payload or a file of recorded metadata,
  into its packets before `decode`. It iterates `Packet`, a read-only
  class with `key`, `value`, `bytes` (the whole packet, which is what
  `decode` takes) and `offset`. It reads the key and the outer length of
  each packet and no item, so it yields every packet whatever its key,
  and a packet that `decode` refuses does not lose the ones after it.
  Lenient iteration, the default, skips the bytes that cannot be framed
  as a packet, a packet cut short at the end of the buffer included.
- `marlin.klv.KlvSplitError`, a `KlvError`: what `packets(data,
  strict=True)` raises at those bytes, with `variant` (`"not_a_key"`,
  `"truncated"`, `"length_overflow"`), `offset` and `count`. `next()` on
  the iterator resumes after them. A caller that reads a stream in
  chunks stops at the first `"truncated"` and carries `data[offset:]`
  over to the next chunk; the guide has the loop.
- `marlin.klv.KlvDecodeError`, a `KlvError`: what `decode` and
  `precision_timestamp_us` raise; see Changed.
- `KlvDecodeError.variant` `"repeated_tag"`: Tag 1 or Tag 2 occurs more
  than once in the set; see Changed.
- `KlvDecodeError.variant` `"trailing_bytes"` and `"item_overrun"`: the
  input holds bytes after the end the outer length declares, or an item
  runs past that end; see Changed.
- `KlvDecodeError.variant` `"bad_tag"`: the tag of an item has a leading
  `0x80` byte or is above 2**32 - 1; see Changed.
- `marlin.klv.tag_name` takes a number up to 2**32 - 1 and returns
  `None` for one no typed tag has. A number above 255 raised
  `OverflowError`; one above 2**32 - 1 still does.
- `marlin.envelope.TagBlocks` and `TagBlock`: a TAG block run and one
  TAG block of it. A `TagBlocks` holds its `TagBlock` objects in the
  order sent, with `len()`, an integer index, iteration, `reversed()`
  and `in`, and is what `RawSentence.tag_blocks` holds; see Changed. It
  takes no slice: `tuple(run)` gives a tuple. A `TagBlock` has
  `content`, `checksum_ok` (whether the TAG block's own checksum
  matched; a mismatch never rejects the sentence), `source` (the `s:`
  field as sent), `unix_time` (the `c:` field as sent, in seconds or
  milliseconds as the sender wrote it; `None` when it is not a whole
  number below 2**64) and `fields` (every `(code, value)` pair). A
  `TagBlocks` has `source`, `unix_time` and `fields` for the whole run,
  `checksums_ok` (whether every checksum matched) and `bytes` (the run
  as sent). When `s:` or `c:` is given more than once, in one TAG block
  or in several, the last one is read: on a sentence a relay re-tagged,
  `source` is the relay's and the receiver's is `tag_blocks[0].source`.
  `marlin.dataclasses.TagBlock` is the dataclass mirror of a `TagBlock`.
  A `TagBlocks` has none: `to_dataclass` turns it into a tuple of
  `TagBlock` mirrors, which holds none of what a `TagBlocks` reads for
  the whole run.
- `next_line()` and `lines(strict=False)` on
  `marlin.envelope.OneShotParser` and `StreamingParser`, and
  `marlin.envelope.parse_line()`: a line is a `RawSentence`, or a
  `TagBlocks` for a lone TAG block run, TAG blocks with no sentence
  after them, which a feed sends as a line of a `g:` group or to carry
  a time for the sentence on the next line. `for sentence in parser`,
  `iter()` and `next_sentence()` still yield sentences only, and
  `parse()` still raises for a lone run; its content was lost to them.
  A lone run is not attached to the sentence after it, and a parser
  does not assemble a TAG block group. `lines()` has lenient and
  strict iteration, as `iter()` does. `marlin.envelope.Line` is the
  type alias for a line: `RawSentence` or `TagBlocks`.
- `marlin.envelope.TagBlockGroupAssembler` assembles TAG block groups,
  the lines that a `g:` field links. `feed(line)` takes every line a
  parser yields and returns a `Grouped`: `Grouped.NotGrouped()` for a
  line with no `g:` field, `Grouped.Held()` for a line of a group that
  waits for more, and `Grouped.Complete(group)` for the last line of a
  group; `kind` is `"not_grouped"`, `"held"` or `"complete"`. A
  `TagBlockGroup` has its `code`, its `lines` (each a `RawSentence` or
  a `TagBlocks`), and `source`, `unix_time`, `fields` and
  `checksums_ok` read across every TAG block of every line, the last
  `s:` and `c:` winning: the second fragment of a grouped AIS message
  has the source and the time that were sent on the first line.
  - `feed` raises `marlin.envelope.EnvelopeGroupError`, a `MarlinError`
    and no `EnvelopeError`, for a line that claims a group and cannot
    join it. `variant` is `"invalid_grouping"`, `"line_out_of_order"`
    or `"too_many_lines"`, and `total` and `max_lines` are set for the
    last and `None` for the other two. A `TagBlocks` is taken as a lone
    TAG block run, so the line is fed and never the `tag_blocks` of a
    sentence; an empty one raises `ValueError`.
  - A group that is given up is a `DiscardedGroup` from
    `take_discard()`, with its `cause` (`"replaced"`, `"timed_out"`,
    `"evicted"` or `"out_of_order"`), its `code` and the `lines` it
    held. Take the records after every `feed` and every `tick`: the
    queue has no limit.
  - The constructor takes `max_open_groups` (16), `max_lines` (16) and
    `timeout_ms` (`None`, no timeout), each by keyword only, and
    `timeout_ms` can be assigned.
    `tick(now_ms)` advances the clock; the assembler reads none.
    `open_groups` and `held_lines` count what is held.
  - `Grouped`, `TagBlockGroup` and `DiscardedGroup` compare and hash by
    what they hold. They and `Grouping` have no dataclass mirror:
    `marlin.dataclasses.to_dataclass` raises `TypeError` for one, and
    the lines of a group convert one by one.
- `grouping()` on `marlin.envelope.TagBlocks` and `TagBlock`: the `g:`
  field as a `Grouping` with `line`, `total` and `code`, `None` without
  one. It is a method and no property because it raises
  `EnvelopeGroupError` for a `g:` field that does not read; `as_dict()`
  and the dataclass mirrors do not carry it.
- `marlin.ais.AisMessage.repeat_indicator`: the repeat indicator of the
  message, 0 to 3, for every message type including `Other`. The
  constructor takes it as an optional fourth argument, 0 by default.
  The dataclass mirror has the same field with the same default, so
  `dataclasses.asdict()` of an `AisMessage` has one more key, and
  `repr()` shows it.
- `marlin.envelope.StreamingParser.clear()` discards every buffered
  byte, for a caller that feeds one datagram at a time, and returns
  the number of unconsumed bytes it dropped.
- A one-shot parser accepts a sentence that several TAG blocks precede.
  `marlin.envelope.parse()` and `OneShotParser` return it with all of
  them in `tag_blocks`, as `StreamingParser` does, and
  `Nmea0183Parser.one_shot()` and `AisParser.one_shot()` decode it. They
  raised `EnvelopeError`; `AisParser` raised `AisError` with it as the
  cause.
- `OneShotParser.next_sentence()` returns `None` for a frame of two or
  more well-formed TAG blocks and no sentence, where it raised
  `EnvelopeError` (`variant` `"malformed_tag_block"`). The one-shot
  `Nmea0183Parser` and `AisParser` follow.
- `marlin.nmea.Nmea0183DecodeError` has a `variant`, typed as a
  `Literal` in the stub: `"not_enough_fields"` for a sentence below the
  floor of its decoder, and `"wrong_sentence_type"` for the error
  described under Changed (BREAKING).
- Each `decode` function of `marlin.nmea` has a docstring, at runtime
  and in the stub.
- `MarlinError`, `marlin.envelope.EnvelopeError`, `marlin.ais.AisError`
  and `marlin.ais.ReassemblyError` have a docstring, at runtime and in
  the stub. `help()` and an editor showed none. The docstring of
  `EnvelopeError` lists its eight `variant` tags.
- `marlin.ais.PartialDiscardedError`, a subclass of `ReassemblyError`
  that an `AisParser` raises once for each partial the reassembler
  discards, and `marlin.ais.DiscardedPartial`, the discard record it
  gives as `partial`: the `cause`, a `marlin.envelope.DiscardCause`
  string, `fragments`, how many fragments the partial held, its
  `channel` as one byte or `None`, and its `sequential_id`. A caller
  that counted discards by the text of the message reads the record.
  The message is unchanged, and `except ReassemblyError` catches a
  discard as before. A `ReassemblyError` that is no
  `PartialDiscardedError` is a fragment out of order.
- `marlin.envelope.DiscardCause`, the `Literal` of the four strings
  that `DiscardedGroup.cause` and `marlin.ais.DiscardedPartial.cause`
  return: `"replaced"`, `"timed_out"`, `"evicted"` and
  `"out_of_order"`. It is an alias to annotate with, as
  `marlin.field.Kind` is. A later version can add a string.
- `marlin.ais.BitReader.skip` and `BitReader.position`. `skip(n)`
  moves the cursor `n` bits on and reads none of them; `n` has no limit
  of 64, so `skip(100)` passes over a field that `u(100)` refuses.
  `position()` is the cursor, in bits from the start of the payload. A
  read or a skip past the end moves the cursor as one before the end
  does, so the position can be above `total_bits`.
- `marlin.nmea.decode`, `decode_gga` and `Nmea0183Parser` decode a GGA
  of 13 fields, where they raised `Nmea0183DecodeError` with the
  variant `"not_enough_fields"`: a sentence that ends before the field
  of `Gga.dgps_station_id`, which is then `FieldState.NotAvailable()`.
  The fields are read by position, so a GGA of 13 fields has an age
  and no station ID. A GGA of 12 fields or fewer raises as it did,
  with "expected at least 13 fields" in its message. See the
  `marlin-nmea-0183` changelog (ADR-0034).
- `marlin.ais.PayloadBelowFloorError`, a subclass of `AisError`, for a
  payload below the floor of its message type. `msg_type`,
  `floor_bits` and `total_bits` are the message type of the payload,
  the floor and the number of bits in the payload, so a caller counts
  such payloads by message type. An `AisParser` raised a plain
  `AisError` for one, and `except AisError` catches it as before. It
  pickles with its attributes. See the `marlin-ais` changelog.

### Fixed

- The links of the package's page on PyPI open. The README's links to
  the guide and to the crates are relative, and PyPI resolves no
  relative link, so the four crate links of the 0.3.0 page are dead.
  The release build now points each one at the tag of the release on
  GitHub.
- The guide said to match `Unknown` "to forward those sentences
  elsewhere". An `Unknown` holds the talker and the sentence type and
  none of the fields, so the guide now says that, and points to a
  `marlin.envelope` parser for the sentence itself.
- The guide said that an `AisParser` filters non-AIS sentences out.
  Lenient iteration skips them, and the guide now says so;
  `next_message()` and strict iteration raise `AisError` for one.
- A comment in the guide said that an `Nmea0183Parser` filters AIVDM
  out. It yields an `Unknown` for one, and the comment now says so.
- The guide said twice that lenient iteration over an `AisParser`
  shows only decoded AIS messages. It yields a message that the
  bindings do not decode too, with an `Other` body, and the guide no
  longer says "decoded". The second place, a comment, also said that
  the parser filters NMEA sentences out; it says that they are
  skipped.
- The docstring of `marlin.ais.Other` says that a Type 24 with a
  reserved part number arrives as one too, which it left out.
- The guide says that a Type 24 with a reserved part number arrives
  as `Other` too, which it left out.
- The docstring of `AisParser` says that a `clock` string other than
  `"auto"` or `"manual"` raises `ValueError`, and no longer says that
  the clock is never advanced when no age limit is set: `tick()`
  advances a manual clock then too.
- The README said that every exception is importable from `marlin`.
  Only `MarlinError` is, and the Errors section now names the submodule
  of each of the others.
- The docstring of `marlin` lists `marlin.klv`, `marlin.dataclasses`
  and `marlin.aio` among the submodules, which it left out.
- The package summary on PyPI and the first line of the docstring of
  `marlin` name the MISB ST 0601 KLV codec, which they left out. The
  package keywords gain `klv`, `misb` and `st0601`.
- The stubs of `marlin.nmea.UtcTime`, `UtcDate` and `Unknown` and of
  `marlin.klv.TagInfo` declare `__eq__` and `__hash__`, which the
  classes had and the stubs left out.
- A streaming parser (`StreamingParser`, `AisParser.streaming`,
  `Nmea0183Parser.streaming`) reported `"buffer_overflow"` when nothing
  was lost: every byte dropped to make room had already been pulled
  past. It showed on good input when each `feed` was near half of
  `max_size`, such as 32 KiB reads at the default 64 KiB. No `feed`
  raises an error now: the maximum bounds a line; see Changed.
- Lenient iteration (`for msg in parser`, or `parser.iter()` without
  `strict=True`) skips a `MarlinError` and raises any other exception.
  It used to skip every exception: an `AisParser` on the automatic
  clock looped for as long as `time.monotonic_ns` kept raising, and
  swallowed a `KeyboardInterrupt` raised there. Strict iteration is
  unchanged.
- The stub docstring of `KlvError` listed `"other"` as a `variant`,
  which no released version can produce, and the stub typed
  `EnvelopeError.variant` as `str`. The docstring drops `"other"` and
  the stub is a `Literal` of the eight tags. A Rust error the bindings
  do not name, which `"other"` stood for, raises the `RuntimeError` for
  an unsupported variant, a bug in the bindings to report.
- The variant classes of `FieldState`, `RateOfTurn`, `Timestamp` and
  `Type24BExtent` (`FieldState.Value`, `Timestamp.Second` and the nine
  others) have a docstring at runtime, the one their stub gives.
  `help()` and `__doc__` showed none.
- The docstring of the `marlin.field` stub showed a setter on an AIS
  property. Only `marlin.klv.St0601` has setters; the example now uses
  one of its properties.
- An editor and `help()` showed different words for 45 classes,
  methods and functions, because the stub docstring and the runtime
  one were written apart: 26 of `marlin.ais`, 13 of `marlin.envelope`,
  4 of `marlin.klv` and one each of `marlin.field` and `marlin.nmea`.
  Each stub docstring now has the words of the runtime one. The
  runtime docstrings changed too, where the stub alone was right:
  `FieldState`, `RateOfTurn`, `Timestamp`, `Type24BExtent` and
  `Grouped` say that they are not instantiable, `PositionReportA` and
  `StaticAndVoyageA` give the over-range bound of
  `speed_over_ground_kn` and of `draught_m`, `AltitudeSensor` and
  `AtonType` name their message type, and `KlvEncodeError` names
  `"at_least"` as a `kind`. The words "binding class for" and the name
  of a Rust type after them left the 46 class docstrings of
  `marlin.ais` and `marlin.nmea` that had them. No class docstring
  cites an ADR, and no body class of `marlin.ais` calls its fields a
  payload.
- The docstrings of `marlin.ais.BitReader`, of its `string` method and
  of `marlin.nmea.Prdid` are written for a Python reader. They named
  Rust types and described how the binding is built. `help(BitReader)`
  says what to pass it. `help(Prdid)` says that the class is not
  instantiable, and names the three strings of `variant` and the three
  classes of `body`.
  `marlin.nmea.Psxn` calls itself a message, as the other message
  classes of `marlin.nmea` do; it said payload.
- Ten class docstrings of `marlin.nmea` called a property a field, as
  in "Every field but `talker` is a `FieldState`": `Gga`, `Gll`, `Hdg`,
  `Rmc`, `Tll`, `Ttm`, `Vtg`, `Psxn`, `PrdidPitchRollHeading` and
  `PrdidRollPitchHeading`. They say "property"; a field is a wire
  field. The docstring of `Psxn` said that the six data fields decode
  into five motion quantities. They give `roll_deg`, `pitch_deg` and
  `heave_m`; `id` and `token` come before them in the sentence.
- The module docstring of `marlin.dataclasses` called a property of a
  binding class a field, in "Enum-typed fields" and "the same field
  names as its binding class". It says "property" for what the binding
  class has and "field" for what the dataclass mirror has. The
  docstrings of `Eta`, `Dimensions` and `StaticAndVoyageA` there said
  "member" for a field of the mirror.
- Nine class docstrings of `marlin.ais` called a property an
  attribute: `AidToNavigationReport`, `Dimensions`, `Eta`,
  `ExtendedPositionReportB`, `PositionReportA`, `PositionReportB`,
  `SarAircraftPositionReport`, `StaticAndVoyageA` and
  `StaticDataB24B`. They say "property", and four of them no longer
  call a property of `Dimensions` or `Eta` a member. A constructor
  sentence names what the constructor takes: an argument of
  `Dimensions` and `Eta`, which take theirs in position too, and a
  keyword of a message class. The guide and the module docstrings of
  the `marlin.ais` and `marlin.field` stubs say "property" too.
- The stubs type what `iter()` and a `for` loop over a parser return as
  a `collections.abc.Iterator` of what it yields, such as
  `Iterator[AisMessage]`. They named a class for it (`_AisIterator`,
  `_NmeaIterator` or `_EnvelopeIterator`) that the runtime does not
  have. The class of the iterator carries a Python name, that of what it
  yields: `type(iter(parser)).__name__` reads `AisMessageIterator`,
  `Nmea0183MessageIterator` or `RawSentenceIterator`, where it read
  `PyAisIterator`, `PyNmeaIterator` or `PyEnvelopeIterator`. No public
  module exports these classes.
- Every exception of marlin names the module that it is imported from.
  `type(error).__module__` is `"marlin.envelope"` for an `EnvelopeError`,
  where it was `"_core"` for every one, so a traceback reads
  `marlin.envelope.EnvelopeError: ...`, where it read
  `_core.EnvelopeError: ...`. `pickle` finds the class by that name, so
  an exception pickles, with `variant` and its other attributes, and a
  worker process of `multiprocessing` or of `concurrent.futures` hands
  one back to its parent, where `pickle.dumps` raised `PicklingError`.
  `pickle` does not carry `__cause__`, as for any exception: the
  `EnvelopeError` behind an `AisError`, and its `variant`, stay in the
  worker. A `PartialDiscardedError` or a `GroupDiscardedError` that the
  bindings raise does not pickle: its `partial` or its `group` is a
  binding class, and no binding class pickles.
- A read of `marlin.ais.BitReader` no longer costs time in proportion
  to the cursor. Each read walked from the start of the payload to the
  cursor, so reading a payload to its end was quadratic in its length:
  a payload of a million bits, read 8 bits at a time, took 40 s and
  takes 0.01 s. The payload does not bound the cursor, and a read far
  past the end cost the same walk. `help(BitReader)` stated that cost
  and no longer does.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- `AisParser.one_shot` and `AisParser.streaming` take `clock` by keyword
  alone, and `None` is not a clock mode. The signature is
  `clock: ClockMode = "auto"`: a parser built without `clock` has the
  auto clock, as it had. `clock=None`, which meant `"auto"`, raises
  `TypeError`, and so does a `clock` passed by position, as in
  `AisParser.streaming(60_000, "manual")`. The stub says the same, where
  it typed a positional `clock: ClockMode | None`, so a type checker
  reports both calls.
- `marlin.nmea.Nmea0183DecodeError` replaces `marlin.nmea.DecodeError`:
  the exception has the name of the Rust enum it binds (ADR-0010).
  What raises it and its message are unchanged; a `repr()` and a
  traceback print the new name. The old name is removed: an import
  of it raises `ImportError`, and `marlin.nmea.DecodeError` raises
  `AttributeError`, in an `except` clause only when an exception
  reaches that clause.
- A sentence decoder of `marlin.nmea` takes a sentence of its own
  sentence type and no other. `decode_gga`, `decode_gll`, `decode_hdg`,
  `decode_hdt`, `decode_rmc`, `decode_tll`, `decode_ttm`, `decode_vtg`,
  `decode_psxn` and `decode_prdid` raise `Nmea0183DecodeError`
  (`variant` `"wrong_sentence_type"`) for a sentence of another
  sentence type, with a message such as "expected sentence type HDT,
  got GGA". Each read the fields of any sentence that had enough of
  them: `decode_hdt` on a GGA sentence returned
  `Hdt(talker=b'GP', heading_true_deg=FieldState.Value(123519.0))`.
  `decode_prdid` with `PrdidDialect.UNKNOWN`, which never raised,
  raises for a sentence that is not PRDID. A sentence that has too few
  fields as well raises for its sentence type. `decode`, `decode_with`
  and `Nmea0183Parser` pick the decoder by the sentence type and never
  raise the variant.
- A latitude or longitude is read only in the form the standard gives
  the field: two digits of degrees for a latitude and three for a
  longitude, two digits of minutes below 60, then an optional decimal
  point and a fraction of minutes of any number of digits (`ddmm[.mm]`,
  `dddmm[.mm]`), with no sign. Any other text is
  `FieldState.Invalid(None)` in the `latitude_deg` or
  `longitude_deg` of `Gga`, `Gll`, `Rmc` and `Tll`, where `807.038,N`,
  `1131.000,E`, `7.5,E`, `+4807.038,N`, `4860.000,N` and `4875.000,N`
  were values. A value can differ in its last place from the one 0.3
  gave: `4807.038,N` is `48.1173`, where it was `48.11729999999999`.
  See the `marlin-nmea-0183` changelog.
- The magnitude of a paired field is read only with no sign. A
  magnitude that starts with `-` or `+` is `FieldState.Invalid(None)`
  in the `deviation_deg` and `variation_deg` of `Hdg` and in the
  `magnetic_variation_deg` of `Rmc`, as it is in a latitude or
  longitude. A minus and the letter both turned the value: `-2.5,W`
  was `2.5` and `-2.5,E` was `-2.5`. A plus changed nothing and is
  invalid all the same. A field that is a number with no letter keeps
  its sign, and the next entry gives nine such fields a range that
  starts at 0. See the `marlin-nmea-0183` changelog.
- A heading, a course or a bearing is a value only from 0 to 360, and a
  deviation or a variation only with a magnitude up to 180 (ADR-0032).
  A number outside the range is `FieldState.Invalid(None)`: in
  `Hdt.heading_true_deg`, `Hdg.heading_magnetic_deg`,
  `Rmc.course_true_deg`, `Vtg.course_true_deg`,
  `Vtg.course_magnetic_deg`, `Ttm.bearing_deg`, `Ttm.course_deg` and
  the `heading_deg` of `PrdidPitchRollHeading` and
  `PrdidRollPitchHeading` below 0 or above 360, and in
  `Hdg.deviation_deg`, `Hdg.variation_deg` and
  `Rmc.magnetic_variation_deg` above 180. `999`, `720.0` and `-5` were
  headings, and `999.5,E` was a variation of `999.5`. `360.0` stays the
  value `360.0`, and `-0.0` stays a value. A constructor still takes
  any number (ADR-0028). See the `marlin-nmea-0183` changelog.
- A number is a value only beside its defined field, the letter that
  the sentence definition fixes after it (ADR-0033): `T` for
  `Hdt.heading_true_deg`; `T`, `M`, `N` and `K` for
  `Vtg.course_true_deg`, `Vtg.course_magnetic_deg`, `Vtg.speed_kn` and
  `Vtg.speed_kmh`; `M` for `Gga.altitude_m` and
  `Gga.geoid_separation_m`. Beside another letter the property is
  `FieldState.Invalid(code)` with the byte of that letter, and beside
  an empty field or one of two or more bytes it is
  `FieldState.Invalid(None)`. These fields were never read:
  `HEHDT,123.4,M` gave a true heading of `123.4`, and a GGA altitude of
  `545.4,F` was `545.4`. Either case of the letter is taken. An empty
  number is `FieldState.NotAvailable` whatever stands beside it, as
  before. See the `marlin-nmea-0183` changelog.
- `marlin.ais.AisMessage()` raises `ValueError` for a `type_tag` that is
  not one of the `marlin.ais.TypeTag` strings, where it took any `str`;
  the message lists the fourteen. The stub types the `type_tag` argument
  and property as `TypeTag`, and the `AisMessage` of
  `marlin.dataclasses` types its `type_tag` field with it, where all
  three said `str`. So a type checker reports a `str` passed as the
  `type_tag` of the constructor or of the dataclass mirror, and a
  `match` on `type_tag` is exhaustive with the fourteen strings. In strict
  mode it also reports a comparison of `type_tag` with a string outside
  the `Literal`. A message from a parser has the `type_tag` it had, and
  the dataclass mirror takes at runtime what it took; the annotation of
  its `type_tag` field now resolves to the `Literal`.
- `marlin.ais.AisMessage()` raises `TypeError` for a `body` that is no
  instance of a body class, and `ValueError` for a `type_tag` that the
  class of the body does not take, where it took any object as the
  message body and any type tag over it. A `PositionReportA` takes
  `"type1"`, `"type2"` or `"type3"`, and every other body class takes
  one type tag: `"type1"` over a `StaticDataB24A` raises, and so does
  `"other"` over a `PositionReportA`. The `TypeError` lists the body
  classes, and the `ValueError` names the type tags the class takes.
  `to_dataclass` no longer raises `TypeError` for an `AisMessage` whose
  body is no message body, since none can be built. The constructor
  does not hold `repeat_indicator` to 0 to 3 and checks nothing the
  body holds (ADR-0028). A message from a parser is unchanged.
- A float property reads the double the decoder holds, where it read a
  32-bit float widened to a double (ADR-0027). A decoded 12.3 kn reads
  `12.3` and equals `12.3`, where it read `12.300000190734863`;
  `repr()` and JSON from `dataclasses.asdict()` lose the same digits.
  That is every float property of `marlin.nmea` but a latitude or a
  longitude, which read a double before, and in `marlin.ais`
  `speed_over_ground_kn`, `course_over_ground_deg`, `draught_m` and
  `RateOfTurn.DegPerMin.deg_per_min`. A number the decoder computes is
  computed in double precision and not rounded: the rate of turn, and a
  PSXN angle from radians or from a sine. Each parts from the old
  number at about the seventh digit, and an angle from a sine sooner
  near ±90°: a pitch sine of -0.99999999 read a pitch of 90° beside an
  invalid roll, and reads 89.9919° beside a roll. A constructor keeps
  the double it is given, where it narrowed it to 32 bits: two messages
  built from doubles that differ past the seventh digit are unequal,
  where they were equal, and a value above 3.4e38 is kept, where it was
  stored as `inf`.
- A binding class compares and hashes by what it holds (ADR-0026). Two
  objects of the same class are equal when every property is, so
  `Gga(talker=b"GP") == Gga(talker=b"GP")` is `True`, where `==` gave
  `False`, comparing by identity. That changes the classes of a message
  (`marlin.nmea.Gga`, `Vtg`, `Hdt`, `Hdg`, `Ttm`, `Tll`, `Rmc`, `Gll`,
  `Psxn`, `Prdid` and its three bodies; `marlin.ais.PositionReportA`,
  `StaticAndVoyageA`, `SarAircraftPositionReport`, `PositionReportB`,
  `ExtendedPositionReportB`, `AidToNavigationReport`, `StaticDataB24A`,
  `StaticDataB24B`, `Other`, `AisMessage` and `TaggedAisMessage`),
  `marlin.nmea.PsxnLayout` and `DecodeOptions`, and `marlin.klv.St0601`.
  Each of them but `St0601` hashes by value too, so a `set` or a `dict`
  keyed by messages holds equal messages once, where it held every
  object. `St0601` has setters and has no hash: `hash()` of one, and a
  `St0601` in a `set` or as a `dict` key, raise `TypeError`, where they
  used the identity hash. A binding object is never equal to its
  dataclass mirror. A float compares as Python compares it: `0.0`
  equals `-0.0`, and an object that holds a NaN is unequal to itself
  and is not found again in a `set` or a `dict`; no decoder yields a
  NaN. The parsers, `BitReader` and
  `TagBlockGroupAssembler` compare by identity as before.
- A streaming parser bounds the line, not its buffer.
  `marlin.envelope.StreamingParser`, `AisParser.streaming` and
  `Nmea0183Parser.streaming` take `max_line_len` where they took
  `max_size`: the maximum line length in bytes, 4096 unless given. It
  is keyword-only, so a positional `max_size` raises `TypeError`, as
  the keyword `max_size` does. `feed` keeps every byte it is given. In
  0.3 a `feed` that passed `max_size` together with the unconsumed
  bytes dropped the oldest of them: a file of 709,858 bytes and 9,047
  sentences, passed to one `feed` under the default 64 KiB, yielded 837
  sentences, and lenient iteration skipped the one error. It now yields
  all of them, and what a stream yields no longer depends on how it is
  split into feeds. A sentence or a TAG block run longer than
  `max_line_len` bytes is an `EnvelopeError` whose `variant` is
  `"line_too_long"`, and the parser scans on. Strict iteration raises
  it and lenient iteration skips it; an `AisParser` raises an
  `AisError` with it as the cause. `"buffer_overflow"` is gone from
  `EnvelopeError.variant`. A caller that set `max_size` to fit its
  reads drops the argument. A line longer than 4096 bytes, which 0.3
  yielded under its default, is that error until `max_line_len` is
  raised. A caller that feeds and never pulls holds all it has fed.
- `marlin.ais.AisVersion.ITU1371V6` replaces `AisVersion.FUTURE`, which
  is removed: `AisVersion.FUTURE` raises `AttributeError`. It is code 3
  of the Type 5 AIS version indicator, which ITU-R M.1371-6 Table 50
  gives as compliant with edition 6 or later, where edition 5 gave a
  future edition. Its int is still 3, and what decodes to it is
  unchanged.
- Four names of `marlin.ais` take the spelling of ITU-R M.1371, as the
  Rust names do: `ManoeuvreIndicator` replaces `ManeuverIndicator`,
  `PositionReportA.special_manoeuvre` (the keyword, the property and
  the field of the dataclass mirror) replaces `special_maneuver`,
  `NavStatus.RESTRICTED_MANOEUVRABILITY` replaces
  `RESTRICTED_MANEUVERABILITY`, and `NavStatus.CONSTRAINED_BY_DRAUGHT`
  replaces `CONSTRAINED_BY_DRAFT`. The old names are removed: an import
  raises `ImportError`, an attribute `AttributeError`, the keyword
  `TypeError`. The ints are unchanged. `dataclasses.asdict()` on a
  `PositionReportA` mirror has the key `special_manoeuvre`.
- `marlin.ais.EpfdType` is read against edition 6 of ITU-R M.1371, for
  every station. Codes 9, 12, 13 and 14 decode to
  `FieldState.Value(...)` of the new members `BDS`, `INTEGRATED_PNT`,
  `INERTIAL_NAVIGATION` and `TERRESTRIAL_RADIO_NAVIGATION`; they were
  `FieldState.Invalid(code)`, as codes 10 and 11 still are.
  `EpfdType.COMBINED_GNSS` replaces `COMBINED_GPS_GLONASS` (3) and
  `EpfdType.LORAN` replaces `LORAN_C` (4); the old names raise
  `AttributeError`. The ints are unchanged. A dataclass mirror has
  `{"kind": "value", "value": 9}` for code 9 where it had
  `{"kind": "invalid", "code": 9}`.
- Navigational status 11 and 12 decode to `FieldState.Value(...)` of
  the new members `NavStatus.TOWING_ASTERN` and
  `NavStatus.PUSHING_AHEAD_OR_TOWING_ALONGSIDE`; they were
  `FieldState.Invalid(code)`, as the reserved codes 9, 10 and 13 still
  are. `NavStatus.UNDERWAY` replaces `UNDERWAY_USING_ENGINE` (0), which
  raises `AttributeError`.
- A Type 4, a Type 11 and a Type 27 no longer arrive with the type tag
  `"other"` and an `Other` body: they have the type tags `"type4"`,
  `"type11"` and `"type27"` and the body classes `BaseStationReport`
  and `SatelliteMessage` (see Added). A branch on `"other"` or on
  `Other` that read one of them no longer sees it. A payload shorter
  than the floor of its message type, 168 bits for Types 4 and 11 and
  96 bits for Type 27, raises `PayloadBelowFloorError`, an `AisError`,
  from `next_message()` and from strict iteration, and lenient
  iteration skips it. It gave an `Other`
  of that length. See the `marlin-ais` changelog.
- `AtonType.RACON_OR_MATON` replaces `RACON` (2) and
  `AtonType.FIXED_STRUCTURE` replaces `FIXED_STRUCTURE_OFFSHORE` (3);
  the old names raise `AttributeError`. The ints are unchanged.
- `AidToNavigationReport.name` is the 20-character name alone when the
  name extension starts with `@@@`, which is then the new `label`; the
  extension was joined to the name, `@@@` included. Before any other
  extension is appended, the `@` padding of a name shorter than 20
  characters is dropped: `NORTH CARDINAL` with the extension `LB1` is
  `NORTH CARDINALLB1`, where it was `NORTH CARDINAL@@@@@@LB1`.
- The constructor of a message takes its arguments by keyword only
  (ADR-0030): `Hdt(talker=b"HE", heading_true_deg=12.5)`, where
  `Hdt(b"HE", 12.5)` now raises `TypeError`. That holds for the body
  classes of `marlin.ais` (`PositionReportA`, `StaticAndVoyageA`,
  `SarAircraftPositionReport`, `PositionReportB`,
  `ExtendedPositionReportB`, `AidToNavigationReport`, `StaticDataB24A`,
  `StaticDataB24B`, `Other`) and `AisMessage`, for `Gga`, `Gll`, `Hdg`,
  `Hdt`, `Rmc`, `Vtg`, `Unknown`, `Psxn`, `PrdidPitchRollHeading`,
  `PrdidRollPitchHeading` and `PrdidRaw` of `marlin.nmea`, and for
  `marlin.klv.St0601`. The three factories of `Prdid` follow its bodies:
  `Prdid.raw(fields=[...])`. A required argument is keyword-only too:
  `AisMessage(is_own_ship=False, type_tag="type1", body=body)`,
  `St0601(timestamp_us=0)`. A later version can add a field to any of
  these where the wire has it, and a call by keyword does not move. This
  release does it in four signatures: `transmit_power` stands before
  `raim` in `PositionReportA` and before `class_b_cs_flag` in
  `PositionReportB`, `label` after `name` in `AidToNavigationReport`,
  and `manufacturer_id` after `vendor_id` in `StaticDataB24B`.
  `UtcTime`, `UtcDate`, `Dimensions`, `Eta`, `ManufacturerId`,
  `ShipType`, `BitReader` and the variant classes take positional
  arguments as before: none can gain a field.
- The dataclass mirrors of the classes that became keyword-only, and of
  `Ttm`, `Tll`, `Prdid`, `RawSentence` and `TagBlock`, take their fields
  by keyword only. A positional argument raises `TypeError`, and
  `__match_args__` is empty, so a class pattern that named no field,
  `case Hdt(talker, heading)`, raises `TypeError` as well: write `case
  Hdt(talker=talker, heading_true_deg=heading)`. The four fields this
  release adds stand in the mirrors where they stand on the wire, so
  `dataclasses.astuple()` and the order of `dataclasses.fields()` move
  for `PositionReportA`, `PositionReportB`, `AidToNavigationReport` and
  `StaticDataB24B`; read a field by name. A field added to one of these
  mirrors by a later version has a default.
- `marlin.ais.StaticAndVoyageA()` defaults `ais_version` to
  `AisVersion.ITU1371V1`, the wire code 0, as the other plain keywords
  default to theirs. It defaulted to code 3. A call that passes
  `ais_version` is unchanged; one that leaves it out builds a message
  with the other code, and its dataclass mirror has `ais_version` 0
  where it had 3.
- `marlin.envelope.RawSentence.tag_blocks`, a `TagBlocks`, replaces
  `RawSentence.tag_block`. It holds every TAG block that stood directly
  before the sentence, where `tag_block` was the content of the last,
  and is empty for a sentence that had none. The bytes `tag_block` held
  are `tag_blocks[-1].content`. `as_dict()` has `"tag_blocks"`, a list
  of one dict for each TAG block (`content`, `checksum_ok`, `source`,
  `unix_time`, `fields`), where it had `"tag_block"`. The dataclass
  mirror has `tag_blocks`, a tuple of `marlin.dataclasses.TagBlock`.
  Two sentences are equal when their TAG blocks were sent as the same
  bytes; they compared the content of the last TAG block.
- `ship_type` on `StaticAndVoyageA`, `ExtendedPositionReportB` and
  `StaticDataB24B` is `FieldState[ShipType]`; it was `FieldState[int]`.
  Read the code with `ship_type.value.code`. The constructors take
  `FieldState[ShipType] | ShipType | None`; `ship_type=70` raises
  `TypeError`, so write `ship_type=ShipType(70)`. The codes 100 to 255,
  which are outside Table 51, decode to `FieldState.Invalid(code)`;
  they were values. Codes 1 to 99 stay values, the ones the table
  reserves included: `ShipType(87)` is a tanker with `hazard` and
  `subtype` `None`. The dataclass mirrors keep
  `ship_type: FieldState[int]` with the code, so `dataclasses.asdict()`
  is unchanged for a code from 0 to 99.
- `marlin.klv.decode` reads a scaled tag or Tag 65 that occurs more than
  once in one set as `FieldState.Invalid(None)`, and `St0601.unknown`
  holds every occurrence as `(tag, bytes)` in wire order. ST 0601 allows
  each of them once in a set and no standard says which occurrence a
  receiver reads, so none is picked. The last readable occurrence used
  to take the property and the others were dropped; a wrong-length
  occurrence beside a readable one used to keep the value. In `unknown`
  such a tag that is there once had the wrong length, and one that is
  there more than once was repeated.
- `marlin.klv.decode` raises `KlvDecodeError` for a set that repeats
  Tag 1 or Tag 2, with the new `variant` `"repeated_tag"` and the tag in
  the message, and with `"missing_checksum"` for a set whose final item
  is not Tag 1. Two Tag 2 items used to decode with the last one, while
  `precision_timestamp_us` returned the first, as it still does. An
  item after Tag 1 used to be decoded with no checksum over it. A set
  with several faults raises the first of: framing,
  `"missing_checksum"`, `"bad_checksum"`, `"repeated_tag"` for Tag 1,
  then for Tag 2, `"bad_timestamp"`. The `"missing_checksum"` message
  now reads "Tag 1 checksum absent, not the final item, or not 2
  bytes".
- `marlin.klv.decode` and `precision_timestamp_us` take exactly one
  packet. Bytes after the end the outer length declares raise
  `KlvDecodeError` with the new `variant` `"trailing_bytes"`, where they
  used to be ignored: `decode(first + second)` returned the first set.
  An item whose length octets or value run past that end used to be read
  from the bytes after the packet when the buffer held them; that
  buffer raises `"trailing_bytes"` too. Where the buffer ends at the
  declared end the item raised `"truncated"` and now raises
  `"item_overrun"`. `"truncated"` now means only that the buffer is shorter than
  the key or the outer length demands. Each message carries the offset;
  the error has no attribute for it. A caller with several packets in
  one buffer cuts it before `decode`.
- `marlin.klv.decode` and `precision_timestamp_us` read a tag as
  ST 0601 encodes it: one byte below 128, two or more above, so Tag 130
  is `81 02`. Every tag was read as one byte, so a set with one of
  Tags 128 to 143 raised, or decoded with the first byte as the tag and
  the second as the length:
  the item `81 02 01 AA` came back in `unknown` as `(0x81,
  b"\x01\xaa")` and is now `(130, b"\xaa")`. `encode` writes such a
  tag back in the bytes it had. A tag whose first byte is `0x80`, a
  padded spelling the coding forbids, raises `KlvDecodeError` with the
  new `variant` `"bad_tag"`, and so does a tag above 2**32 - 1. The
  `"item_overrun"` message names no tag when the end the outer length
  declares falls inside the tag. A tag is an `int` as before.
- `AisParser` raises one `ReassemblyError` for every partial the
  reassembler discards (as its subclass `PartialDiscardedError`, under
  Added), and the message names the cause and the fragments the partial
  held, as in `multi-sentence reassembly discarded a partial (replaced,
  fragments held: 2)`. Two inputs raise where they did not:
  - a replaced partial (a new fragment 1 on a channel and sequential id
    that has a partial open) was discarded silently, and now raises;
    `iter(strict=True)` stops on it;
  - a fragment out of order on an open partial raises twice, once for
    the fragment as before and once for the partial it discarded.
- The message of a `ReassemblyError` for a timeout or an eviction was
  `multi-sentence reassembly timed out` for both; it now names which.
- A streaming parser raises for a sentence that never finishes and
  keeps the sentence after it: `StreamingParser` and
  `Nmea0183Parser.streaming()` raise `EnvelopeError`, and
  `AisParser.streaming()` raises `AisError` with it as the cause. A
  stream that starts inside a TAG block raises once for it (`variant`
  `"malformed_tag_block"`) and reads on from the byte after it, so the
  first sentence has the TAG blocks that stood after the cut one, where
  nothing was yielded until the feed went without a TAG block for longer
  than the buffer holds, and the buffer overflowed; a truncated sentence
  raises `"missing_checksum_delimiter"` and no longer takes the next
  sentence;
  a TAG block with no sentence directly after it raises when it is
  malformed itself or when something other than a line end or another
  TAG block follows it, where it was skipped.
- `OneShotParser.next_sentence()` answers for the frame fed since its
  last answer and then releases it. A frame whose sentence or TAG block
  is unfinished, or that holds a malformed TAG block and nothing else,
  raises `EnvelopeError` (`variant` `"missing_checksum_delimiter"`,
  `"invalid_checksum_digits"` or `"malformed_tag_block"`). With at most
  one TAG block in the frame it returned `None`, kept the bytes and
  lost the next frame's sentence to them; with more, it raised
  `"malformed_tag_block"`. A frame that is blank or holds only
  well-formed TAG blocks returns `None` and no longer affects the next
  frame. Code that fed one frame in two parts with a call between them
  no longer gets its sentence, or gets it without its TAG block when the
  call fell between the two: each call answers for the part fed before
  it. Call once the frame is whole. The one-shot `Nmea0183Parser` and
  `AisParser` change the same way; `AisParser` raises `AisError` with
  the `EnvelopeError` as its cause.
- After a truncated fragment of a multi-sentence message, `AisParser`
  raises `ReassemblyError` for the fragment directly after it, streaming
  or one-shot. That fragment was joined to the truncated one and lost
  with it; when it carried a TAG block, a streaming parser yielded
  nothing more until the feed went without a TAG block for longer than
  the buffer holds.
- `parse()` raises `variant` `"malformed_tag_block"` for a TAG block with
  something other than a sentence or another well-formed TAG block
  after it, where it raised `"missing_start_delimiter"`.
- A faulty sentence that several TAG blocks precede raises with that
  fault's own `variant`, such as `"checksum_mismatch"`, from a one-shot
  parser and from `parse()`. A one-shot parser raised
  `"malformed_tag_block"` for such a frame and `parse()`
  `"missing_start_delimiter"`.
- `AisParser` raises `AisError` for a payload of 6 or 7 bits whose
  message type has no binding class. It yielded an `Other`. A payload
  that short has no repeat indicator.
- The `marlin.dataclasses.RawSentence` mirror has the required field
  `tag_blocks` where it had `tag_block`. Code that builds the mirror
  itself passes a tuple of `marlin.dataclasses.TagBlock`; `to_dataclass`
  fills it.
- `speed_over_ground_kn` and `course_over_ground_deg` replace
  `speed_over_ground` and `course_over_ground` on `PositionReportA`,
  `PositionReportB`, `ExtendedPositionReportB` and
  `SarAircraftPositionReport`, and `true_heading_deg` replaces
  `true_heading` on the first three. The property, the constructor
  keyword and the field of the dataclass mirror take the new name, and
  with the mirror the key of `dataclasses.asdict()` and the names in
  the mirror's `repr()`.
- The scaled properties of `marlin.klv.St0601` end in a short token for
  their unit: the fourteen in `_degrees` end in `_deg`
  (`sensor_latitude_deg`) and the five in `_meters` end in `_m`
  (`slant_range_m`). `platform_true_airspeed_mps` and `timestamp_us`
  keep their names.
- `marlin.klv.precision_timestamp` is renamed `precision_timestamp_us`.
- `marlin.klv.TagInfo.unit` is the token that ends the property name:
  `"deg"` where it was `"degrees"`, `"m"` where it was `"meters"` and
  `"us"` where it was `"microseconds"`; `"mps"` is unchanged.
  `f"{name}_{unit}"` is the name of the `St0601` property of every tag
  that has a unit, Tag 2 included. `repr()` of a `TagInfo` shows the new
  string.
- `speed_kn` replaces `speed_knots` on `marlin.nmea.Rmc` and `Vtg`: the
  property, the constructor keyword and the field of the dataclass
  mirror. `tcpa_min` replaces `tcpa` on `Ttm`: the property and the
  field of the mirror. With a mirror's field, the key of
  `dataclasses.asdict()` and the name in the mirror's `repr()` change
  too.
- `Psxn.roll_deg` and `pitch_deg` hold degrees under every
  `PsxnLayout`. The layout character `1` says the sensor sends its
  direct roll and pitch data fields in degrees, and they are taken as
  they are, as before. With `1`, a layout that has a sine-encoded data
  field (`s` or `q`) gave radians for the angle recovered from it and
  now gives degrees: `PsxnLayout.from_str("q1")` and a data field of
  `-0.5` decode to a pitch of 30, where they gave 0.5236. A sine-encoded
  roll beside a direct pitch (`ps1`) changes too: the cosine was taken
  of the pitch as radians, and the pitch is degrees there.
- `marlin.nmea.PsxnSlot` is removed. No function took one or returned
  one: a `PsxnLayout` is built with `PsxnLayout.from_str`, whose letters
  name the same six meanings of a data field. An import of the name
  raises `ImportError`, and `marlin.nmea.PsxnSlot` raises
  `AttributeError`.
- `marlin.ais.BitReader.string` stops at the end of the payload. It
  returns a character for each 6-bit group that starts before the end;
  it returned `chars` characters, with `@` for each group past the end.
  `BitReader(bytes([0x04, 0x20]), 12).string(4)` was `"AB@@"` and is
  `"AB"`. The cursor advances by `chars` × 6 bits, as it did. No count
  allocates more than the payload has characters:
  `BitReader(b"", 0).string(10**15)` ended the interpreter with an
  abort that no `except` catches, and now returns `""`.
- `marlin.ais.BitReader.u` and `BitReader.i` raise `ValueError` for a
  width above 64 and read nothing: the cursor stays where it was. A
  read returns 64 bits at most, so a wider one returned the first 64
  and moved the cursor by the width asked for, past bits that nothing
  read: on 104 one-bits `u(100)` returned 64 ones and left the cursor
  at 100. A wider field is read in parts, as in `reader.u(64)` and
  then `reader.u(36)`. A width that no machine word holds, as in
  `u(2**70)`, raises `OverflowError`, as it did.
- The UTC time of `marlin.nmea.Gga`, `Gll` and `Rmc` is `utc_time`,
  the name `Ttm` and `Tll` had already, where it was `utc`, and the
  UTC date of `Rmc` is `utc_date`, where it was `date`. The property,
  the keyword of the constructor, the field of the dataclass mirror
  and the `repr()` take the new name: `Gga(utc=...)` raises `TypeError`
  and `gga.utc` raises `AttributeError`. The values are unchanged.
- The message of the `AisError` for a short payload changed. A payload
  below the floor of its message type says "payload of message type 27
  has 90 bits, below its floor of 96", and one too short to hold the
  message type and the repeat indicator says "payload too short to
  hold the message type and repeat indicator". Both said "payload too
  short for the chosen decoder". Code that matched that text catches
  `PayloadBelowFloorError` instead (see Added).

### Changed

- The `marlin.nmea` stub types `Prdid.variant` as
  `marlin.nmea.PrdidVariant`, and the `Prdid` of `marlin.dataclasses`
  types its `variant` field with it, where both said `str`. A `match`
  on `variant` is exhaustive with the three strings, and a type checker
  reports a `str` passed as the `variant` of the dataclass mirror. In
  strict mode it also reports a comparison of `variant` with a string
  outside the `Literal`. At runtime `variant` returns what it returned
  and the dataclass mirror takes what it took; the annotation of its
  `variant` field now resolves to the `Literal`.
- `marlin.klv.decode` and `precision_timestamp_us` raise
  `KlvDecodeError`, a new subclass of `KlvError`, where they raised
  `KlvError` itself. `except KlvError` still catches it. `type(e) is
  KlvError` is now false for it, and `repr()` and a traceback name
  `KlvDecodeError`. `KlvError` is the base class of `KlvDecodeError`,
  `KlvEncodeError` and `KlvSplitError`, and the bindings no longer
  raise it bare. The `marlin.klv` stub types `variant` as a `Literal`
  where `KlvError.variant` said `str`: `KlvDecodeError.variant` has the
  strings of a decode, so a `match` on it is exhaustive with those
  alone, and `KlvError.variant` has the strings of its subclasses. A
  type checker in strict mode now reports a comparison of a `variant`
  with a string outside its `Literal`.
- The `marlin.klv` stub types `KlvEncodeError.kind` as
  `marlin.field.Kind | None`, where it said `str | None`. A type
  checker in strict mode now reports a comparison of it with a string
  outside the `Literal`. Nothing changes at runtime.
- `repr()` of a message class prints every property, each under the
  property's own name and as Python prints its value:
  `Hdt(talker=b'HE', heading_true_deg=FieldState.Value(12.5))`. It
  printed a few of them, some under a name no property has (`lat`,
  `lon`, `sog`, `cog_true`) and some as Rust prints the value (`true`,
  `b"HE"`). The classes are the AIS message classes with `Other` and
  `AisMessage`, the NMEA 0183 message classes with `Unknown`, `Psxn` and
  `Prdid`, and `marlin.klv.St0601`. `PrdidPitchRollHeading`,
  `PrdidRollPitchHeading` and `PrdidRaw` print the same way, where they
  had no `repr()` of their own. `UtcTime` and `UtcDate` print their
  properties by name: `UtcDate(day=1, month=2, year_yy=26)`, where it
  printed `UtcDate(01-02-26)`. The text of a `repr()` is for a person
  to read and may change in any release; read data through the
  properties or a dataclass mirror.
- `repr()` of a `marlin.envelope.RawSentence` prints each value as
  Python prints it (`talker=b'GP'`, `checksum_ok=True`) and says
  `14 fields` where it printed `fields=14`: the property `fields` is the
  tuple, not its length. It still prints a summary and not every
  property.
- `repr()` of a `marlin.nmea.PsxnLayout` prints its string as Python
  prints it, `PsxnLayout('rph')`, where it printed `PsxnLayout("rph")`,
  and the `repr()` of a `DecodeOptions` shows the layout the same way.
- An unsupported variant raises `RuntimeError`. It raised `ValueError`,
  and in two places it was read as something else: a `Prdid` whose
  `PrdidRaw` body has no fields, and `AisVersion.FUTURE`. It is a bug in
  the bindings, never a bad value from the caller, so `except
  ValueError` around parsing no longer hides it. No released pair of
  crates and bindings can raise it.
- `PsxnLayout.from_str` raises `ValueError` with the message "PSXN
  layout string has more than 6 data fields" for a string that names
  more than six of the PSXN `dataN` wire fields, where the message said
  "data slots".
- A `KlvDecodeError` with `variant` `"bad_key"` has the message "key
  is not the UAS Datalink Local Set key", where it said "local-set key
  is not the UAS Datalink LS UL". What raises it is unchanged.
- An `EnvelopeError` with `variant` `"malformed_tag_block"` has the
  message "TAG block is malformed, unclosed, or has junk next to it",
  where it said "TAG block prefix is malformed".
- An `EnvelopeError` with `variant` `"talker_too_short"` has the
  message "talker is shorter than 2 bytes", where it said "talker ID is
  shorter than 2 bytes". What raises it is unchanged.
- The stubs write the default of a parameter where the runtime signature
  shows one: `None`, `False`, `0` or the number of a limit, where they
  said `...`. An editor or a type checker now shows `mmsi: int = 0`,
  `strict: bool = False`, `max_line_len: int = 4096` and
  `utc_time: FieldState[UtcTime] | UtcTime | None = None`, as `help()`
  does.
  The runtime signature shows the number of a limit too: 4096 for
  `max_line_len`, where the `max_size` of 0.3 showed `...`, and 16 for
  `max_open_groups`, `max_group_lines` and `max_lines`. A default that
  is an enum member (`checksum`, `transmit_power`) stays `...` in both,
  and the class docstring names the member. No default changes.
- The bindings are built on PyO3 0.30, where they were built on 0.27. A
  build from the source distribution needs Rust 1.85, where it needed
  1.82. A wheel needs what it needed: CPython 3.10 or later.
- The `TypeError` for an argument of the wrong type has the wording of
  PyO3 0.30. It reads `'str' object is not an instance of 'NavStatus'`,
  where it read `'str' object cannot be cast as 'NavStatus'`, and a
  `None` is `'None'` in it, where it was `'NoneType' object`. Where the
  message started with the name of the argument, as in
  `argument 'talker': 'int' object cannot be cast as 'bytes'`, it no
  longer does: it reads `'int' object is not an instance of 'bytes'`.
  On Python 3.11 and later the name is in a note of the exception,
  which a traceback prints below the message. On Python 3.10, which has
  no notes, nothing names the argument. For an argument that takes a
  field state, such as `navigation_status`, the message never named the
  argument, and no note names it.
- Every object of a binding class is tracked by the garbage
  collector of Python, and is 16 bytes larger in a 64-bit build:
  `sys.getsizeof` of an `Hdt` is 56, where it was 40. PyO3 0.30 does
  this for every class.

### Security

- PyO3 0.30 has the fixes for two advisories on every PyO3 below
  0.29.0: GHSA-36hh-v3qg-5jq4, an out-of-bounds read in `nth` and
  `nth_back` of the list and tuple iterators, and GHSA-chgr-c6px-7xpp,
  a missing `Sync` bound on `PyCFunction::new_closure`. The bindings
  call neither, so no released wheel is known to be affected.

## [0.3.0] - 2026-10-09

### Added

- `marlin.klv.KlvEncodeError(KlvError)`, raised by `marlin.klv.encode` for
  a set the wire cannot carry, with `variant` (`"unencodable"` for a
  field state the tag cannot carry, `"out_of_range"` for a value outside
  the tag's range or NaN), `tag` (the ST 0601 tag number) and `kind` (the
  state's `FieldState.kind` for `"unencodable"`, `None` otherwise).
- `marlin.klv.KlvError.variant`: the decode failure as a snake-case tag
  (`"truncated"`, `"length_overflow"`, `"bad_checksum"`,
  `"missing_checksum"`, `"bad_timestamp"`, `"bad_key"`), the way
  `EnvelopeError.variant` names its reason.
- `marlin.field.FieldState`: the decoded-field state, a frozen class with
  five variant classes `FieldState.Value(value)`,
  `FieldState.AtLeast(bound)`, `FieldState.NotAvailable()`,
  `FieldState.SenderError(code)` and `FieldState.Invalid(code)` (`code`
  is `None` for a field with no wire integer). Read one with
  `isinstance`, a `match` on the variant class, or the shared `kind`
  (`"value"`, `"at_least"`, `"not_available"`, `"sender_error"`,
  `"invalid"`), `value` and `value_or_bound` properties; equal states
  compare and hash alike. The stub declares `FieldState[T]`, so a later
  message stub can say `FieldState[float]`. No message class carries a
  field state yet. Trap: every state is truthy, `NotAvailable()`
  included, because a falsy not-available state would make `Value(0.0)`
  indistinguishable from it in `if msg.speed_over_ground:`; test the
  state, never the object.
- `marlin.dataclasses` mirrors `Value`, `AtLeast`, `NotAvailable`,
  `SenderError` and `Invalid` (generic frozen dataclasses with a `kind`
  literal and slots) and the `FieldState` union alias; `to_dataclass`
  converts a field state, and `asdict` yields
  `{"kind": "value", "value": 10.2}`.
- `marlin.ais.RateOfTurn`, `marlin.ais.Timestamp` and
  `marlin.ais.Type24BExtent`: frozen sum types with one variant class
  each per Rust variant (ADR-0009), matched by `isinstance` or `match`
  and compared and hashed by payload: `RateOfTurn.DegPerMin(deg_per_min)`
  / `RateOfTurn.NoIndicator(direction)`, `Timestamp.Second(second)` /
  `Timestamp.PositioningStatus(status)`, `Type24BExtent.Dimensions(dimensions)`
  / `Type24BExtent.MothershipMmsi(mmsi)`. `marlin.ais.PositioningStatus`
  is the new int-backed enum of the timestamp statuses (`MANUAL_INPUT = 61`,
  `DEAD_RECKONING = 62`, `INOPERATIVE = 63`, the wire codes).
  `marlin.dataclasses` mirrors the variant classes as dataclasses nested
  under a namespace class of the sum type's name
  (`marlin.dataclasses.Timestamp.Second`), with an enum payload as its
  integer value.
- Type 5 payloads of 420 and 422 bits decode to `StaticAndVoyageA`
  instead of raising `AisError`: the destination holds the whole
  characters transmitted and `dte` is `FieldState.NotAvailable()`.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.3.md`](../../docs/migration-0.3.md).

- `marlin.klv.St0601` requires `timestamp_us` (`St0601()` is a
  `TypeError`), and every scaled-tag property (`sensor_latitude_degrees`,
  `slant_range_meters`, ...) and `version` read a `marlin.field.FieldState`
  instead of an `Optional` number: an omitted tag is
  `FieldState.NotAvailable()`, the ST 0601 sentinel on a signed tag is
  `FieldState.SenderError(code)` with the raw code (where the
  property used to read `None`), and a known tag with the wrong wire
  length is `FieldState.Invalid(None)` with its bytes kept in `unknown`
  (where only `unknown` used to carry it). A setter takes a `FieldState`,
  a bare number (`FieldState.Value`) or `None` (`FieldState.NotAvailable()`)
  and no longer clamps. The twenty `raw_*` properties are gone: the wire
  count survives only inside `FieldState.SenderError`, and a caller that
  wants counts calls `encode`. `repr(St0601(...))` prints the version in
  its variant form (`version=FieldState.Value(11)`, where it printed
  `version=11` or `version=None`).
- `marlin.klv.encode` raises `KlvEncodeError` for a value outside its
  tag's range or NaN (`"out_of_range"`), where it used to clamp (NaN to
  the range minimum), and for `FieldState.AtLeast`, `FieldState.Invalid`
  with a code, or a `FieldState.SenderError` whose code is not the tag's
  own sentinel (`"unencodable"`).
- `marlin.klv.decode` raises `KlvError` with `variant` `"bad_timestamp"`
  when Tag 2 is absent (the set used to decode with `timestamp_us` 0) or
  not 8 bytes, and `"missing_checksum"` when Tag 1 is absent or not 2
  bytes; `precision_timestamp` raises `"bad_timestamp"` for a
  wrong-length Tag 2. `"truncated"` now means only that the input ends
  early.
- Every `marlin.ais` message attribute the wire can leave without a value
  is a `marlin.field.FieldState` instead of an `Optional` value, a bare
  `int` or a bare enum: a not-available code is `FieldState.NotAvailable()`,
  an over-range code is `FieldState.AtLeast(bound)` with the bound in
  engineering units (speed 102.2 kn, altitude 4094 m, draught 25.5 m,
  dimensions 511 m / 63 m, where the bound used to pass through as a
  value), and a code ITU-R M.1371-5 leaves undefined is
  `FieldState.Invalid(code)` with the wire integer (a reserved navigation
  status, EPFD or manoeuvre code, a latitude beyond ±90° by a code other
  than not available, COG 3601..=4095, heading 360..=510, ETA month
  13..=15, hour 25..=31, minute 61..=63). Read a field with `.value`
  (`None` unless the state is `Value`), `isinstance` or `match`. Trap:
  `if body.vessel_name:` is always true, `NotAvailable()` included;
  port `if body.field is not None:` to `if body.field.value is not None:`
  or to a state check. The one-bit flags, `mmsi`, `radio_status`,
  `aton_status`, `AisVersion`, `AtonType` and `AltitudeSensor` stay plain.
  Per shape:
  - `timestamp` on Types 1/2/3, 9, 18, 19 and 21 is
    `FieldState[Timestamp]` instead of a raw `int`: `Timestamp.Second(s)`
    for 0..=59, `Timestamp.PositioningStatus(status)` for 61..=63,
    `NotAvailable()` for 60.
  - `PositionReportA.rate_of_turn` is `FieldState[RateOfTurn]`; the
    `turn_direction` sibling attribute is removed (it lived one release,
    0.2.0). Raw ±127 is `Value(RateOfTurn.NoIndicator(direction))`, -128
    is `NotAvailable()`.
  - `StaticDataB24B.extent: Type24BExtent` replaces the `dimensions` and
    `mothership_mmsi` sibling attributes. The constructor's `extent`
    defaults to `Type24BExtent.Dimensions(Dimensions())`.
  - `Dimensions` and `Eta` carry a `FieldState[int]` per member; their
    constructors accept `FieldState[int] | int | None` and default every
    member to `NotAvailable()`.
  - `ship_type` on Types 5, 19 and 24 Part B is `FieldState[int]`:
    `NotAvailable()` for 0, every other code a value.
  - `StaticAndVoyageA.dte` is `FieldState[bool]`: `NotAvailable()` on a
    420- or 422-bit payload (see Added), `Value(...)` from 423 bits.
    Types 9 and 19 keep `dte: bool`.
  - Message constructors accept `FieldState[T] | T | None` per
    field-state attribute, coerce a bare value to `Value` and `None` to
    `NotAvailable()`, default every such keyword to `NotAvailable()`,
    and raise the payload extraction error as is: `TypeError` for a
    payload of the wrong type, `OverflowError` for an integer outside
    the field's width. `Dimensions`, `Eta` and the extent default to
    every member not available.
  - Message `__repr__`s print the variant form
    (`sog=FieldState.AtLeast(102.2)`).
- `NavStatus.NOT_DEFINED`, `ManeuverIndicator.NOT_AVAILABLE`,
  `ManeuverIndicator.RESERVED` and `EpfdType.UNDEFINED` are removed: the
  not-available code is `FieldState.NotAvailable()` and a reserved code
  is `FieldState.Invalid(code)` on the message. A reserved code used to
  collapse onto `NOT_DEFINED` / `UNDEFINED`.
- `marlin.dataclasses` AIS mirrors carry the `FieldState` mirrors on the
  same attributes, with an enum payload stored as its integer value and
  the sum types as their nested variant mirrors; `asdict` yields
  `{"rate_of_turn": {"kind": "value", "value": {"deg_per_min": 19.7}}}`.
  `to_dataclass` finds a mirror by the binding class's qualified name, so
  `Type24BExtent.Dimensions` and `Dimensions` are told apart.
- Every `marlin.nmea` message attribute but `talker` is a
  `marlin.field.FieldState` instead of an `Optional` value or a bare
  enum: an empty field is `FieldState.NotAvailable()`, text the decoder
  cannot read is `FieldState.Invalid(None)`, an unnamed letter code is
  `FieldState.Invalid(byte)`, and a message with one bad field now
  decodes instead of raising `DecodeError`. Read a field with `.value`
  (`None` unless the state is `Value`), `isinstance` or `match`. Trap:
  `if msg.speed_knots:` is always true, `NotAvailable()` included; port
  `if msg.field is not None:` to `if msg.field.value is not None:` or
  to a state check. Per shape:
  - `Gga.fix_quality`, `Gll.status` and `Rmc.status` were bare enums
    and are `FieldState[...]` like every other field; an empty status
    byte is `NotAvailable()`, where it used to read as `DataStatus.VOID`.
  - `Ttm.reference_target` and `Tll.reference_target` are
    `FieldState[bool]`: `Value(False)` for an empty or absent field,
    never `NotAvailable()`.
  - `Psxn` and the two `Prdid` typed bodies carry `FieldState` on every
    attribute; a PSXN angle the data fields cannot produce is
    `Invalid(None)`.
  - Message constructors accept `FieldState[T] | T | None` per
    field-state attribute, coerce a bare value to `Value` and `None` to
    `NotAvailable()`, default every such keyword to `NotAvailable()`,
    and raise the payload extraction error as is: `TypeError` for a
    payload of the wrong type, `OverflowError` for an integer outside
    the field's width.
  - Message `__repr__`s print the variant form
    (`lat=FieldState.Value(48.5)`).
- `GgaFixQuality.INVALID` is renamed `NO_FIX`: the sender's own "no
  fix" is a value, and "invalid" now always means the decoder could
  not give the field a meaning.
- The catch-all members `TargetStatus.UNKNOWN`, `AngleReference.UNKNOWN`,
  `DistanceUnits.UNKNOWN` and `AcquisitionType.UNKNOWN` are removed, and
  an unnamed `VtgMode`, `DataStatus` or `RmcNavStatus` letter no longer
  collapses onto `NOT_VALID` / `VOID`: every unnamed letter is
  `FieldState.Invalid(byte)` on the message.
- `marlin.nmea.DecodeError` is raised for one reason only: the sentence
  has fewer fields than its decoder's floor. Its docstring says so.
- `marlin.dataclasses` NMEA mirrors carry the `FieldState` mirrors on
  the same attributes, with an enum payload stored as its integer value
  (`Gga.fix_quality: FieldState[int]`); `asdict` yields
  `{"speed_knots": {"kind": "value", "value": 22.4}}`.
- Python floor is 3.10 (`requires-python >= 3.10`, `abi3-py310` wheels):
  3.9 is past end of life and cannot parse the `match` statement the
  field-state documentation and tests use.

## [0.2.0] - 2026-10-08

### Added

- `marlin.ais.TurnDirection` enum (`RIGHT`, `LEFT`) and
  `PositionReportA.turn_direction`: set when a Type 1/2/3 report carries
  raw rate of turn ±127, "turning right/left at more than 5° per 30 s,
  no turn indicator" (ITU-R M.1371-5 Table 48). The enum's int values
  are discriminants, not wire codes. `marlin.dataclasses.PositionReportA`
  mirrors it as `turn_direction: Optional[int]`.
- `StaticDataB24B.mothership_mmsi` and `StaticDataB24B.epfd`: a Type 24
  Part B from an auxiliary craft (MMSI `98MIDxxxx`) carries the mother
  ship's MMSI in the 30 bits that otherwise hold dimensions (ADR-0002);
  the EPFD type at bits 162–165 was previously dropped.
  `marlin.dataclasses.StaticDataB24B` mirrors both.
- `marlin.ais.SarAircraftPositionReport` (`type_tag == "type9"`) and the
  `AltitudeSensor` enum (`GNSS = 0`, `BAROMETRIC = 1`, wire codes): Type 9
  SAR aircraft position reports now decode instead of surfacing as
  `Other(msg_type=9)`. `altitude_m` and `speed_over_ground` are whole
  metres / whole knots (`None` for the not-available codes 4095 / 1023;
  the over-range codes 4094 m and 1022 kn pass through, ADR-0001); DTE,
  assigned and RAIM flags and the 20-bit `radio_status` are exposed.
  `marlin.dataclasses.SarAircraftPositionReport` mirrors it with
  `altitude_sensor` as `int`. New golden fixture directory
  `tests/fixtures/ais/` holds the gpsd T9-1 / T9-2 vectors
  (BSD-2-Clause, attributed in `tests/fixtures/README.md`).
- `marlin.ais.AidToNavigationReport` (`type_tag == "type21"`) and the
  `AtonType` enum (32 members, `NOT_SPECIFIED = 0` … `LIGHT_VESSEL = 31`,
  wire codes of ITU-R M.1371-5 Table 74): Type 21 aid-to-navigation
  reports now decode instead of surfacing as `Other(msg_type=21)`. `name`
  joins the 20-character name with the optional extension of up to 14
  more characters and trims trailing `@` / spaces (an embedded `@` is
  kept); `dimensions` reuses `Dimensions` and is all-`None` for virtual
  AtoN; the off-position, virtual, assigned and RAIM flags and the raw
  8-bit `aton_status` are exposed. Payloads over 360 bits are tolerated,
  under 272 raise `AisError`. `marlin.dataclasses.AidToNavigationReport`
  mirrors it with `aton_type` and `epfd` as `int`. Golden fixtures
  `02_type21_gpsd_extension`, `03_type21_gpsd_overlong` (gpsd T21-1 and
  T21-2) and `04_type21_short` (246 bits, decodes to nothing).
- `marlin.ais.AisMessageBody`, `marlin.ais.ClockMode`, and
  `marlin.nmea.Nmea0183Message` exist at runtime. The stubs always
  exported these three type aliases, but importing one outside
  `if TYPE_CHECKING:` raised `ImportError`. `AisMessageBody` is the
  `Union` of the nine AIS body classes, `ClockMode` is
  `Literal["auto", "manual"]`, and `Nmea0183Message` is the `Union` of
  the eleven NMEA message classes. `marlin.dataclasses.AisMessageBody`
  is a different alias, the union of the dataclass mirrors.
- `marlin.dataclasses.to_dataclass` also converts a value type passed on
  its own (`UtcTime`, `UtcDate`, `Dimensions`, `Eta`, and the three
  `Prdid` bodies), which used to raise `TypeError`. Messages convert
  exactly as before.

### Fixed

- Every int-backed enum in `marlin.ais` and `marlin.nmea` (`NavStatus`,
  `ManeuverIndicator`, `TurnDirection`, `EpfdType`, `AisVersion`,
  `GgaFixQuality`, `VtgMode`, `DataStatus`, `RmcNavStatus`, `TargetStatus`,
  `AngleReference`, `DistanceUnits`, `AcquisitionType`, `PsxnSlot`,
  `PrdidDialect`) is now hashable, so members work as set members and
  dict keys. The stubs always declared `__hash__`; at runtime `hash()`
  raised `TypeError`.
- Two multi-sentence AIS messages sharing a sequential id on channels A
  and B both decode. Previously the second channel's continuation
  fragment raised `ReassemblyError` and both messages were lost
  (`marlin-ais` reassembly fix).
- Parser `__exit__` type stubs now return `Literal[False]` (they never suppress
  exceptions), so type checkers no longer report variables assigned inside a
  `with parser as p:` block as possibly-unbound after the block.
- The package docstring, `marlin.dataclasses.to_dataclass` docstring,
  README, and GUIDE now list every typed NMEA sentence (GLL, RMC, HDG,
  TTM, and TLL were missing) and the AIS Type 9 and Type 21 classes.
- The stubs for `marlin.nmea.Gga`, `Vtg`, `Hdt`, and `Unknown` no longer
  mark the constructor parameters keyword-only. The runtime always
  accepted them positionally, like every other message class.

### Changed (BREAKING)

- `PositionReportA.rate_of_turn` is `None` for raw rate of turn ±127, which
  used to decode to a fabricated ±720.0 °/min; the status now lives in
  `turn_direction`. Measured rates (raw 0..=±126) and the −128
  not-available sentinel are unchanged. Consumers that treated
  `abs(rate_of_turn) > 708.7` as the no-turn-indicator case should test
  `turn_direction is not None` instead.
  `turn_direction` is short-lived: the next breaking minor folds it back
  into `rate_of_turn` as a tagged value, and gives `mothership_mmsi`
  below the same treatment.
- `StaticDataB24B.dimensions` is `Optional[Dimensions]`: `None` for an
  auxiliary craft, whose extent surfaces as `mothership_mmsi` instead
  (ADR-0003 flattening; parser output sets exactly one of the two). The
  constructor no longer substitutes an all-`None` `Dimensions` when the
  argument is omitted. `marlin.dataclasses.StaticDataB24B.dimensions` is
  `Optional[Dimensions]` likewise.
- `ReassemblyError` no longer carries a "channel mismatch" message; the
  underlying `marlin-ais` variant is removed. The out-of-order and
  timeout messages are unchanged.

### Changed

- `AisParser.tick(now_ms)` evicts reassembly partials past their timeout
  at once instead of on the next `next_message()`; each eviction still
  surfaces as a `ReassemblyError` from a later `next_message()`, and the
  manual clock still starts at 0, so callers see the same sequence of
  results. The binding no longer keeps its own copy of the manual clock
  (`marlin-ais` ADR-0004).
- The stub for the private `marlin._core` extension module no longer
  repeats every class. It keeps `__version__` and the exception classes
  and types the `envelope`, `nmea`, `ais`, and `klv` submodules as `Any`.
  The public stubs beside each package are unchanged and are now the
  only place a class is declared. Code that imported from `marlin._core`
  directly loses its type information and should import from
  `marlin.envelope`, `marlin.nmea`, `marlin.ais`, or `marlin.klv`.
- Every binding class is marked `@final` in the stubs, matching the
  runtime: subclassing one always raised `TypeError`, and a type checker
  now reports it.
- The stubs declare constructors as `__new__`, which is what the
  extension classes define, and `__eq__` on the enums and `RawSentence`
  takes its argument positional-only. Ordinary calls type-check as
  before.

## [0.1.4] - 2026-07-07

### Added

- `marlin.nmea` typed classes `Hdg`, `Ttm`, `Tll` for the radar/heading
  sentences now decoded by `marlin-nmea-0183`, plus the enums
  `TargetStatus`, `AngleReference`, `DistanceUnits`, `AcquisitionType`
  (each with an `UNKNOWN` member for uncoded wire bytes). Standalone
  `decode_hdg` / `decode_ttm` / `decode_tll` helpers alongside the
  existing per-sentence decoders.
- `marlin.dataclasses.to_dataclass` now maps `Hdg`, `Ttm`, and `Tll`,
  backed by new frozen mirrors `dataclasses.Hdg`, `dataclasses.Ttm`,
  `dataclasses.Tll`.

## [0.1.3] - 2026-07-07

### Added

- `marlin.klv` inspection surface for tooling that reverse-engineers a KLV
  stream: `UAS_LS_KEY` (the 16-byte local-set label every packet is framed
  with), `tags()` (all 22 decodable tags as `TagInfo` with `number` / `name` /
  `unit`), `tag_number(name)`, and `tag_name(number)`. The registry comes
  straight from the Rust codec, so it stays in step with `decode` across
  releases instead of being re-derived in Python. `TagInfo` is frozen and
  hashable.

## [0.1.2] - 2026-07-06

### Added

- `marlin.klv` — Python bindings for the new `marlin-klv` crate (MISB
  ST 0601 KLV encoder/decoder). `St0601` exposes engineering-unit
  accessors (e.g. `sensor_latitude_degrees`) plus `raw_*` wire-integer
  escape hatches, both readable and writable, alongside `timestamp_us`,
  `version`, and a read-only `unknown` list. Module functions
  `decode(bytes) -> St0601`, `encode(St0601) -> bytes`, and
  `precision_timestamp(bytes) -> int | None`. `KlvError` subclasses
  `MarlinError`. This is the suite's first encoder exposed to Python —
  KLV round-trips in both directions, unlike the decode-only NMEA/AIS
  bindings.

## [0.1.1] - 2026-05-08

### Added

- Typed `Rmc` and `Gll` Python classes with full attribute getters,
  matching the new `marlin-nmea-0183` decoders. The default
  `Nmea0183Parser` iterator now surfaces `RMC` and `GLL` sentences as
  typed objects instead of `Unknown`.
- New shared types: `DataStatus` (`ACTIVE` / `VOID`), `RmcNavStatus`
  (`SAFE` / `CAUTION` / `UNSAFE` / `NOT_VALID`), and `UtcDate`
  (day / month / year_yy).
- Per-sentence extension-point functions `decode_rmc` and `decode_gll`
  alongside the existing `decode_gga` / `decode_vtg` / etc.
- Frozen dataclass mirrors `Rmc`, `Gll`, and `UtcDate` in
  `marlin.dataclasses`. `to_dataclass(msg)` dispatches both new
  variants for JSON / msgspec serialization.

### Fixed

- AIS Type 24 Part A messages now decode correctly. v0.1.0 enforced a
  168-bit minimum on both parts of Type 24, but the spec (ITU-R
  M.1371-5 Annex 8 §3.22, Table 78) defines Part A as 160 bits
  exactly. All spec-canonical Part A frames (27-character payloads with `fill_bits=2`)
  were silently rejected with a `PayloadTooShort`-equivalent error.
  Fix lives in the underlying `marlin-ais` crate.

## [0.1.0] - 2026-04-28

### Added

- Initial release of `marlin-py` — Python bindings for the Marlin Rust suite
  (envelope framing, NMEA 0183 typed decoders, AIS typed decoders + reassembly)
- Synchronous parsers: `OneShotParser`, `StreamingParser` (envelope),
  `Nmea0183Parser` (NMEA), `AisParser` (AIS) — all with iterator protocol
- Context manager support (`with parser as p: ...`) on every parser
- Async iterator helpers in `marlin.aio`: `aiter_sentences`,
  `aiter_nmea_messages`, `aiter_ais_messages` for `asyncio.StreamReader`
  integration
- Frozen dataclass mirrors in `marlin.dataclasses` with `to_dataclass(msg)`
  dispatcher — JSON / msgspec / dataclasses-asdict friendly
- Three AIS clock modes (no-timeout / auto / manual) with deterministic-replay
  guarantee on `clock="manual"`
- Six runnable examples under `bindings/python/examples/`
- Type stubs (`py.typed` + `.pyi` files) for full mypy --strict coverage
- CI workflow: wheel builds for Linux x86_64/aarch64, macOS universal2,
  Windows x86_64; pytest + mypy strict; sdist
- Hypothesis property tests verifying panic-freedom on arbitrary byte input
