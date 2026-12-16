"""marlin.klv — MISB ST 0601 (UAS Datalink Local Set) KLV encoder/decoder."""

from .. import _core

KlvError: type[Exception] = _core.KlvError
KlvDecodeError: type[Exception] = _core.KlvDecodeError
KlvEncodeError: type[Exception] = _core.KlvEncodeError
KlvSplitError: type[Exception] = _core.KlvSplitError
Packet = _core.klv.Packet
St0601 = _core.klv.St0601
TagInfo = _core.klv.TagInfo
UAS_LS_KEY: bytes = _core.klv.UAS_LS_KEY
decode = _core.klv.decode
encode = _core.klv.encode
packets = _core.klv.packets
precision_timestamp_us = _core.klv.precision_timestamp_us
tags = _core.klv.tags
tag_number = _core.klv.tag_number
tag_name = _core.klv.tag_name

__all__ = [
    "UAS_LS_KEY",
    "KlvDecodeError",
    "KlvEncodeError",
    "KlvError",
    "KlvSplitError",
    "Packet",
    "St0601",
    "TagInfo",
    "decode",
    "encode",
    "packets",
    "precision_timestamp_us",
    "tag_name",
    "tag_number",
    "tags",
]
