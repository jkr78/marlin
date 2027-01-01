"""AIS test sentences shared by the unit tests.

One copy of every pinned AIVDM sentence the unit tests feed to a parser,
plus the ``aivdm`` builder for ad hoc wrappers. The golden tests read
their vectors from ``.nmea`` fixture files instead and do not import
this.
"""

from __future__ import annotations


def aivdm(
    frag_count: int,
    frag_num: int,
    seq_id: int | None,
    channel: str | None,
    payload: bytes,
    fill_bits: int,
) -> bytes:
    """Wrap ``payload`` in an ``!AIVDM`` sentence with a valid checksum.

    Mirror of ``marlin_ais::testing::build_aivdm``: XOR over
    ``AIVDM,<fields>`` and ``!...*hh\\r\\n`` framing.
    """
    parts = [b"AIVDM", str(frag_count).encode(), str(frag_num).encode()]
    parts.append(b"" if seq_id is None else str(seq_id).encode())
    parts.append(b"" if channel is None else channel.encode())
    parts.append(payload)
    parts.append(str(fill_bits).encode())
    body = b",".join(parts)
    x = 0
    for b in body:
        x ^= b
    return b"!" + body + b"*%02X\r\n" % x


def tag_block(content: bytes) -> bytes:
    """Build a TAG block with a valid checksum, to put before a sentence.

    Mirror of ``marlin_ais::testing::tag_block``.
    """
    x = 0
    for b in content:
        x ^= b
    return b"\\" + content + b"*%02X\\" % x


# The workspace's sample Type 1 sentence (position report A), also used
# by the Rust crate (crates/marlin-ais/src/parser.rs) and the envelope
# fixture 03_aivdm_encapsulation.nmea. Raw rate of turn is -128.
AIVDM_TYPE1 = b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23\r\n"

# Synthetic Type 1 payloads (MMSI 123456789, every other field zero) with
# raw rate of turn +127 and -127. There is no Python-side bit packer; the
# armored strings are pinned by the Rust BitWriter test
# `rate_of_turn_no_indicator_payloads_armor_to_known_strings` in
# crates/marlin-ais/src/position_report_a.rs.
AIVDM_TYPE1_ROT_PLUS_127 = b"!AIVDM,1,1,,A,11mg=5@Oh0000000000000000000,0*73\r\n"
AIVDM_TYPE1_ROT_MINUS_127 = b"!AIVDM,1,1,,A,11mg=5@P@0000000000000000000,0*44\r\n"

# Synthetic Type 1 payload (MMSI 123456789, every other field zero) with
# repeat indicator 2. The armored string is pinned by the Rust BitWriter
# test `repeat_indicator_payload_armors_to_known_string` in
# crates/marlin-ais/src/message.rs.
AIVDM_TYPE1_REPEAT_INDICATOR_2 = b"!AIVDM,1,1,,A,1Qmg=5@000000000000000000000,0*34\r\n"

# Synthetic Type 1 payload (MMSI 123456789) whose every partitioned field
# carries an undefined or over-range code: navigational status 9, SOG 1022,
# longitude +181° + 1, latitude +91° + 1, COG 3601, heading 360, timestamp
# 61, manoeuvre 3. Pinned by the Rust BitWriter test
# `undefined_code_payload_armors_to_known_string` in
# crates/marlin-ais/src/position_report_a.rs.
AIVDM_TYPE1_INVALID_AND_OVER_RANGE = aivdm(1, 1, None, "A", b"11mg=5I0?v<tSF2l4Q@N4KAsP000", 0)

# Synthetic Type 1 payload (MMSI 123456789, every other field zero) with
# navigational status 11 (towing astern) and the transmit power bit set.
# Pinned by the Rust BitWriter test
# `edition_6_payload_armors_to_known_string` in
# crates/marlin-ais/src/position_report_a.rs.
AIVDM_TYPE1_EDITION_6 = aivdm(1, 1, None, "A", b"11mg=5K000000000000000004000", 0)

# Type 2 and Type 3 position reports: gpsd test/sample.aivdm
# (BSD-2-Clause), one sentence each, from the sections "Type 2" and
# "Type 3". Its decodes give MMSI 356302000 and 563808000.
AIVDM_TYPE2_GPSD = b"!AIVDM,1,1,,B,25Cjtd0Oj;Jp7ilG7=UkKBoB0<06,0*60\r\n"
AIVDM_TYPE3_GPSD = b"!AIVDM,1,1,,A,38Id705000rRVJhE7cl9n;160000,0*40\r\n"

# Type 4 and Type 11 base station reports: gpsd test/sample.aivdm
# (BSD-2-Clause), sections "Type 4" and "Type 11". Its decodes give
# MMSI 3669702 at 2007-05-14 19:57:39, -45811417 and 22130260 in
# 1/10 000 minute, a surveyed position, radio status 0x105DF; and MMSI
# 304137000 at 2009-05-22 02:22:40, -56644610 and 17045470, GPS, radio
# status 0. The gpsd line of the Type 11 has receiver fields after its
# checksum, which are left out here.
AIVDM_TYPE4_GPSD = b"!AIVDM,1,1,,A,403OviQuMGCqWrRO9>E6fE700@GO,0*4D\r\n"
AIVDM_TYPE11_GPSD = b"!AIVDM,1,1,,B,;4R33:1uUK2F`q?mOt@@GoQ00000,0*5D\r\n"

