//! Shared test helpers. Only compiled into test builds.
//!
//! Kept minimal on purpose — just sentence and TAG block construction
//! utilities, and the list of malformed TAG blocks.
//! Assertions live in each test module.

#![cfg(test)]
#![allow(dead_code)]

use alloc::vec::Vec;

use crate::TagBlocks;

/// Closed TAG blocks that are not `\content*hh\`: no `*`, empty, and a
/// checksum field that is not two hex digits.
pub(crate) const MALFORMED_TAG_BLOCKS: [&[u8]; 8] = [
    b"\\c:1\\",
    b"\\\\",
    b"\\c:1*5\\",
    b"\\c:1*ZZ\\",
    b"\\c:1*555\\",
    b"\\c:1*\\",
    b"\\c:1*5Z\\",
    b"\\c:1*Z5\\",
];

/// Build `$<body>*<HH>` with no terminator. `HH` is the XOR checksum of
/// `body` as two uppercase hex digits.
pub(crate) fn build_sentence(body: &[u8]) -> Vec<u8> {
    build_with_delim_and_term(b'$', body, b"")
}

/// Build `$<body>*<HH><terminator>` with the given terminator bytes.
pub(crate) fn build_with_terminator(body: &[u8], terminator: &[u8]) -> Vec<u8> {
    build_with_delim_and_term(b'$', body, terminator)
}

/// Build `<delim><body>*<HH><terminator>`. `delim` is typically `$` or `!`.
pub(crate) fn build_with_delim_and_term(delim: u8, body: &[u8], terminator: &[u8]) -> Vec<u8> {
    let checksum = xor_checksum(body);
    let mut out = Vec::with_capacity(
        body.len()
            .saturating_add(4)
            .saturating_add(terminator.len()),
    );
    out.push(delim);
    out.extend_from_slice(body);
    out.push(b'*');
    out.extend_from_slice(&hex_ascii(checksum, HexCase::Upper));
    out.extend_from_slice(terminator);
    out
}

/// Build a sentence with the checksum rendered in lowercase hex, useful
/// for verifying case-insensitive acceptance.
pub(crate) fn build_with_lowercase_checksum(body: &[u8]) -> Vec<u8> {
    let checksum = xor_checksum(body);
    let mut out = Vec::with_capacity(body.len().saturating_add(4));
    out.push(b'$');
    out.extend_from_slice(body);
    out.push(b'*');
    out.extend_from_slice(&hex_ascii(checksum, HexCase::Lower));
    out
}

/// Build a sentence whose declared checksum deliberately differs from the
/// XOR of its body, for bad-checksum tests.
pub(crate) fn build_with_wrong_checksum(body: &[u8]) -> Vec<u8> {
    let checksum = xor_checksum(body).wrapping_add(1); // guaranteed wrong
    let mut out = Vec::with_capacity(body.len().saturating_add(4));
    out.push(b'$');
    out.extend_from_slice(body);
    out.push(b'*');
    out.extend_from_slice(&hex_ascii(checksum, HexCase::Upper));
    out
}

pub(crate) fn xor_checksum(body: &[u8]) -> u8 {
    body.iter().fold(0u8, |acc, &b| acc ^ b)
}

/// Build `\<tag>*<HH>\$<body>*<HH>` with valid TAG and sentence checksums.
pub(crate) fn build_with_tag(tag_content: &[u8], sentence_body: &[u8]) -> Vec<u8> {
    build_with_tag_inner(tag_content, sentence_body, TagChecksumMode::Valid, b"")
}

/// Build a TAG-prefixed sentence with a deliberately-wrong TAG checksum.
/// Sentence checksum remains valid — the sentence should still parse
/// (ADR-0006).
pub(crate) fn build_with_bad_tag_checksum(tag_content: &[u8], sentence_body: &[u8]) -> Vec<u8> {
    build_with_tag_inner(tag_content, sentence_body, TagChecksumMode::Wrong, b"")
}

/// Build a TAG-prefixed sentence with a trailing terminator.
pub(crate) fn build_with_tag_and_terminator(
    tag_content: &[u8],
    sentence_body: &[u8],
    terminator: &[u8],
) -> Vec<u8> {
    build_with_tag_inner(
        tag_content,
        sentence_body,
        TagChecksumMode::Valid,
        terminator,
    )
}

/// Build `\<content>*<HH>\`: a TAG block with a valid checksum and no
/// sentence after it.
pub(crate) fn closed_tag_block(content: &[u8]) -> Vec<u8> {
    tag_block(content, xor_checksum(content))
}

/// Build a closed TAG block whose checksum deliberately mismatches its
/// content. The TAG block is still well-formed (ADR-0006).
pub(crate) fn closed_tag_block_with_bad_checksum(content: &[u8]) -> Vec<u8> {
    tag_block(content, xor_checksum(content).wrapping_add(1))
}

/// Build `\<content>*<HH>`: a TAG block cut before its closing backslash.
pub(crate) fn unclosed_tag_block(content: &[u8]) -> Vec<u8> {
    let mut block = closed_tag_block(content);
    block.pop();
    block
}

/// The content of each TAG block of `run`, in the order sent.
pub(crate) fn contents(run: TagBlocks<'_>) -> Vec<&[u8]> {
    run.iter().map(|t| t.content).collect()
}

/// Join the parts into one buffer.
pub(crate) fn concat(parts: &[&[u8]]) -> Vec<u8> {
    let cap = parts.iter().map(|p| p.len()).sum();
    let mut out = Vec::with_capacity(cap);
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

#[derive(Copy, Clone)]
enum TagChecksumMode {
    Valid,
    Wrong,
}

fn build_with_tag_inner(
    tag_content: &[u8],
    sentence_body: &[u8],
    tag_mode: TagChecksumMode,
    terminator: &[u8],
) -> Vec<u8> {
    let mut tag_cksum = xor_checksum(tag_content);
    if matches!(tag_mode, TagChecksumMode::Wrong) {
        tag_cksum = tag_cksum.wrapping_add(1);
    }

    let mut out = tag_block(tag_content, tag_cksum);
    out.push(b'$');
    out.extend_from_slice(sentence_body);
    out.push(b'*');
    out.extend_from_slice(&hex_ascii(xor_checksum(sentence_body), HexCase::Upper));
    out.extend_from_slice(terminator);
    out
}

/// `\<content>*<HH>\`, with `HH` the given checksum.
fn tag_block(content: &[u8], checksum: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len().saturating_add(5));
    out.push(b'\\');
    out.extend_from_slice(content);
    out.push(b'*');
    out.extend_from_slice(&hex_ascii(checksum, HexCase::Upper));
    out.push(b'\\');
    out
}

#[derive(Copy, Clone)]
enum HexCase {
    Upper,
    Lower,
}

fn hex_ascii(b: u8, case: HexCase) -> [u8; 2] {
    [nibble(b >> 4, case), nibble(b & 0x0F, case)]
}

fn nibble(n: u8, case: HexCase) -> u8 {
    if n < 10 {
        b'0' + n
    } else {
        match case {
            HexCase::Upper => b'A' + (n - 10),
            HexCase::Lower => b'a' + (n - 10),
        }
    }
}
