# Past-end bit reads saturate to zero

A `BitReader` read past the end of its buffer returns zero bits rather than
an error. Each typed decoder first rejects a payload shorter than its fixed
minimum with `PayloadTooShort`; past that check, a payload that ends inside
a variable-length tail decodes with the remaining fields at their zero
values instead of failing the whole message, and no input-driven path can
panic. The alternative, a `Result` on every read, was turned down: it would
thread error handling through every field decoder for a condition the
minimum-length check already catches where it matters, and the zero reads
are deterministic and fuzz-verified. A caller who needs to know whether a
field was present checks `remaining()` before reading.

`string` is the exception, from 0.4. Its result has no fixed size, so
padding it with the zeros of a past-end read let the count of characters
decide how much memory a read took: a count that no allocation could meet
panicked on the capacity or aborted the process, and a smaller one took
memory in proportion to itself. It stops at the end in place of padding:
it has a character for each 6-bit group that starts before the end, a
group the end cuts is read with zeros as above, and the cursor advances by
the whole count. The end is `total_bits` or the end of the buffer,
whichever comes first. The characters left out are the `@` that zeros
decode to. No body decoder asks for a character past `total_bits`, and one
given a buffer shorter than that decodes what it did, so no decoded
message changed. A clamp on the count, as `u` clamps a width to 64, was
turned down because the standard has no number that bounds a string; a
`Result` on `string` alone was turned down for the reason above.

The cursor moves by the count of a read whether or not the bits are
there, and from 0.4 that rule is public: `position()` reports the cursor,
which can be above `total_bits`, and `skip` moves it by any count of
bits, with no read and no clamp to 64. A read moves it by its width,
which `u` and `i` clamp to 64, and `string` by 6 bits a character. It
stops at `usize::MAX`. A `skip` that stopped at the end, while a read
does not, was turned down: it would leave the reader where a read of the
same width does not, and a caller that keeps a position, as the Python
`BitReader` does between two reads, could not put a reader back where a
read past the end had left it. A cursor that stopped at the end for
every operation was turned down as well: a read has moved it past the
end in each release, and the `repr` of the Python `BitReader` prints it.