# Synthetic Type 11 payload (MMSI 123456789, 2026-12-31 00:00:00) with
# the transmission control bit set, which no sample of gpsd has. Pinned
# by the Rust BitWriter test `request_payload_armors_to_known_string` in
# crates/marlin-ais/src/base_station_report.rs.
AIVDM_TYPE11_REQUEST = aivdm(1, 1, None, "A", b";1mg=5Avc?P000000000000P0000", 0)

# A Type 4 of the same file whose codes are outside their ranges: year
# 10196, longitude 123070132 and latitude 65599231 in 1/10 000 minute.
# Its month is the not-available code beside day 24 and 09:57:37, its
# EPFD type is 14, its spare bits are not zero and its RAIM flag is set.
AIVDM_TYPE4_GPSD_INVALID_CODES = b"!AIVDM,1,1,,B,4>O7m7Iu@<9qUfbtm`vSnwvH20S8,0*46\r\n"

# Type 27 AIS satellite messages: gpsd test/sample.aivdm (BSD-2-Clause),
# its two sentences headed "Type 27". The first is 96 bits, and its decode
# gives MMSI 236091959, navigational status 3, -92521 and 52239 in
# 1/10 minute, speed 0 and course 0. The second was handed over at 168
# bits, a full slot: MMSI 206914217, navigational status 2, 82214 and
# 2904, speed 57 and course 167, with the spare bit set. Both carry
# repeat indicator 1, where the standard asks for 3.
AIVDM_TYPE27_GPSD = b"!AIVDM,1,1,,A,KCQ9r=hrFUnH7P00,0*41\r\n"
AIVDM_TYPE27_GPSD_168_BITS = b"!AIVDM,1,1,,B,KC5E2b@U19PFdLbMuc5=ROv62<7m,0*16\r\n"

# A Type 27 of 96 bits with the position latency bit set, which neither
# sample of gpsd has: MMSI 577305000, moored, -4000 and 3000 in
# 1/10 minute, 12 kn on course 223. The Rust test
# `contributed_vector_96_bits_with_the_latency_bit_set` in
# crates/marlin-ais/src/satellite_message.rs holds the same payload.
AIVDM_TYPE27_LATENCY_OVER_5_S = aivdm(1, 1, None, "A", b"K8VSqb9OhH0GL6=v", 0)

# Synthetic Type 27 payload (MMSI 123456789) whose every partitioned
# field carries an undefined or over-range code: navigational status 9,
# longitude +180° + 1/10 minute, latitude +90° + 1/10 minute, speed 62
# and course 360. Pinned by the Rust BitWriter test
# `undefined_code_payload_armors_to_known_string` in
# crates/marlin-ais/src/satellite_message.rs.
AIVDM_TYPE27_INVALID_AND_OVER_RANGE = aivdm(1, 1, None, "A", b"Kimg=5BFUpFUpwFP", 0)

# Type 22 channel management message: gpsd test/sample.aivdm
# (BSD-2-Clause), section "Type 22". Its decode gives MMSI 3160048,
# channels 2087 and 2088, and an area from -44100, 27330 (north-east) to
# -48100, 25400 (south-west) in 1/10 minute. Type 22 is a message type
# that is not decoded.
AIVDM_TYPE22_GPSD = b"!AIVDM,1,1,,A,F030ot22N2P6aoQbhe4736L20000,0*1A\r\n"

# Synthetic Type 18 payload (MMSI 123456789, every other field zero) with
# the transmit power bit set. Pinned by the Rust BitWriter test
# `low_power_payload_armors_to_known_string` in
# crates/marlin-ais/src/position_report_b.rs.
AIVDM_TYPE18_LOW_POWER = aivdm(1, 1, None, "A", b"B1mg=5@0000000000000000@0000", 0)

# Type 19 extended position report B: gpsd test/sample.aivdm
# (BSD-2-Clause), section "Type 19". Its decode gives MMSI 367059850 and
# the name "CAPT.J.RIMES".
AIVDM_TYPE19_GPSD = (
    b"!AIVDM,1,1,,B,C5N3SRgPEnJGEBT>NhWAwwo862PaLELTBJ:V00000000S0D:R220,0*0B\r\n"
)

# Type 5 (StaticAndVoyageA) in two fragments: the multi-fragment example
# of gpsd www/AIVDM.adoc (BSD-2-Clause), sent here on channel A where
# the document has B. 424 bits. The Rust crate's parser tests use the
# same payloads (crates/marlin-ais/src/parser.rs).
AIVDM_TYPE5_FRAG1 = (
    b"!AIVDM,2,1,3,A,"
    b"55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,"
    b"0*3D\r\n"
)
AIVDM_TYPE5_FRAG2 = b"!AIVDM,2,2,3,A,1@0000000000000,2*56\r\n"

