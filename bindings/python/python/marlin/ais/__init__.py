"""Typed AIS decoders + multi-sentence reassembly."""

from typing import Literal, Union

from .. import _core

AisError: type[Exception] = _core.AisError
ReassemblyError: type[Exception] = _core.ReassemblyError
PartialDiscardedError: type[Exception] = _core.PartialDiscardedError
GroupDiscardedError: type[Exception] = _core.GroupDiscardedError
PayloadBelowFloorError: type[Exception] = _core.PayloadBelowFloorError

# Data enums
AisVersion = _core.ais.AisVersion
AltitudeSensor = _core.ais.AltitudeSensor
AtonType = _core.ais.AtonType
EpfdType = _core.ais.EpfdType
HazardCategory = _core.ais.HazardCategory
ManoeuvreIndicator = _core.ais.ManoeuvreIndicator
NavStatus = _core.ais.NavStatus
PositionLatency = _core.ais.PositionLatency
PositioningStatus = _core.ais.PositioningStatus
ShipCategory = _core.ais.ShipCategory
ShipSubtype = _core.ais.ShipSubtype
TransmissionControl = _core.ais.TransmissionControl
TransmitPower = _core.ais.TransmitPower
TurnDirection = _core.ais.TurnDirection
VdesCapabilities = _core.ais.VdesCapabilities

# Value types
Dimensions = _core.ais.Dimensions
Eta = _core.ais.Eta
ManufacturerId = _core.ais.ManufacturerId
ShipType = _core.ais.ShipType
UtcDateTime = _core.ais.UtcDateTime

# Sum types in field position (ADR-0009), one variant class per Rust
# variant: `RateOfTurn.DegPerMin` / `RateOfTurn.NoIndicator`,
# `Timestamp.Second` / `Timestamp.PositioningStatus`,
# `Type24BExtent.Dimensions` / `Type24BExtent.MothershipMmsi`.
RateOfTurn = _core.ais.RateOfTurn
Timestamp = _core.ais.Timestamp
Type24BExtent = _core.ais.Type24BExtent

# Power-user primitive
BitReader = _core.ais.BitReader

# Message variants
AidToNavigationReport = _core.ais.AidToNavigationReport
BaseStationReport = _core.ais.BaseStationReport
ExtendedPositionReportB = _core.ais.ExtendedPositionReportB
Other = _core.ais.Other
PositionReportA = _core.ais.PositionReportA
PositionReportB = _core.ais.PositionReportB
SarAircraftPositionReport = _core.ais.SarAircraftPositionReport
SatelliteMessage = _core.ais.SatelliteMessage
StaticAndVoyageA = _core.ais.StaticAndVoyageA
StaticDataB24A = _core.ais.StaticDataB24A
StaticDataB24B = _core.ais.StaticDataB24B

# Any decoded message body; `AisMessage.body` is one of these. A later
# version can add a class.
AisMessageBody = Union[
    PositionReportA,
    BaseStationReport,
    StaticAndVoyageA,
    SarAircraftPositionReport,
    PositionReportB,
    ExtendedPositionReportB,
    AidToNavigationReport,
    StaticDataB24A,
    StaticDataB24B,
    SatelliteMessage,
    Other,
]

# Outer message wrapper
AisMessage = _core.ais.AisMessage
# Its `type_tag`: the string that names the kind of the body. A later
# version can add a string, for a message whose type tag is "other" today.
TypeTag = Literal[
    "type1",
    "type2",
    "type3",
    "type4",
    "type5",
    "type9",
    "type11",
    "type18",
    "type19",
    "type21",
    "type24a",
    "type24b",
    "type27",
    "other",
]

# A message with the TAG blocks of the lines that carried it
TaggedAisMessage = _core.ais.TaggedAisMessage

# The discard record of a `PartialDiscardedError`
DiscardedPartial = _core.ais.DiscardedPartial

# Parser
# The `clock` argument of `AisParser`: who drives its two age limits.
ClockMode = Literal["auto", "manual"]
AisParser = _core.ais.AisParser

__all__ = [
    "AidToNavigationReport",
    "AisError",
    "AisMessage",
    "AisMessageBody",
    "AisParser",
    "AisVersion",
    "AltitudeSensor",
    "AtonType",
    "BaseStationReport",
    "BitReader",
    "ClockMode",
    "Dimensions",
    "DiscardedPartial",
    "EpfdType",
    "Eta",
    "ExtendedPositionReportB",
    "GroupDiscardedError",
    "HazardCategory",
    "ManoeuvreIndicator",
    "ManufacturerId",
    "NavStatus",
    "Other",
    "PartialDiscardedError",
    "PayloadBelowFloorError",
    "PositionLatency",
    "PositionReportA",
    "PositionReportB",
    "PositioningStatus",
    "RateOfTurn",
    "ReassemblyError",
    "SarAircraftPositionReport",
    "SatelliteMessage",
    "ShipCategory",
    "ShipSubtype",
    "ShipType",
    "StaticAndVoyageA",
    "StaticDataB24A",
    "StaticDataB24B",
    "TaggedAisMessage",
    "Timestamp",
    "TransmissionControl",
    "TransmitPower",
    "TurnDirection",
    "Type24BExtent",
    "TypeTag",
    "UtcDateTime",
    "VdesCapabilities",
]
