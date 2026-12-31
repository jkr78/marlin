#!/usr/bin/env python3
"""Decode an AIVDM log into AIS messages.

Demonstrates:
 - single-fragment Type 1 (position report A)
 - multi-fragment Type 5 (static + voyage data) reassembly
"""

from marlin.ais import AisParser, AisMessage, Other, PositionReportA, StaticAndVoyageA

# Type 1: position report A, single fragment. A synthetic sentence.
# Type 5: static + voyage data, split across two !AIVDM fragments
# sharing sequential id 3: the multi-fragment example of gpsd
# www/AIVDM.adoc (BSD-2-Clause).
LOG = (
    b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23\r\n"
    b"!AIVDM,2,1,3,B,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3E\r\n"
    b"!AIVDM,2,2,3,B,1@0000000000000,2*55\r\n"
)


def describe(msg: AisMessage) -> str:
    """Return a human-readable one-liner for a decoded AIS message."""
    body = msg.body
    if isinstance(body, Other):
        return f"type={msg.type_tag} msg_type={body.msg_type}"
    mmsi = body.mmsi
    if isinstance(body, PositionReportA):
        # `.value` is None unless the field holds a value: not available,
        # over-range and invalid states print as None here.
        lat = body.latitude_deg.value
        lon = body.longitude_deg.value
        return f"mmsi={mmsi} type={msg.type_tag} lat={lat} lon={lon}"
    if isinstance(body, StaticAndVoyageA):
        name = body.vessel_name.value
        return f"mmsi={mmsi} type={msg.type_tag} name={name!r}"
    return f"mmsi={mmsi} type={msg.type_tag}"


def main() -> None:
    parser = AisParser.streaming()
    parser.feed(LOG)
    for msg in parser:
        print(describe(msg))


if __name__ == "__main__":
    main()