# Type 9 SAR aircraft position report: gpsd test/sample.aivdm T9-2
# (BSD-2-Clause). Its .chk file gives mmsi 111232511, altitude 303 m,
# SOG 42 kn, 6.27884°W 58.144°N, COG 154.5°, second 15, DTE 1, radio 0x8270.
AIVDM_TYPE9_GPSD_T9_2 = b"!AIVDM,1,1,,B,91b55wi;hbOS@OdQAC062Ch2089h,0*30\r\n"

# Type 24 Part A: gpsd test/sample.aivdm (BSD-2-Clause), section
# "Type 24", the first of its pair. 160 bits. Its decode gives MMSI
# 271041815 and the name "PROGUY". The Rust crate decodes the same
# sentence (crates/marlin-ais/src/message.rs).
AIVDM_TYPE24A_GPSD = b"!AIVDM,1,1,,A,H42O55i18tMET00000000000000,2*6D\r\n"

# Type 24 Part B recorded off the air, from the gpsd regression log
# test/daemon/ais-raw-messages.log (BSD-2-Clause). Its 42-bit
# identification field holds the three fields of a manufacturer ID
# (mnemonic code "SMT", unit model code 1, unit serial number 479239),
# which read as seven characters give "SMTE5@G".
AIVDM_TYPE24B_MANUFACTURER_ID = b"!AIVDM,1,1,,B,H5O<UmTUC=D5m07G4=qplq0p8440,0*6D\r\n"

# Synthetic Type 24 Part B from auxiliary-craft MMSI 987654321 (ship type
# 37, vendor "VND1234", call sign "CS001", EPFD GPS) whose 30 extent bits
# hold the mother-ship MMSI 211000123. Pinned by the Rust BitWriter test
# `part_b_auxiliary_craft_payload_armors_to_known_string` in
# crates/marlin-ais/src/static_data_b.rs.
AIVDM_TYPE24B_AUXILIARY_CRAFT = b"!AIVDM,1,1,,A,H>eq`dDUF>4ijkl3Chhi00<Tqds4,0*3A\r\n"

# Synthetic Type 24 Part B (MMSI 123456789) whose ship type is the
# regional-use code 100, which is outside ITU-R M.1371-6 Table 51.
# Pinned by the Rust BitWriter test
# `part_b_ship_type_100_payload_armors_to_known_string` in
# crates/marlin-ais/src/static_data_b.rs.
AIVDM_TYPE24B_SHIP_TYPE_100 = aivdm(1, 1, None, "A", b"H1mg=5ETF>4ijkl3Chhi003h:530", 0)

# Synthetic Type 24 Part B (MMSI 123456789) with EPFD 9 (BDS) and VDES
# capabilities 3, both of which edition 6 of ITU-R M.1371 assigns.
# Pinned by the Rust BitWriter test
# `part_b_edition_6_payload_armors_to_known_string` in
# crates/marlin-ais/src/static_data_b.rs.
AIVDM_TYPE24B_EDITION_6 = aivdm(1, 1, None, "A", b"H1mg=5DUF>4ijkl3Chhi003h:53W", 0)

# Synthetic Type 21 (MMSI 992471234, aid type 2, name "NORTH CARDINAL")
# whose name extension is the label "@@@LB1". Pinned by the Rust
# BitWriter test `label_payload_armors_to_known_string` in
# crates/marlin-ais/src/aid_to_navigation_report.rs.
AIVDM_TYPE21_LABEL = aivdm(
    1, 1, None, "A", b"E>jO`hQ77a:4@1Pa24W0V00000000000000000000000000030d@", 0
)

# Type 21 aid-to-navigation report: gpsd test/sample.aivdm T21-1
# (BSD-2-Clause), two fragments, 346 bits. Its .chk file gives mmsi
# 123456789, aid type 20 (cardinal mark N), name "CHINA ROSE MURPHY
# EXPRESS ALERT" (20 + 12 characters), 122.698592°W 47.920618°N, dims
# 5/5/5/5, EPFD GPS, second 50, status 165.
AIVDM_TYPE21_GPSD_T21_1_FRAG1 = (
    b"!AIVDM,2,1,5,B,E1mg=5J1T4W0h97aRh6ba84<h2d;W:Te=eLvH50```q,0*46\r\n"
)
AIVDM_TYPE21_GPSD_T21_1_FRAG2 = b"!AIVDM,2,2,5,B,:D44QDlp0C1DU00,2*36\r\n"

# Type 21 gpsd T21-2 (BSD-2-Clause), two fragments, 368 bits: over the
# 360-bit maximum, with a 16-character all-@ extension. mmsi 4000003, aid
# type 30 (special mark); the decoder keeps the embedded @ and yields
# name "IBC G BUOY@?????????" where gpsd stops at the first @.
AIVDM_TYPE21_GPSD_T21_2_FRAG1 = (
    b"!AIVDM,2,1,8,B,"
    b"E03l90w4Q1h3h1:WdPOwwwwwwwwlQdn`:e55020@@@gP0000000000000000,"
    b"0*47\r\n"
)
AIVDM_TYPE21_GPSD_T21_2_FRAG2 = b"!AIVDM,2,2,8,B,00,4*19\r\n"
