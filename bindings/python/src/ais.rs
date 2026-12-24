//! Python wrappers for `marlin-ais`.
//!
//! The data primitives (int-backed enums, the `ShipType` / `Dimensions` /
//! `Eta` / `ManufacturerId` value types and the three sum types
//! `RateOfTurn`, `Timestamp` and `Type24BExtent`) come first, then the
//! typed message classes, the `AisMessage` wrapper, the `BitReader`
//! primitive and the parser. Every
//! field the Rust decoder carries as a `FieldState<T>` is a
//! `marlin.field.FieldState` property here, converted through
//! `crate::field::{to_py, field_arg}`; a sum type in field position is a
//! frozen class with one variant class per Rust variant (ADR-0009).

use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyInt, PyModule, PyTuple};
use pyo3::{IntoPyObjectExt, PyClass};

use marlin_ais::{
    AidToNavigationReport as RustAidToNavigationReport, AisCorrection as RustAisCorrection,
    AisDecodeOptions as RustAisDecodeOptions, AisFragmentParser, AisMessageBody, AisReassembler,
    AisVersion as RustAisVersion, AltitudeSensor as RustAltitudeSensor, AtonType as RustAtonType,
    BaseStationReport as RustBaseStationReport, BitReader as RustBitReader,
    Dimensions as RustDimensions, DiscardCause, DiscardedPartial as RustDiscardedPartial,
    EpfdType as RustEpfdType, Eta as RustEta,
    ExtendedPositionReportB as RustExtendedPositionReportB, FieldState,
    HazardCategory as RustHazardCategory, LongPayload as RustLongPayload,
    LongRangePositionReport as RustLongRangePositionReport,
    ManoeuvreIndicator as RustManoeuvreIndicator, ManufacturerId as RustManufacturerId,
    NavStatus as RustNavStatus, PositionReportA as RustPositionReportA,
    PositionReportB as RustPositionReportB, PositioningStatus as RustPositioningStatus,
    RateOfTurn as RustRateOfTurn, SarAircraftPositionReport as RustSarAircraftPositionReport,
    ShipCategory as RustShipCategory, ShipSubtype as RustShipSubtype, ShipType as RustShipType,
    ShortPayload as RustShortPayload, StaticAndVoyageA as RustStaticAndVoyageA,
    StaticDataB24A as RustStaticDataB24A, StaticDataB24B as RustStaticDataB24B,
    Timestamp as RustTimestamp, TransmitPower as RustTransmitPower,
    TurnDirection as RustTurnDirection, Type24BExtent as RustType24BExtent,
    VdesCapabilities as RustVdesCapabilities, DEFAULT_MAX_PARTIALS,
};
use marlin_nmea_envelope::{
    Parser, Streaming, TagBlockGroupAssembler, DEFAULT_MAX_GROUP_LINES, DEFAULT_MAX_LINE_LEN,
    DEFAULT_MAX_OPEN_GROUPS,
};

use crate::envelope::{pull_next, PyChecksumPolicy, PyTagBlocks};
use crate::errors::ais_err;
use crate::field::{
    enum_state, field_arg, hash_properties, name_and_document_variants, repr_properties, to_py,
    unsupported_variant, PyFieldState,
};

// ---------- NavStatus ----------

/// Navigation status of a Class A position report. The int values are the
/// 4-bit wire codes 0 to 8, 11, 12 and 14.
///
/// Code 15 (not defined) decodes to `FieldState.NotAvailable()` and the
/// reserved codes 9, 10 and 13 to `FieldState.Invalid(code)` on the
/// message, so neither is a member here.
#[pyclass(
    name = "NavStatus",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyNavStatus {
    #[pyo3(name = "UNDERWAY")]
    Underway = 0,
    #[pyo3(name = "AT_ANCHOR")]
    AtAnchor = 1,
    #[pyo3(name = "NOT_UNDER_COMMAND")]
    NotUnderCommand = 2,
    #[pyo3(name = "RESTRICTED_MANOEUVRABILITY")]
    RestrictedManoeuvrability = 3,
    #[pyo3(name = "CONSTRAINED_BY_DRAUGHT")]
    ConstrainedByDraught = 4,
    #[pyo3(name = "MOORED")]
    Moored = 5,
    #[pyo3(name = "AGROUND")]
    Aground = 6,
    #[pyo3(name = "ENGAGED_IN_FISHING")]
    EngagedInFishing = 7,
    #[pyo3(name = "UNDERWAY_SAILING")]
    UnderwaySailing = 8,
    #[pyo3(name = "TOWING_ASTERN")]
    TowingAstern = 11,
    #[pyo3(name = "PUSHING_AHEAD_OR_TOWING_ALONGSIDE")]
    PushingAheadOrTowingAlongside = 12,
    #[pyo3(name = "AIS_SART_ACTIVE")]
    AisSartActive = 14,
}

impl TryFrom<RustNavStatus> for PyNavStatus {
    type Error = PyErr;

    fn try_from(v: RustNavStatus) -> PyResult<Self> {
        Ok(match v {
            RustNavStatus::Underway => Self::Underway,
            RustNavStatus::AtAnchor => Self::AtAnchor,
            RustNavStatus::NotUnderCommand => Self::NotUnderCommand,
            RustNavStatus::RestrictedManoeuvrability => Self::RestrictedManoeuvrability,
            RustNavStatus::ConstrainedByDraught => Self::ConstrainedByDraught,
            RustNavStatus::Moored => Self::Moored,
            RustNavStatus::Aground => Self::Aground,
            RustNavStatus::EngagedInFishing => Self::EngagedInFishing,
            RustNavStatus::UnderwaySailing => Self::UnderwaySailing,
            RustNavStatus::TowingAstern => Self::TowingAstern,
            RustNavStatus::PushingAheadOrTowingAlongside => Self::PushingAheadOrTowingAlongside,
            RustNavStatus::AisSartActive => Self::AisSartActive,
            other => return Err(unsupported_variant("NavStatus", &other)),
        })
    }
}

// ---------- ManoeuvreIndicator ----------

/// Special manoeuvre indicator of a Class A position report. The int values
/// are the 2-bit wire codes 1 and 2.
///
/// Code 0 decodes to `FieldState.NotAvailable()` and the reserved code 3
/// to `FieldState.Invalid(3)` on the message, so neither is a member
/// here.
#[pyclass(
    name = "ManoeuvreIndicator",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyManoeuvreIndicator {
    #[pyo3(name = "NO_SPECIAL")]
    NoSpecial = 1,
    #[pyo3(name = "SPECIAL")]
    Special = 2,
}

impl TryFrom<RustManoeuvreIndicator> for PyManoeuvreIndicator {
    type Error = PyErr;

    fn try_from(v: RustManoeuvreIndicator) -> PyResult<Self> {
        Ok(match v {
            RustManoeuvreIndicator::NoSpecial => Self::NoSpecial,
            RustManoeuvreIndicator::Special => Self::Special,
            other => return Err(unsupported_variant("ManoeuvreIndicator", &other)),
        })
    }
}

// ---------- TurnDirection ----------

/// Direction of turn when a Type 1/2/3 report carries the "turning
/// right/left at more than 5° per 30 s, no turn indicator" status. Carried
/// by `RateOfTurn.NoIndicator(direction)`.
///
/// The int values (`RIGHT = 0`, `LEFT = 1`) are enum discriminants, not
/// wire codes: on the wire the statuses are the raw rate-of-turn bytes
/// `+127` and `−127`.
#[pyclass(
    name = "TurnDirection",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyTurnDirection {
    #[pyo3(name = "RIGHT")]
    Right = 0,
    #[pyo3(name = "LEFT")]
    Left = 1,
}

impl From<RustTurnDirection> for PyTurnDirection {
    fn from(v: RustTurnDirection) -> Self {
        match v {
            RustTurnDirection::Right => Self::Right,
            RustTurnDirection::Left => Self::Left,
        }
    }
}

// ---------- PositioningStatus ----------

/// Status of the positioning system when a report's timestamp field carries
/// a status instead of a second. Carried by
/// `Timestamp.PositioningStatus(status)`. The int values are the 6-bit
/// timestamp wire codes 61, 62 and 63.
#[pyclass(
    name = "PositioningStatus",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyPositioningStatus {
    #[pyo3(name = "MANUAL_INPUT")]
    ManualInput = 61,
    #[pyo3(name = "DEAD_RECKONING")]
    DeadReckoning = 62,
    #[pyo3(name = "INOPERATIVE")]
    Inoperative = 63,
}

impl From<RustPositioningStatus> for PyPositioningStatus {
    fn from(v: RustPositioningStatus) -> Self {
        match v {
            RustPositioningStatus::ManualInput => Self::ManualInput,
            RustPositioningStatus::DeadReckoning => Self::DeadReckoning,
            RustPositioningStatus::Inoperative => Self::Inoperative,
        }
    }
}

// ---------- AltitudeSensor ----------

/// Source of a SAR aircraft's reported altitude (Type 9, ITU-R M.1371-6
/// Table 57 bit 134). The int values are the wire codes: `GNSS = 0`,
/// `BAROMETRIC = 1`.
#[pyclass(
    name = "AltitudeSensor",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyAltitudeSensor {
    #[pyo3(name = "GNSS")]
    Gnss = 0,
    #[pyo3(name = "BAROMETRIC")]
    Barometric = 1,
}

impl From<RustAltitudeSensor> for PyAltitudeSensor {
    fn from(v: RustAltitudeSensor) -> Self {
        match v {
            RustAltitudeSensor::Gnss => Self::Gnss,
            RustAltitudeSensor::Barometric => Self::Barometric,
        }
    }
}

// ---------- TransmitPower ----------

/// Transmit power of a station: one bit of Types 1 to 3 and of Type 18,
/// which edition 6 of ITU-R M.1371 took from the spare bits. The int values
/// are the wire codes: `HIGH = 0`, `LOW = 1`. A station built to an earlier
/// edition sends 0 and reads as `HIGH`, whatever its power.
#[pyclass(
    name = "TransmitPower",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyTransmitPower {
    #[pyo3(name = "HIGH")]
    High = 0,
    #[pyo3(name = "LOW")]
    Low = 1,
}

impl From<RustTransmitPower> for PyTransmitPower {
    fn from(v: RustTransmitPower) -> Self {
        match v {
            RustTransmitPower::High => Self::High,
            RustTransmitPower::Low => Self::Low,
        }
    }
}

// ---------- VdesCapabilities ----------

/// Which parts of the VHF data exchange system (VDES, ITU-R M.2092) a
/// station declares it supports beyond AIS: the last two bits of Type 24
/// Part B, which edition 6 of ITU-R M.1371 took from the spare bits. The
/// int values are the wire codes 0 to 3, each adding one part to the code
/// before it. A station built to an earlier edition sends 0 and reads as
/// `AIS_ONLY`.
#[pyclass(
    name = "VdesCapabilities",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyVdesCapabilities {
    #[pyo3(name = "AIS_ONLY")]
    AisOnly = 0,
    #[pyo3(name = "ASM")]
    Asm = 1,
    #[pyo3(name = "ASM_VDE_TER")]
    AsmVdeTer = 2,
    #[pyo3(name = "ASM_VDE_TER_VDE_SAT")]
    AsmVdeTerVdeSat = 3,
}

impl From<RustVdesCapabilities> for PyVdesCapabilities {
    fn from(v: RustVdesCapabilities) -> Self {
        match v {
            RustVdesCapabilities::AisOnly => Self::AisOnly,
            RustVdesCapabilities::Asm => Self::Asm,
            RustVdesCapabilities::AsmVdeTer => Self::AsmVdeTer,
            RustVdesCapabilities::AsmVdeTerVdeSat => Self::AsmVdeTerVdeSat,
        }
    }
}

// ---------- AtonType ----------

/// Type of aid to navigation (Type 21, ITU-R M.1371-6 Table 72). The int
/// values are the 5-bit wire codes 0 to 31; codes 5 to 19 are fixed AtoN,
/// 20 to 31 floating AtoN, 0 to 4 neither.
#[pyclass(
    name = "AtonType",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyAtonType {
    #[pyo3(name = "NOT_SPECIFIED")]
    NotSpecified = 0,
    #[pyo3(name = "REFERENCE_POINT")]
    ReferencePoint = 1,
    #[pyo3(name = "RACON_OR_MATON")]
    RaconOrMaton = 2,
    #[pyo3(name = "FIXED_STRUCTURE")]
    FixedStructure = 3,
    #[pyo3(name = "EMERGENCY_WRECK_MARKING_BUOY")]
    EmergencyWreckMarkingBuoy = 4,
    #[pyo3(name = "LIGHT_WITHOUT_SECTORS")]
    LightWithoutSectors = 5,
    #[pyo3(name = "LIGHT_WITH_SECTORS")]
    LightWithSectors = 6,
    #[pyo3(name = "LEADING_LIGHT_FRONT")]
    LeadingLightFront = 7,
    #[pyo3(name = "LEADING_LIGHT_REAR")]
    LeadingLightRear = 8,
    #[pyo3(name = "BEACON_CARDINAL_NORTH")]
    BeaconCardinalNorth = 9,
    #[pyo3(name = "BEACON_CARDINAL_EAST")]
    BeaconCardinalEast = 10,
    #[pyo3(name = "BEACON_CARDINAL_SOUTH")]
    BeaconCardinalSouth = 11,
    #[pyo3(name = "BEACON_CARDINAL_WEST")]
    BeaconCardinalWest = 12,
    #[pyo3(name = "BEACON_PORT_HAND")]
    BeaconPortHand = 13,
    #[pyo3(name = "BEACON_STARBOARD_HAND")]
    BeaconStarboardHand = 14,
    #[pyo3(name = "BEACON_PREFERRED_CHANNEL_PORT_HAND")]
    BeaconPreferredChannelPortHand = 15,
    #[pyo3(name = "BEACON_PREFERRED_CHANNEL_STARBOARD_HAND")]
    BeaconPreferredChannelStarboardHand = 16,
    #[pyo3(name = "BEACON_ISOLATED_DANGER")]
    BeaconIsolatedDanger = 17,
    #[pyo3(name = "BEACON_SAFE_WATER")]
    BeaconSafeWater = 18,
    #[pyo3(name = "BEACON_SPECIAL_MARK")]
    BeaconSpecialMark = 19,
    #[pyo3(name = "CARDINAL_MARK_NORTH")]
    CardinalMarkNorth = 20,
    #[pyo3(name = "CARDINAL_MARK_EAST")]
    CardinalMarkEast = 21,
    #[pyo3(name = "CARDINAL_MARK_SOUTH")]
    CardinalMarkSouth = 22,
    #[pyo3(name = "CARDINAL_MARK_WEST")]
    CardinalMarkWest = 23,
    #[pyo3(name = "PORT_HAND_MARK")]
    PortHandMark = 24,
    #[pyo3(name = "STARBOARD_HAND_MARK")]
    StarboardHandMark = 25,
    #[pyo3(name = "PREFERRED_CHANNEL_PORT_HAND")]
    PreferredChannelPortHand = 26,
    #[pyo3(name = "PREFERRED_CHANNEL_STARBOARD_HAND")]
    PreferredChannelStarboardHand = 27,
    #[pyo3(name = "ISOLATED_DANGER")]
    IsolatedDanger = 28,
    #[pyo3(name = "SAFE_WATER")]
    SafeWater = 29,
    #[pyo3(name = "SPECIAL_MARK")]
    SpecialMark = 30,
    #[pyo3(name = "LIGHT_VESSEL")]
    LightVessel = 31,
}

impl TryFrom<RustAtonType> for PyAtonType {
    type Error = PyErr;

    fn try_from(v: RustAtonType) -> PyResult<Self> {
        Ok(match v {
            RustAtonType::NotSpecified => Self::NotSpecified,
            RustAtonType::ReferencePoint => Self::ReferencePoint,
            RustAtonType::RaconOrMaton => Self::RaconOrMaton,
            RustAtonType::FixedStructure => Self::FixedStructure,
            RustAtonType::EmergencyWreckMarkingBuoy => Self::EmergencyWreckMarkingBuoy,
            RustAtonType::LightWithoutSectors => Self::LightWithoutSectors,
            RustAtonType::LightWithSectors => Self::LightWithSectors,
            RustAtonType::LeadingLightFront => Self::LeadingLightFront,
            RustAtonType::LeadingLightRear => Self::LeadingLightRear,
            RustAtonType::BeaconCardinalNorth => Self::BeaconCardinalNorth,
            RustAtonType::BeaconCardinalEast => Self::BeaconCardinalEast,
            RustAtonType::BeaconCardinalSouth => Self::BeaconCardinalSouth,
            RustAtonType::BeaconCardinalWest => Self::BeaconCardinalWest,
            RustAtonType::BeaconPortHand => Self::BeaconPortHand,
            RustAtonType::BeaconStarboardHand => Self::BeaconStarboardHand,
            RustAtonType::BeaconPreferredChannelPortHand => Self::BeaconPreferredChannelPortHand,
            RustAtonType::BeaconPreferredChannelStarboardHand => {
                Self::BeaconPreferredChannelStarboardHand
            }
            RustAtonType::BeaconIsolatedDanger => Self::BeaconIsolatedDanger,
            RustAtonType::BeaconSafeWater => Self::BeaconSafeWater,
            RustAtonType::BeaconSpecialMark => Self::BeaconSpecialMark,
            RustAtonType::CardinalMarkNorth => Self::CardinalMarkNorth,
            RustAtonType::CardinalMarkEast => Self::CardinalMarkEast,
            RustAtonType::CardinalMarkSouth => Self::CardinalMarkSouth,
            RustAtonType::CardinalMarkWest => Self::CardinalMarkWest,
            RustAtonType::PortHandMark => Self::PortHandMark,
            RustAtonType::StarboardHandMark => Self::StarboardHandMark,
            RustAtonType::PreferredChannelPortHand => Self::PreferredChannelPortHand,
            RustAtonType::PreferredChannelStarboardHand => Self::PreferredChannelStarboardHand,
            RustAtonType::IsolatedDanger => Self::IsolatedDanger,
            RustAtonType::SafeWater => Self::SafeWater,
            RustAtonType::SpecialMark => Self::SpecialMark,
            RustAtonType::LightVessel => Self::LightVessel,
            other => return Err(unsupported_variant("AtonType", &other)),
        })
    }
}

// ---------- EpfdType ----------

/// Electronic Position-Fixing Device type. The int values are the 4-bit
/// wire codes 1 to 9 and 12 to 15, read against edition 6 of ITU-R M.1371
/// for every station.
///
/// Code 0 decodes to `FieldState.NotAvailable()` and the reserved codes
/// 10 and 11 to `FieldState.Invalid(code)` on the message, so neither
/// is a member here.
#[pyclass(
    name = "EpfdType",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyEpfdType {
    #[pyo3(name = "GPS")]
    Gps = 1,
    #[pyo3(name = "GLONASS")]
    Glonass = 2,
    #[pyo3(name = "COMBINED_GNSS")]
    CombinedGnss = 3,
    #[pyo3(name = "LORAN")]
    Loran = 4,
    #[pyo3(name = "CHAYKA")]
    Chayka = 5,
    #[pyo3(name = "INTEGRATED_NAVIGATION")]
    IntegratedNavigation = 6,
    #[pyo3(name = "SURVEYED")]
    Surveyed = 7,
    #[pyo3(name = "GALILEO")]
    Galileo = 8,
    #[pyo3(name = "BDS")]
    Bds = 9,
    #[pyo3(name = "INTEGRATED_PNT")]
    IntegratedPnt = 12,
    #[pyo3(name = "INERTIAL_NAVIGATION")]
    InertialNavigation = 13,
    #[pyo3(name = "TERRESTRIAL_RADIO_NAVIGATION")]
    TerrestrialRadioNavigation = 14,
    #[pyo3(name = "INTERNAL_GNSS")]
    InternalGnss = 15,
}

impl TryFrom<RustEpfdType> for PyEpfdType {
    type Error = PyErr;

    fn try_from(v: RustEpfdType) -> PyResult<Self> {
        Ok(match v {
            RustEpfdType::Gps => Self::Gps,
            RustEpfdType::Glonass => Self::Glonass,
            RustEpfdType::CombinedGnss => Self::CombinedGnss,
            RustEpfdType::Loran => Self::Loran,
            RustEpfdType::Chayka => Self::Chayka,
            RustEpfdType::IntegratedNavigation => Self::IntegratedNavigation,
            RustEpfdType::Surveyed => Self::Surveyed,
            RustEpfdType::Galileo => Self::Galileo,
            RustEpfdType::Bds => Self::Bds,
            RustEpfdType::IntegratedPnt => Self::IntegratedPnt,
            RustEpfdType::InertialNavigation => Self::InertialNavigation,
            RustEpfdType::TerrestrialRadioNavigation => Self::TerrestrialRadioNavigation,
            RustEpfdType::InternalGnss => Self::InternalGnss,
            other => return Err(unsupported_variant("EpfdType", &other)),
        })
    }
}

// ---------- AisVersion ----------

/// AIS version indicator: the edition of ITU-R M.1371 a station declares it
/// complies with, per Table 50 of ITU-R M.1371-6. The int values are the
/// 2-bit wire codes, and `ITU1371V6` is edition 6 or later. A plain field:
/// every code is defined.
#[pyclass(
    name = "AisVersion",
    frozen,
    eq,
    eq_int,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyAisVersion {
    #[pyo3(name = "ITU1371V1")]
    Itu1371v1 = 0,
    #[pyo3(name = "ITU1371V3")]
    Itu1371v3 = 1,
    #[pyo3(name = "ITU1371V5")]
    Itu1371v5 = 2,
    #[pyo3(name = "ITU1371V6")]
    Itu1371v6 = 3,
}

impl TryFrom<RustAisVersion> for PyAisVersion {
    type Error = PyErr;

    fn try_from(v: RustAisVersion) -> PyResult<Self> {
        Ok(match v {
            RustAisVersion::Itu1371v1 => Self::Itu1371v1,
            RustAisVersion::Itu1371v3 => Self::Itu1371v3,
            RustAisVersion::Itu1371v5 => Self::Itu1371v5,
            RustAisVersion::Itu1371v6 => Self::Itu1371v6,
            other => return Err(unsupported_variant("AisVersion", &other)),
        })
    }
}

// ---------- ShipCategory ----------

/// Ship category of a ship type: what the ship is, or what it is engaged
/// in, per ITU-R M.1371-6 Table 51. The int value is the lowest Table 51
/// code of the ship category, so `TANKER` is 80 for the codes 80 to 89,
/// `SPECIAL_PURPOSE` is 1 for the codes 1 to 9 and `LOCAL_VESSEL` is 56 for
/// the codes 56 and 57.
///
/// Read from `ShipType.category`.
#[pyclass(name = "ShipCategory", frozen, eq, eq_int, hash, module = "marlin.ais")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyShipCategory {
    #[pyo3(name = "SPECIAL_PURPOSE")]
    SpecialPurpose = 1,
    #[pyo3(name = "SUPPORT")]
    Support = 10,
    #[pyo3(name = "WING_IN_GROUND")]
    WingInGround = 20,
    #[pyo3(name = "FISHING")]
    Fishing = 30,
    #[pyo3(name = "TOWING")]
    Towing = 31,
    #[pyo3(name = "TOWING_LARGE")]
    TowingLarge = 32,
    #[pyo3(name = "DREDGING")]
    Dredging = 33,
    #[pyo3(name = "DIVING")]
    Diving = 34,
    #[pyo3(name = "MILITARY")]
    Military = 35,
    #[pyo3(name = "SAILING")]
    Sailing = 36,
    #[pyo3(name = "PLEASURE_CRAFT")]
    PleasureCraft = 37,
    #[pyo3(name = "TRAWLER")]
    Trawler = 38,
    #[pyo3(name = "PATROL_VESSEL")]
    PatrolVessel = 39,
    #[pyo3(name = "HIGH_SPEED_CRAFT")]
    HighSpeedCraft = 40,
    #[pyo3(name = "PILOT_VESSEL")]
    PilotVessel = 50,
    #[pyo3(name = "SEARCH_AND_RESCUE")]
    SearchAndRescue = 51,
    #[pyo3(name = "TUG")]
    Tug = 52,
    #[pyo3(name = "PORT_TENDER")]
    PortTender = 53,
    #[pyo3(name = "ANTI_POLLUTION")]
    AntiPollution = 54,
    #[pyo3(name = "LAW_ENFORCEMENT")]
    LawEnforcement = 55,
    #[pyo3(name = "LOCAL_VESSEL")]
    LocalVessel = 56,
    #[pyo3(name = "MEDICAL_TRANSPORT")]
    MedicalTransport = 58,
    #[pyo3(name = "NON_COMBATANT")]
    NonCombatant = 59,
    #[pyo3(name = "PASSENGER")]
    Passenger = 60,
    #[pyo3(name = "CARGO")]
    Cargo = 70,
    #[pyo3(name = "TANKER")]
    Tanker = 80,
    #[pyo3(name = "OTHER")]
    Other = 90,
}

impl TryFrom<RustShipCategory> for PyShipCategory {
    type Error = PyErr;

    fn try_from(v: RustShipCategory) -> PyResult<Self> {
        Ok(match v {
            RustShipCategory::SpecialPurpose => Self::SpecialPurpose,
            RustShipCategory::Support => Self::Support,
            RustShipCategory::WingInGround => Self::WingInGround,
            RustShipCategory::Fishing => Self::Fishing,
            RustShipCategory::Towing => Self::Towing,
            RustShipCategory::TowingLarge => Self::TowingLarge,
            RustShipCategory::Dredging => Self::Dredging,
            RustShipCategory::Diving => Self::Diving,
            RustShipCategory::Military => Self::Military,
            RustShipCategory::Sailing => Self::Sailing,
            RustShipCategory::PleasureCraft => Self::PleasureCraft,
            RustShipCategory::Trawler => Self::Trawler,
            RustShipCategory::PatrolVessel => Self::PatrolVessel,
            RustShipCategory::HighSpeedCraft => Self::HighSpeedCraft,
            RustShipCategory::PilotVessel => Self::PilotVessel,
            RustShipCategory::SearchAndRescue => Self::SearchAndRescue,
            RustShipCategory::Tug => Self::Tug,
            RustShipCategory::PortTender => Self::PortTender,
            RustShipCategory::AntiPollution => Self::AntiPollution,
            RustShipCategory::LawEnforcement => Self::LawEnforcement,
            RustShipCategory::LocalVessel => Self::LocalVessel,
            RustShipCategory::MedicalTransport => Self::MedicalTransport,
            RustShipCategory::NonCombatant => Self::NonCombatant,
            RustShipCategory::Passenger => Self::Passenger,
            RustShipCategory::Cargo => Self::Cargo,
            RustShipCategory::Tanker => Self::Tanker,
            RustShipCategory::Other => Self::Other,
            other => return Err(unsupported_variant("ShipCategory", &other)),
        })
    }
}

// ---------- HazardCategory ----------

/// IMO hazard or pollutant category of what a ship carries. The int value
/// is the second digit of the ITU-R M.1371-6 Table 51 code, 1 to 4.
///
/// Read from `ShipType.hazard`, which is `None` when the ship type
/// states no hazard category.
#[pyclass(
    name = "HazardCategory",
    frozen,
    eq,
    eq_int,
    hash,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyHazardCategory {
    X = 1,
    Y = 2,
    Z = 3,
    #[pyo3(name = "OS")]
    Os = 4,
}

impl TryFrom<RustHazardCategory> for PyHazardCategory {
    type Error = PyErr;

    fn try_from(v: RustHazardCategory) -> PyResult<Self> {
        Ok(match v {
            RustHazardCategory::X => Self::X,
            RustHazardCategory::Y => Self::Y,
            RustHazardCategory::Z => Self::Z,
            RustHazardCategory::Os => Self::Os,
            other => return Err(unsupported_variant("HazardCategory", &other)),
        })
    }
}

// ---------- ShipSubtype ----------

/// Ship subtype of a ship type: what the ship is within its ship category,
/// such as an ice breaker among special purpose ships or a container ship
/// among cargo ships. The int value is the ITU-R M.1371-6 Table 51 code
/// that names the ship subtype.
///
/// Read from `ShipType.subtype`, which is `None` when the ship type
/// states no ship subtype.
#[pyclass(name = "ShipSubtype", frozen, eq, eq_int, hash, module = "marlin.ais")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyShipSubtype {
    #[pyo3(name = "RESEARCH_VESSEL")]
    ResearchVessel = 1,
    #[pyo3(name = "TRAINING_VESSEL")]
    TrainingVessel = 2,
    #[pyo3(name = "GOVERNMENT_SHIP")]
    GovernmentShip = 3,
    #[pyo3(name = "ICE_BREAKER")]
    IceBreaker = 4,
    #[pyo3(name = "BUOY_TENDER")]
    BuoyTender = 5,
    #[pyo3(name = "CABLE_LAYER")]
    CableLayer = 6,
    #[pyo3(name = "PIPE_LAYER")]
    PipeLayer = 7,
    #[pyo3(name = "FPSO")]
    Fpso = 11,
    #[pyo3(name = "FISH_FACTORY_SHIP")]
    FishFactoryShip = 12,
    #[pyo3(name = "FISH_FARM_SUPPORT_VESSEL")]
    FishFarmSupportVessel = 13,
    #[pyo3(name = "OFFSHORE_SUPPORT_VESSEL")]
    OffshoreSupportVessel = 14,
    #[pyo3(name = "CONSTRUCTION_VESSEL")]
    ConstructionVessel = 17,
    #[pyo3(name = "CREW_BOAT")]
    CrewBoat = 18,
    #[pyo3(name = "HIGH_SPEED_PASSENGER_CRAFT")]
    HighSpeedPassengerCraft = 45,
    #[pyo3(name = "HIGH_SPEED_RO_RO_SHIP")]
    HighSpeedRoRoShip = 46,
    #[pyo3(name = "CRUISE_SHIP")]
    CruiseShip = 65,
    #[pyo3(name = "FERRY")]
    Ferry = 66,
    #[pyo3(name = "EXCURSION_SHIP")]
    ExcursionShip = 67,
    #[pyo3(name = "BULK_CARRIER")]
    BulkCarrier = 75,
    #[pyo3(name = "CONTAINER_SHIP")]
    ContainerShip = 76,
    #[pyo3(name = "RO_RO_CARRIER")]
    RoRoCarrier = 77,
    #[pyo3(name = "LANDING_CRAFT")]
    LandingCraft = 78,
    #[pyo3(name = "NON_HAZARDOUS_CARRIER")]
    NonHazardousCarrier = 85,
    #[pyo3(name = "TUG_AND_TANK_BARGE")]
    TugAndTankBarge = 86,
}

impl TryFrom<RustShipSubtype> for PyShipSubtype {
    type Error = PyErr;

    fn try_from(v: RustShipSubtype) -> PyResult<Self> {
        Ok(match v {
            RustShipSubtype::ResearchVessel => Self::ResearchVessel,
            RustShipSubtype::TrainingVessel => Self::TrainingVessel,
            RustShipSubtype::GovernmentShip => Self::GovernmentShip,
            RustShipSubtype::IceBreaker => Self::IceBreaker,
            RustShipSubtype::BuoyTender => Self::BuoyTender,
            RustShipSubtype::CableLayer => Self::CableLayer,
            RustShipSubtype::PipeLayer => Self::PipeLayer,
            RustShipSubtype::Fpso => Self::Fpso,
            RustShipSubtype::FishFactoryShip => Self::FishFactoryShip,
            RustShipSubtype::FishFarmSupportVessel => Self::FishFarmSupportVessel,
            RustShipSubtype::OffshoreSupportVessel => Self::OffshoreSupportVessel,
            RustShipSubtype::ConstructionVessel => Self::ConstructionVessel,
            RustShipSubtype::CrewBoat => Self::CrewBoat,
            RustShipSubtype::HighSpeedPassengerCraft => Self::HighSpeedPassengerCraft,
            RustShipSubtype::HighSpeedRoRoShip => Self::HighSpeedRoRoShip,
            RustShipSubtype::CruiseShip => Self::CruiseShip,
            RustShipSubtype::Ferry => Self::Ferry,
            RustShipSubtype::ExcursionShip => Self::ExcursionShip,
            RustShipSubtype::BulkCarrier => Self::BulkCarrier,
            RustShipSubtype::ContainerShip => Self::ContainerShip,
            RustShipSubtype::RoRoCarrier => Self::RoRoCarrier,
            RustShipSubtype::LandingCraft => Self::LandingCraft,
            RustShipSubtype::NonHazardousCarrier => Self::NonHazardousCarrier,
            RustShipSubtype::TugAndTankBarge => Self::TugAndTankBarge,
            other => return Err(unsupported_variant("ShipSubtype", &other)),
        })
    }
}

// ---------- ShipType ----------

/// Ship type of a Type 5, 19 or 24 Part B report: an ITU-R M.1371-6 Table
/// 51 code, 1 to 99.
///
/// `ShipType(code)` raises `ValueError` for any other code: on a message
/// the code 0 is `FieldState.NotAvailable()` and the codes 100 to 255 are
/// `FieldState.Invalid(code)`. `category` is the `ShipCategory`.
/// `hazard` is the `HazardCategory` and `subtype` the `ShipSubtype`,
/// each `None` when the code states none; no code states both. A code
/// the table reserves keeps the ship category of its group:
/// `ShipType(87)` is a tanker with `hazard` and `subtype` `None`.
/// `int(ship_type)` is the code.
#[pyclass(
    name = "ShipType",
    frozen,
    eq,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PyShipType(RustShipType);

// A `#[pymethods]` receiver is `&self`; pyo3 has no by-value form.
#[allow(clippy::trivially_copy_pass_by_ref)]
#[pymethods]
impl PyShipType {
    // Takes any int, so that one outside the field's eight bits is the
    // same `ValueError` as a code inside them that is outside the table.
    #[new]
    fn new(code: &Bound<'_, PyInt>) -> PyResult<Self> {
        code.extract::<u8>()
            .ok()
            .and_then(RustShipType::from_code)
            .map(Self)
            .ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err(format!(
                    "{code} is not a ship type: ITU-R M.1371-6 Table 51 has the codes 1 to 99"
                ))
            })
    }

    #[getter]
    fn code(&self) -> u8 {
        self.0.code()
    }

    #[getter]
    fn category(&self) -> PyResult<PyShipCategory> {
        self.0.category().try_into()
    }

    #[getter]
    fn hazard(&self) -> PyResult<Option<PyHazardCategory>> {
        self.0.hazard().map(TryInto::try_into).transpose()
    }

    #[getter]
    fn subtype(&self) -> PyResult<Option<PyShipSubtype>> {
        self.0.subtype().map(TryInto::try_into).transpose()
    }

    fn __int__(&self) -> u8 {
        self.0.code()
    }

    fn __repr__(&self) -> String {
        format!("ShipType({})", self.0.code())
    }
}

// ---------- Dimensions ----------

/// Extent of a station from its position-reference point, in metres. Each
/// of the four properties is a `marlin.field.FieldState[int]`: the wire
/// code `0` is `FieldState.NotAvailable()` and the field maximum (511 m to
/// bow or stern, 63 m to port or starboard) is the over-range bound
/// `FieldState.AtLeast(511)` / `FieldState.AtLeast(63)`.
///
/// The constructor accepts `FieldState[int] | int | None` per argument,
/// coerces a bare value to `FieldState.Value` and `None` to
/// `FieldState.NotAvailable()`, and defaults every argument to
/// `FieldState.NotAvailable()`.
// All four fields are `to_*` distances — the shared prefix is the wire
// shape (distance from reference point to bow/stern/port/starboard) and
// must not be stripped.
#[allow(clippy::struct_field_names)]
#[pyclass(
    name = "Dimensions",
    frozen,
    eq,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyDimensions {
    to_bow_m: FieldState<u16>,
    to_stern_m: FieldState<u16>,
    to_port_m: FieldState<u8>,
    to_starboard_m: FieldState<u8>,
}

#[pymethods]
impl PyDimensions {
    #[new]
    #[pyo3(signature = (to_bow_m = None, to_stern_m = None, to_port_m = None, to_starboard_m = None))]
    fn new(
        to_bow_m: Option<&Bound<'_, PyAny>>,
        to_stern_m: Option<&Bound<'_, PyAny>>,
        to_port_m: Option<&Bound<'_, PyAny>>,
        to_starboard_m: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            to_bow_m: field_arg(to_bow_m)?,
            to_stern_m: field_arg(to_stern_m)?,
            to_port_m: field_arg(to_port_m)?,
            to_starboard_m: field_arg(to_starboard_m)?,
        })
    }

    #[getter]
    fn to_bow_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.to_bow_m)
    }
    #[getter]
    fn to_stern_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.to_stern_m)
    }
    #[getter]
    fn to_port_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.to_port_m)
    }
    #[getter]
    fn to_starboard_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.to_starboard_m)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(
            slf,
            &["to_bow_m", "to_stern_m", "to_port_m", "to_starboard_m"],
        )
    }
}

impl PyDimensions {
    /// Every field not available: the Python default for a message built
    /// without dimensions.
    fn all_not_available() -> Self {
        Self {
            to_bow_m: FieldState::NotAvailable,
            to_stern_m: FieldState::NotAvailable,
            to_port_m: FieldState::NotAvailable,
            to_starboard_m: FieldState::NotAvailable,
        }
    }
}

impl From<RustDimensions> for PyDimensions {
    fn from(d: RustDimensions) -> Self {
        Self {
            to_bow_m: d.to_bow_m,
            to_stern_m: d.to_stern_m,
            to_port_m: d.to_port_m,
            to_starboard_m: d.to_starboard_m,
        }
    }
}

// ---------- Eta ----------

/// Estimated time of arrival of a Type 5 report. Each of the four
/// properties is a `marlin.field.FieldState[int]` with its own
/// not-available code (month `0`, day `0`, hour `24`, minute `60`); a code
/// the standard leaves undefined (month `13` to `15`, hour `25` to `31`,
/// minute `61` to `63`) is `FieldState.Invalid(code)`.
///
/// The constructor accepts `FieldState[int] | int | None` per argument,
/// coerces a bare value to `FieldState.Value` and `None` to
/// `FieldState.NotAvailable()`, and defaults every argument to
/// `FieldState.NotAvailable()`.
#[pyclass(name = "Eta", frozen, eq, hash, from_py_object, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyEta {
    month: FieldState<u8>,
    day: FieldState<u8>,
    hour: FieldState<u8>,
    minute: FieldState<u8>,
}

#[pymethods]
impl PyEta {
    #[new]
    #[pyo3(signature = (month = None, day = None, hour = None, minute = None))]
    fn new(
        month: Option<&Bound<'_, PyAny>>,
        day: Option<&Bound<'_, PyAny>>,
        hour: Option<&Bound<'_, PyAny>>,
        minute: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            month: field_arg(month)?,
            day: field_arg(day)?,
            hour: field_arg(hour)?,
            minute: field_arg(minute)?,
        })
    }

    #[getter]
    fn month(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.month)
    }
    #[getter]
    fn day(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.day)
    }
    #[getter]
    fn hour(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.hour)
    }
    #[getter]
    fn minute(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.minute)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, &["month", "day", "hour", "minute"])
    }
}

impl PyEta {
    /// Every field not available: the Python default for a message built
    /// without an ETA.
    fn all_not_available() -> Self {
        Self {
            month: FieldState::NotAvailable,
            day: FieldState::NotAvailable,
            hour: FieldState::NotAvailable,
            minute: FieldState::NotAvailable,
        }
    }
}

impl From<RustEta> for PyEta {
    fn from(e: RustEta) -> Self {
        Self {
            month: e.month,
            day: e.day,
            hour: e.hour,
            minute: e.minute,
        }
    }
}

// ---------- ManufacturerId ----------

/// Manufacturer ID of a Type 24 Part B: the 42-bit identification field as
/// edition 4 of ITU-R M.1371 and later define it. `mnemonic_code` is a
/// `marlin.field.FieldState[str]` of up to three characters, not available
/// on all-padding. `unit_model_code` (1 to 15) and `unit_serial_number` are
/// `FieldState[int]`, each not available on `0`.
///
/// `StaticDataB24B.vendor_id` reads the same bits as the seven
/// characters of text that a station of edition 2 or 3 sends. From such
/// a station the model code and the serial number here are the bits of
/// its last four characters, and nothing in the message says which
/// reading the station meant.
///
/// The constructor accepts `FieldState[T] | T | None` per argument,
/// coerces a bare value to `FieldState.Value` and `None` to
/// `FieldState.NotAvailable()`, and defaults every argument to
/// `FieldState.NotAvailable()`.
#[pyclass(
    name = "ManufacturerId",
    frozen,
    eq,
    hash,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyManufacturerId {
    mnemonic_code: FieldState<String>,
    unit_model_code: FieldState<u8>,
    unit_serial_number: FieldState<u32>,
}

#[pymethods]
impl PyManufacturerId {
    #[new]
    #[pyo3(signature = (mnemonic_code = None, unit_model_code = None, unit_serial_number = None))]
    fn new(
        mnemonic_code: Option<&Bound<'_, PyAny>>,
        unit_model_code: Option<&Bound<'_, PyAny>>,
        unit_serial_number: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            mnemonic_code: field_arg(mnemonic_code)?,
            unit_model_code: field_arg(unit_model_code)?,
            unit_serial_number: field_arg(unit_serial_number)?,
        })
    }

    #[getter]
    fn mnemonic_code(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.mnemonic_code.clone())
    }
    #[getter]
    fn unit_model_code(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.unit_model_code)
    }
    #[getter]
    fn unit_serial_number(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.unit_serial_number)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(
            slf,
            &["mnemonic_code", "unit_model_code", "unit_serial_number"],
        )
    }
}

impl PyManufacturerId {
    /// Every field not available: the Python default for a Part B built
    /// without a manufacturer ID.
    fn all_not_available() -> Self {
        Self {
            mnemonic_code: FieldState::NotAvailable,
            unit_model_code: FieldState::NotAvailable,
            unit_serial_number: FieldState::NotAvailable,
        }
    }
}

impl From<RustManufacturerId> for PyManufacturerId {
    fn from(m: RustManufacturerId) -> Self {
        Self {
            mnemonic_code: m.mnemonic_code,
            unit_model_code: m.unit_model_code,
            unit_serial_number: m.unit_serial_number,
        }
    }
}

// ---------- RateOfTurn ----------

/// Rate of turn of a Class A position report, carried as
/// `PositionReportA.rate_of_turn: FieldState[RateOfTurn]`.
///
/// Not instantiable. One of two variant classes:
/// `RateOfTurn.DegPerMin(deg_per_min)`, a measured rate in degrees per
/// minute, starboard positive; or `RateOfTurn.NoIndicator(direction)`,
/// the raw ±127 status "turning right/left at more than 5° per 30 s, no
/// turn indicator", a value of this field and not a field state.
/// Construct a variant class, and read one with `isinstance` or `match`
/// on the variant class.
#[pyclass(name = "RateOfTurn", frozen, eq, from_py_object, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub enum PyRateOfTurn {
    /// Variant class `DegPerMin`; its docstring is in `VARIANTS`.
    #[pyo3(name = "DegPerMin")]
    DegPerMin {
        /// The rate, starboard positive.
        deg_per_min: f64,
    },
    /// Variant class `NoIndicator`; its docstring is in `VARIANTS`.
    #[pyo3(name = "NoIndicator")]
    NoIndicator {
        /// Which way the vessel is turning.
        direction: PyTurnDirection,
    },
}

#[pymethods]
impl PyRateOfTurn {
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let payload = match self {
            Self::DegPerMin { deg_per_min } => deg_per_min.into_py_any(py)?,
            Self::NoIndicator { direction } => direction.into_py_any(py)?,
        };
        PyTuple::new(py, [self.variant_name().into_py_any(py)?, payload])?.hash()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let payload = match self {
            Self::DegPerMin { deg_per_min } => {
                deg_per_min.into_bound_py_any(py)?.repr()?.to_string()
            }
            Self::NoIndicator { direction } => direction.into_bound_py_any(py)?.repr()?.to_string(),
        };
        Ok(format!("RateOfTurn.{}({payload})", self.variant_name()))
    }
}

impl PyRateOfTurn {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 2] = [
        (
            "DegPerMin",
            "A measured rate in degrees per minute, starboard positive.",
        ),
        (
            "NoIndicator",
            "Wire codes ±127: turning at more than 5° per 30 s, no turn\n\
             indicator; only the direction is known. A value of the field, not\n\
             a field state.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::DegPerMin { .. } => "DegPerMin",
            Self::NoIndicator { .. } => "NoIndicator",
        }
    }
}

impl From<RustRateOfTurn> for PyRateOfTurn {
    fn from(v: RustRateOfTurn) -> Self {
        match v {
            RustRateOfTurn::DegPerMin(deg_per_min) => Self::DegPerMin { deg_per_min },
            RustRateOfTurn::NoIndicator(direction) => Self::NoIndicator {
                direction: direction.into(),
            },
        }
    }
}

// ---------- Timestamp ----------

/// The timestamp field of a position report, carried as
/// `timestamp: FieldState[Timestamp]` on Types 1/2/3, 9, 18, 19 and 21.
///
/// Not instantiable. One of two variant classes:
/// `Timestamp.Second(second)`, the UTC second of the position fix (0 to
/// 59); or `Timestamp.PositioningStatus(status)`, the wire codes 61 to 63
/// that report the positioning system's status instead of a second, a
/// value of this field and not a field state. The code 60 is
/// `FieldState.NotAvailable()` on the message. Construct a variant class,
/// and read one with `isinstance` or `match` on the variant class.
#[pyclass(name = "Timestamp", frozen, eq, from_py_object, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub enum PyTimestamp {
    /// Variant class `Second`; its docstring is in `VARIANTS`.
    #[pyo3(name = "Second")]
    Second {
        /// The second, 0 to 59.
        second: u8,
    },
    /// Variant class `PositioningStatus`; its docstring is in `VARIANTS`.
    #[pyo3(name = "PositioningStatus")]
    PositioningStatus {
        /// The status.
        status: PyPositioningStatus,
    },
}

#[pymethods]
impl PyTimestamp {
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let payload = match self {
            Self::Second { second } => second.into_py_any(py)?,
            Self::PositioningStatus { status } => status.into_py_any(py)?,
        };
        PyTuple::new(py, [self.variant_name().into_py_any(py)?, payload])?.hash()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let payload = match self {
            Self::Second { second } => second.to_string(),
            Self::PositioningStatus { status } => status.into_bound_py_any(py)?.repr()?.to_string(),
        };
        Ok(format!("Timestamp.{}({payload})", self.variant_name()))
    }
}

impl PyTimestamp {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 2] = [
        (
            "Second",
            "The UTC second within the minute of the position fix, 0 to 59.",
        ),
        (
            "PositioningStatus",
            "Wire codes 61 to 63: the positioning system reports a status\n\
             instead of a second. A value of the field, not a field state.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::Second { .. } => "Second",
            Self::PositioningStatus { .. } => "PositioningStatus",
        }
    }
}

impl From<RustTimestamp> for PyTimestamp {
    fn from(v: RustTimestamp) -> Self {
        match v {
            RustTimestamp::Second(second) => Self::Second { second },
            RustTimestamp::PositioningStatus(status) => Self::PositioningStatus {
                status: status.into(),
            },
        }
    }
}

// ---------- Type24BExtent ----------

/// What the 30-bit extent field of a Type 24 Part B holds, carried as
/// `StaticDataB24B.extent`.
///
/// Not instantiable. One of two variant classes, decided by the MMSI
/// prefix: `Type24BExtent.Dimensions(dimensions)` for every ordinary
/// MMSI, or `Type24BExtent.MothershipMmsi(mmsi)` for an auxiliary craft
/// (`98MIDxxxx`), whose 30 bits hold the mother ship's MMSI instead. A
/// plain field: the wire cannot leave it without a value. Construct a
/// variant class, and read one with `isinstance` or `match` on the
/// variant class.
#[pyclass(
    name = "Type24BExtent",
    frozen,
    eq,
    from_py_object,
    module = "marlin.ais"
)]
#[derive(Clone, Debug, PartialEq)]
pub enum PyType24BExtent {
    /// Variant class `Dimensions`; its docstring is in `VARIANTS`.
    #[pyo3(name = "Dimensions")]
    Dimensions {
        /// The extent.
        dimensions: PyDimensions,
    },
    /// Variant class `MothershipMmsi`; its docstring is in `VARIANTS`.
    #[pyo3(name = "MothershipMmsi")]
    MothershipMmsi {
        /// The mother ship's MMSI.
        mmsi: u32,
    },
}

#[pymethods]
impl PyType24BExtent {
    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let payload = match self {
            Self::Dimensions { dimensions } => dimensions.clone().into_py_any(py)?,
            Self::MothershipMmsi { mmsi } => mmsi.into_py_any(py)?,
        };
        PyTuple::new(py, [self.variant_name().into_py_any(py)?, payload])?.hash()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let payload = match self {
            Self::Dimensions { dimensions } => dimensions
                .clone()
                .into_bound_py_any(py)?
                .repr()?
                .to_string(),
            Self::MothershipMmsi { mmsi } => mmsi.to_string(),
        };
        Ok(format!("Type24BExtent.{}({payload})", self.variant_name()))
    }
}

impl PyType24BExtent {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 2] = [
        (
            "Dimensions",
            "Dimensions A/B/C/D, for every MMSI that is not an auxiliary\n\
             craft.",
        ),
        (
            "MothershipMmsi",
            "MMSI of the mother ship, for an auxiliary-craft MMSI.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::Dimensions { .. } => "Dimensions",
            Self::MothershipMmsi { .. } => "MothershipMmsi",
        }
    }
}

impl From<RustType24BExtent> for PyType24BExtent {
    fn from(v: RustType24BExtent) -> Self {
        match v {
            RustType24BExtent::Dimensions(dimensions) => Self::Dimensions {
                dimensions: dimensions.into(),
            },
            RustType24BExtent::MothershipMmsi(mmsi) => Self::MothershipMmsi { mmsi },
        }
    }
}

// ---------- Decode options: ShortPayload, LongPayload, AisDecodeOptions ----------

/// What the decoder does with a payload shorter than its type's floor
/// (binding class for `ShortPayload`).
///
/// One of two variant classes: `ShortPayload.Reject()`, the default, fails
/// the message with `AisError`; `ShortPayload.Pad(max_bits)` appends zero
/// bits up to the floor when at most `max_bits` bits are missing, and
/// reports `AisCorrection.PaddedShort` on the message. A payload too short
/// to hold the message type, repeat indicator and MMSI is never padded.
#[pyclass(name = "ShortPayload", from_py_object, frozen, module = "marlin.ais")]
#[derive(Clone, Debug)]
pub enum PyShortPayload {
    /// Fail the message.
    #[pyo3(name = "Reject")]
    Reject {},
    /// Append at most `max_bits` zero bits and decode.
    #[pyo3(name = "Pad")]
    Pad {
        /// The most bits the decoder may append.
        max_bits: usize,
    },
}

#[pymethods]
impl PyShortPayload {
    fn __eq__(&self, other: &Self) -> bool {
        RustShortPayload::from(self) == RustShortPayload::from(other)
    }

    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let payload = match self {
            Self::Reject {} => py.None(),
            Self::Pad { max_bits } => max_bits.into_py_any(py)?,
        };
        PyTuple::new(py, [self.variant_name().into_py_any(py)?, payload])?.hash()
    }

    fn __repr__(&self) -> String {
        match self {
            Self::Reject {} => "ShortPayload.Reject()".to_owned(),
            Self::Pad { max_bits } => format!("ShortPayload.Pad({max_bits})"),
        }
    }
}

impl PyShortPayload {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 2] = [
        ("Reject", "Fail the message with `AisError`. The default."),
        (
            "Pad",
            "Append zero bits up to the floor when at most `max_bits` bits are\n\
             missing, and report `AisCorrection.PaddedShort`. A payload too short\n\
             to hold the message type, repeat indicator and MMSI fails.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::Reject {} => "Reject",
            Self::Pad { .. } => "Pad",
        }
    }

    fn from_rust(v: RustShortPayload) -> PyResult<Self> {
        match v {
            RustShortPayload::Reject => Ok(Self::Reject {}),
            RustShortPayload::Pad { max_bits } => Ok(Self::Pad { max_bits }),
            other => Err(unsupported_variant("ShortPayload", &other)),
        }
    }
}

impl From<&PyShortPayload> for RustShortPayload {
    fn from(v: &PyShortPayload) -> Self {
        match v {
            PyShortPayload::Reject {} => Self::Reject,
            PyShortPayload::Pad { max_bits } => Self::Pad {
                max_bits: *max_bits,
            },
        }
    }
}

/// What the decoder does with a payload longer than its type's ceiling
/// (binding class for `LongPayload`). `ACCEPT`, the default, decodes the
/// message, ignores the trailing bits and reports
/// `AisCorrection.IgnoredTrailing`; `REJECT` fails the message with
/// `AisError`.
#[pyclass(
    name = "LongPayload",
    from_py_object,
    frozen,
    eq,
    eq_int,
    hash,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PyLongPayload {
    #[pyo3(name = "ACCEPT")]
    Accept = 0,
    #[pyo3(name = "REJECT")]
    Reject = 1,
}

impl From<PyLongPayload> for RustLongPayload {
    fn from(v: PyLongPayload) -> Self {
        match v {
            PyLongPayload::Accept => Self::Accept,
            PyLongPayload::Reject => Self::Reject,
        }
    }
}

impl TryFrom<RustLongPayload> for PyLongPayload {
    type Error = PyErr;
    fn try_from(v: RustLongPayload) -> PyResult<Self> {
        match v {
            RustLongPayload::Accept => Ok(Self::Accept),
            RustLongPayload::Reject => Ok(Self::Reject),
            other => Err(unsupported_variant("LongPayload", &other)),
        }
    }
}

/// Frozen payload length policy of an `AisParser` (binding class for
/// `AisDecodeOptions`). `AisDecodeOptions()` is the default,
/// `ShortPayload.Reject()` and `LongPayload.ACCEPT`: a payload below its
/// type's floor fails, and one above its ceiling decodes with the trailing
/// bits ignored. Pass the policies as keywords, or chain
/// `.with_short_payload(...)` / `.with_long_payload(...)`.
#[pyclass(
    name = "AisDecodeOptions",
    from_py_object,
    frozen,
    eq,
    hash,
    module = "marlin.ais"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PyAisDecodeOptions {
    pub(crate) inner: RustAisDecodeOptions,
}

#[pymethods]
impl PyAisDecodeOptions {
    #[new]
    #[pyo3(signature = (*, short_payload = None, long_payload = None))]
    fn new(short_payload: Option<PyShortPayload>, long_payload: Option<PyLongPayload>) -> Self {
        let mut inner = RustAisDecodeOptions::default();
        if let Some(policy) = short_payload {
            inner = inner.with_short_payload((&policy).into());
        }
        if let Some(policy) = long_payload {
            inner = inner.with_long_payload(policy.into());
        }
        Self { inner }
    }

    #[getter]
    fn short_payload(&self) -> PyResult<PyShortPayload> {
        PyShortPayload::from_rust(self.inner.short_payload)
    }

    #[getter]
    fn long_payload(&self) -> PyResult<PyLongPayload> {
        self.inner.long_payload.try_into()
    }

    fn with_short_payload(&self, policy: PyShortPayload) -> Self {
        Self {
            inner: self.inner.with_short_payload((&policy).into()),
        }
    }

    fn with_long_payload(&self, policy: PyLongPayload) -> Self {
        Self {
            inner: self.inner.with_long_payload(policy.into()),
        }
    }

    fn __repr__(&self) -> PyResult<String> {
        let long = match self.long_payload()? {
            PyLongPayload::Accept => "ACCEPT",
            PyLongPayload::Reject => "REJECT",
        };
        Ok(format!(
            "AisDecodeOptions(short_payload={}, long_payload=LongPayload.{long})",
            self.short_payload()?.__repr__(),
        ))
    }
}

// ---------- AisCorrection ----------

/// A change the decoder made to a payload's length so that its layout
/// fits (binding class for `AisCorrection`), carried in
/// `AisMessage.corrections`.
///
/// One of two variant classes: `AisCorrection.PaddedShort(floor_bits,
/// total_bits)`, a short payload padded with zero bits up to the floor
/// under `ShortPayload.Pad`; or `AisCorrection.IgnoredTrailing(
/// ceiling_bits, total_bits)`, a long payload whose bits past the ceiling
/// were ignored under `LongPayload.ACCEPT`. `total_bits` is the payload
/// length as received.
#[pyclass(name = "AisCorrection", from_py_object, frozen, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PyAisCorrection {
    /// A short payload padded with zero bits up to the floor.
    #[pyo3(name = "PaddedShort")]
    PaddedShort {
        /// The floor of the message type: the bit count decoded.
        floor_bits: usize,
        /// The bit count of the payload as received.
        total_bits: usize,
    },
    /// A long payload whose trailing bits were ignored.
    #[pyo3(name = "IgnoredTrailing")]
    IgnoredTrailing {
        /// The ceiling of the message type.
        ceiling_bits: usize,
        /// The bit count of the payload as received.
        total_bits: usize,
    },
}

#[pymethods]
impl PyAisCorrection {
    fn __eq__(&self, other: &Self) -> bool {
        self == other
    }

    fn __hash__(&self, py: Python<'_>) -> PyResult<isize> {
        let (limit, total) = self.lengths();
        PyTuple::new(
            py,
            [
                self.variant_name().into_py_any(py)?,
                limit.into_py_any(py)?,
                total.into_py_any(py)?,
            ],
        )?
        .hash()
    }

    fn __repr__(&self) -> String {
        let (limit, total) = self.lengths();
        format!("AisCorrection.{}({limit}, {total})", self.variant_name())
    }
}

impl PyAisCorrection {
    /// Each variant class's name and docstring.
    const VARIANTS: [(&'static str, &'static str); 2] = [
        (
            "PaddedShort",
            "A short payload padded with zero bits up to `floor_bits`.",
        ),
        (
            "IgnoredTrailing",
            "A long payload whose bits past `ceiling_bits` were ignored.",
        ),
    ];

    fn variant_name(&self) -> &'static str {
        match self {
            Self::PaddedShort { .. } => "PaddedShort",
            Self::IgnoredTrailing { .. } => "IgnoredTrailing",
        }
    }

    /// The type's floor or ceiling, then the payload length.
    fn lengths(&self) -> (usize, usize) {
        match *self {
            Self::PaddedShort {
                floor_bits,
                total_bits,
            } => (floor_bits, total_bits),
            Self::IgnoredTrailing {
                ceiling_bits,
                total_bits,
            } => (ceiling_bits, total_bits),
        }
    }
}

impl TryFrom<RustAisCorrection> for PyAisCorrection {
    type Error = PyErr;
    fn try_from(v: RustAisCorrection) -> PyResult<Self> {
        match v {
            RustAisCorrection::PaddedShort {
                floor_bits,
                total_bits,
            } => Ok(Self::PaddedShort {
                floor_bits,
                total_bits,
            }),
            RustAisCorrection::IgnoredTrailing {
                ceiling_bits,
                total_bits,
            } => Ok(Self::IgnoredTrailing {
                ceiling_bits,
                total_bits,
            }),
            other => Err(unsupported_variant("AisCorrection", &other)),
        }
    }
}

// ---------- PositionReportA (Types 1/2/3) ----------

/// Class A position report (Types 1, 2 and 3). The message-type distinction
/// is preserved as `AisMessage.type_tag`, not here.
///
/// Every property the wire can leave without a value is a
/// `marlin.field.FieldState`; the one-bit flags, `mmsi`,
/// `transmit_power` and `radio_status` are plain. `rate_of_turn` and
/// `timestamp` carry the sum types `RateOfTurn` and `Timestamp`, and
/// `speed_over_ground_kn` is `FieldState.AtLeast(102.2)` on the
/// over-range code. The constructor accepts `FieldState[T] | T | None`
/// for the keyword of each field-state property, coerces a bare value to
/// `FieldState.Value` and `None` to `FieldState.NotAvailable()`, and
/// defaults every such keyword to `FieldState.NotAvailable()`;
/// `transmit_power` defaults to `TransmitPower.HIGH`, the wire code 0.
#[pyclass(name = "PositionReportA", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyPositionReportA {
    #[pyo3(get)]
    mmsi: u32,
    navigation_status: FieldState<PyNavStatus>,
    rate_of_turn: FieldState<PyRateOfTurn>,
    speed_over_ground_kn: FieldState<f64>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    course_over_ground_deg: FieldState<f64>,
    true_heading_deg: FieldState<u16>,
    timestamp: FieldState<PyTimestamp>,
    special_manoeuvre: FieldState<PyManoeuvreIndicator>,
    #[pyo3(get)]
    transmit_power: PyTransmitPower,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    radio_status: u32,
}

#[pymethods]
impl PyPositionReportA {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        navigation_status = None,
        rate_of_turn = None,
        speed_over_ground_kn = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        course_over_ground_deg = None,
        true_heading_deg = None,
        timestamp = None,
        special_manoeuvre = None,
        transmit_power = PyTransmitPower::High,
        raim = false,
        radio_status = 0,
    ))]
    fn new(
        mmsi: u32,
        navigation_status: Option<&Bound<'_, PyAny>>,
        rate_of_turn: Option<&Bound<'_, PyAny>>,
        speed_over_ground_kn: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        course_over_ground_deg: Option<&Bound<'_, PyAny>>,
        true_heading_deg: Option<&Bound<'_, PyAny>>,
        timestamp: Option<&Bound<'_, PyAny>>,
        special_manoeuvre: Option<&Bound<'_, PyAny>>,
        transmit_power: PyTransmitPower,
        raim: bool,
        radio_status: u32,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            navigation_status: field_arg(navigation_status)?,
            rate_of_turn: field_arg(rate_of_turn)?,
            speed_over_ground_kn: field_arg(speed_over_ground_kn)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            course_over_ground_deg: field_arg(course_over_ground_deg)?,
            true_heading_deg: field_arg(true_heading_deg)?,
            timestamp: field_arg(timestamp)?,
            special_manoeuvre: field_arg(special_manoeuvre)?,
            transmit_power,
            raim,
            radio_status,
        })
    }

    #[getter]
    fn navigation_status(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.navigation_status)
    }
    #[getter]
    fn rate_of_turn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.rate_of_turn.clone())
    }
    #[getter]
    fn speed_over_ground_kn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.speed_over_ground_kn)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn course_over_ground_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.course_over_ground_deg)
    }
    #[getter]
    fn true_heading_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.true_heading_deg)
    }
    #[getter]
    fn timestamp(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.timestamp.clone())
    }
    #[getter]
    fn special_manoeuvre(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.special_manoeuvre)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "navigation_status",
        "rate_of_turn",
        "speed_over_ground_kn",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "course_over_ground_deg",
        "true_heading_deg",
        "timestamp",
        "special_manoeuvre",
        "transmit_power",
        "raim",
        "radio_status",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustPositionReportA> for PyPositionReportA {
    type Error = PyErr;

    fn try_from(d: RustPositionReportA) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            navigation_status: enum_state(d.navigation_status)?,
            rate_of_turn: d.rate_of_turn.map(PyRateOfTurn::from),
            speed_over_ground_kn: d.speed_over_ground_kn,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            course_over_ground_deg: d.course_over_ground_deg,
            true_heading_deg: d.true_heading_deg,
            timestamp: d.timestamp.map(PyTimestamp::from),
            special_manoeuvre: enum_state(d.special_manoeuvre)?,
            transmit_power: d.transmit_power.into(),
            raim: d.raim,
            radio_status: d.radio_status,
        })
    }
}

// ---------- StaticAndVoyageA (Type 5) ----------

/// Class A static and voyage data (Type 5).
///
/// Every property the wire can leave without a value is a
/// `marlin.field.FieldState`, `dte` included: a 420- or 422-bit payload
/// ends before the DTE bit, so `dte` is `FieldState.NotAvailable()`
/// there. `draught_m` is `FieldState.AtLeast(25.5)` on the over-range
/// code. Every property of `dimensions` and of `eta` is a field state.
/// The constructor accepts `FieldState[T] | T | None` for the keyword of
/// each field-state property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `dimensions` and `eta` default to all
/// properties not available, and `ais_version` to `AisVersion.ITU1371V1`,
/// the wire code 0.
#[pyclass(name = "StaticAndVoyageA", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyStaticAndVoyageA {
    #[pyo3(get)]
    mmsi: u32,
    #[pyo3(get)]
    ais_version: PyAisVersion,
    imo_number: FieldState<u32>,
    call_sign: FieldState<String>,
    vessel_name: FieldState<String>,
    ship_type: FieldState<PyShipType>,
    #[pyo3(get)]
    dimensions: PyDimensions,
    epfd: FieldState<PyEpfdType>,
    #[pyo3(get)]
    eta: PyEta,
    draught_m: FieldState<f64>,
    destination: FieldState<String>,
    dte: FieldState<bool>,
}

#[pymethods]
impl PyStaticAndVoyageA {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        ais_version = PyAisVersion::Itu1371v1,
        imo_number = None,
        call_sign = None,
        vessel_name = None,
        ship_type = None,
        dimensions = None,
        epfd = None,
        eta = None,
        draught_m = None,
        destination = None,
        dte = None,
    ))]
    fn new(
        mmsi: u32,
        ais_version: PyAisVersion,
        imo_number: Option<&Bound<'_, PyAny>>,
        call_sign: Option<&Bound<'_, PyAny>>,
        vessel_name: Option<&Bound<'_, PyAny>>,
        ship_type: Option<&Bound<'_, PyAny>>,
        dimensions: Option<PyDimensions>,
        epfd: Option<&Bound<'_, PyAny>>,
        eta: Option<PyEta>,
        draught_m: Option<&Bound<'_, PyAny>>,
        destination: Option<&Bound<'_, PyAny>>,
        dte: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            ais_version,
            imo_number: field_arg(imo_number)?,
            call_sign: field_arg(call_sign)?,
            vessel_name: field_arg(vessel_name)?,
            ship_type: field_arg(ship_type)?,
            dimensions: dimensions.unwrap_or_else(PyDimensions::all_not_available),
            epfd: field_arg(epfd)?,
            eta: eta.unwrap_or_else(PyEta::all_not_available),
            draught_m: field_arg(draught_m)?,
            destination: field_arg(destination)?,
            dte: field_arg(dte)?,
        })
    }

    #[getter]
    fn imo_number(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.imo_number)
    }
    #[getter]
    fn call_sign(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.call_sign.clone())
    }
    #[getter]
    fn vessel_name(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.vessel_name.clone())
    }
    #[getter]
    fn ship_type(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.ship_type)
    }
    #[getter]
    fn epfd(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.epfd)
    }
    #[getter]
    fn draught_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.draught_m)
    }
    #[getter]
    fn destination(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.destination.clone())
    }
    #[getter]
    fn dte(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.dte)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "ais_version",
        "imo_number",
        "call_sign",
        "vessel_name",
        "ship_type",
        "dimensions",
        "epfd",
        "eta",
        "draught_m",
        "destination",
        "dte",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustStaticAndVoyageA> for PyStaticAndVoyageA {
    type Error = PyErr;

    fn try_from(d: RustStaticAndVoyageA) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            ais_version: d.ais_version.try_into()?,
            imo_number: d.imo_number,
            call_sign: d.call_sign,
            vessel_name: d.vessel_name,
            ship_type: d.ship_type.map(PyShipType),
            dimensions: d.dimensions.into(),
            epfd: enum_state(d.epfd)?,
            eta: d.eta.into(),
            draught_m: d.draught_m,
            destination: d.destination,
            dte: d.dte,
        })
    }
}

// ---------- SarAircraftPositionReport (Type 9) ----------

/// Standard SAR aircraft position report (Type 9).
///
/// `altitude_m` and `speed_over_ground_kn` are `FieldState[int]` in whole
/// metres / whole knots (not 0.1 kn as on the vessel reports): the codes
/// 4095 / 1023 are `FieldState.NotAvailable()` and the over-range codes
/// 4094 / 1022 are `FieldState.AtLeast(4094)` / `FieldState.AtLeast(1022)`.
/// No heading, rate of turn or navigational status exists on Type 9.
/// `dte` is a plain `bool`: the 168-bit floor covers the bit. The
/// constructor accepts `FieldState[T] | T | None` for the keyword of each
/// field-state property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `altitude_sensor` defaults to
/// `AltitudeSensor.GNSS`, the wire code 0.
// 4 bools (`position_accuracy`, `dte`, `assigned_flag`, `raim`) are
// ITU-R M.1371 wire-format flags — the wire reality.
#[allow(clippy::struct_excessive_bools)]
#[pyclass(name = "SarAircraftPositionReport", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PySarAircraftPositionReport {
    #[pyo3(get)]
    mmsi: u32,
    altitude_m: FieldState<u16>,
    speed_over_ground_kn: FieldState<u16>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    course_over_ground_deg: FieldState<f64>,
    timestamp: FieldState<PyTimestamp>,
    #[pyo3(get)]
    altitude_sensor: PyAltitudeSensor,
    #[pyo3(get)]
    dte: bool,
    #[pyo3(get)]
    assigned_flag: bool,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    radio_status: u32,
}

#[pymethods]
impl PySarAircraftPositionReport {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        altitude_m = None,
        speed_over_ground_kn = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        course_over_ground_deg = None,
        timestamp = None,
        altitude_sensor = PyAltitudeSensor::Gnss,
        dte = false,
        assigned_flag = false,
        raim = false,
        radio_status = 0,
    ))]
    fn new(
        mmsi: u32,
        altitude_m: Option<&Bound<'_, PyAny>>,
        speed_over_ground_kn: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        course_over_ground_deg: Option<&Bound<'_, PyAny>>,
        timestamp: Option<&Bound<'_, PyAny>>,
        altitude_sensor: PyAltitudeSensor,
        dte: bool,
        assigned_flag: bool,
        raim: bool,
        radio_status: u32,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            altitude_m: field_arg(altitude_m)?,
            speed_over_ground_kn: field_arg(speed_over_ground_kn)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            course_over_ground_deg: field_arg(course_over_ground_deg)?,
            timestamp: field_arg(timestamp)?,
            altitude_sensor,
            dte,
            assigned_flag,
            raim,
            radio_status,
        })
    }

    #[getter]
    fn altitude_m(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.altitude_m)
    }
    #[getter]
    fn speed_over_ground_kn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.speed_over_ground_kn)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn course_over_ground_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.course_over_ground_deg)
    }
    #[getter]
    fn timestamp(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.timestamp.clone())
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "altitude_m",
        "speed_over_ground_kn",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "course_over_ground_deg",
        "timestamp",
        "altitude_sensor",
        "dte",
        "assigned_flag",
        "raim",
        "radio_status",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl From<RustSarAircraftPositionReport> for PySarAircraftPositionReport {
    fn from(d: RustSarAircraftPositionReport) -> Self {
        Self {
            mmsi: d.mmsi,
            altitude_m: d.altitude_m,
            speed_over_ground_kn: d.speed_over_ground_kn,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            course_over_ground_deg: d.course_over_ground_deg,
            timestamp: d.timestamp.map(PyTimestamp::from),
            altitude_sensor: d.altitude_sensor.into(),
            dte: d.dte,
            assigned_flag: d.assigned_flag,
            raim: d.raim,
            radio_status: d.radio_status,
        }
    }
}

// ---------- PositionReportB (Type 18) ----------

/// Class B CS position report (Type 18).
///
/// The position, speed, course, heading and timestamp properties are
/// `marlin.field.FieldState`s as on `PositionReportA`;
/// `transmit_power` and the Class B capability flags are plain. The
/// constructor accepts `FieldState[T] | T | None` for the keyword of each
/// field-state property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `transmit_power` defaults to
/// `TransmitPower.HIGH`, the wire code 0.
// The five `class_b_*_flag` bits are ITU-R M.1371 wire-format flags;
// bundling them is the wire reality, so silence `struct_excessive_bools`.
#[allow(clippy::struct_excessive_bools)]
#[pyclass(name = "PositionReportB", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyPositionReportB {
    #[pyo3(get)]
    mmsi: u32,
    speed_over_ground_kn: FieldState<f64>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    course_over_ground_deg: FieldState<f64>,
    true_heading_deg: FieldState<u16>,
    timestamp: FieldState<PyTimestamp>,
    #[pyo3(get)]
    transmit_power: PyTransmitPower,
    #[pyo3(get)]
    class_b_cs_flag: bool,
    #[pyo3(get)]
    class_b_display_flag: bool,
    #[pyo3(get)]
    class_b_dsc_flag: bool,
    #[pyo3(get)]
    class_b_band_flag: bool,
    #[pyo3(get)]
    class_b_message22_flag: bool,
    #[pyo3(get)]
    assigned_flag: bool,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    radio_status: u32,
}

#[pymethods]
impl PyPositionReportB {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        speed_over_ground_kn = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        course_over_ground_deg = None,
        true_heading_deg = None,
        timestamp = None,
        transmit_power = PyTransmitPower::High,
        class_b_cs_flag = false,
        class_b_display_flag = false,
        class_b_dsc_flag = false,
        class_b_band_flag = false,
        class_b_message22_flag = false,
        assigned_flag = false,
        raim = false,
        radio_status = 0,
    ))]
    fn new(
        mmsi: u32,
        speed_over_ground_kn: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        course_over_ground_deg: Option<&Bound<'_, PyAny>>,
        true_heading_deg: Option<&Bound<'_, PyAny>>,
        timestamp: Option<&Bound<'_, PyAny>>,
        transmit_power: PyTransmitPower,
        class_b_cs_flag: bool,
        class_b_display_flag: bool,
        class_b_dsc_flag: bool,
        class_b_band_flag: bool,
        class_b_message22_flag: bool,
        assigned_flag: bool,
        raim: bool,
        radio_status: u32,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            speed_over_ground_kn: field_arg(speed_over_ground_kn)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            course_over_ground_deg: field_arg(course_over_ground_deg)?,
            true_heading_deg: field_arg(true_heading_deg)?,
            timestamp: field_arg(timestamp)?,
            transmit_power,
            class_b_cs_flag,
            class_b_display_flag,
            class_b_dsc_flag,
            class_b_band_flag,
            class_b_message22_flag,
            assigned_flag,
            raim,
            radio_status,
        })
    }

    #[getter]
    fn speed_over_ground_kn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.speed_over_ground_kn)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn course_over_ground_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.course_over_ground_deg)
    }
    #[getter]
    fn true_heading_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.true_heading_deg)
    }
    #[getter]
    fn timestamp(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.timestamp.clone())
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "speed_over_ground_kn",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "course_over_ground_deg",
        "true_heading_deg",
        "timestamp",
        "transmit_power",
        "class_b_cs_flag",
        "class_b_display_flag",
        "class_b_dsc_flag",
        "class_b_band_flag",
        "class_b_message22_flag",
        "assigned_flag",
        "raim",
        "radio_status",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl From<RustPositionReportB> for PyPositionReportB {
    fn from(d: RustPositionReportB) -> Self {
        Self {
            mmsi: d.mmsi,
            speed_over_ground_kn: d.speed_over_ground_kn,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            course_over_ground_deg: d.course_over_ground_deg,
            true_heading_deg: d.true_heading_deg,
            timestamp: d.timestamp.map(PyTimestamp::from),
            transmit_power: d.transmit_power.into(),
            class_b_cs_flag: d.class_b_cs_flag,
            class_b_display_flag: d.class_b_display_flag,
            class_b_dsc_flag: d.class_b_dsc_flag,
            class_b_band_flag: d.class_b_band_flag,
            class_b_message22_flag: d.class_b_message22_flag,
            assigned_flag: d.assigned_flag,
            raim: d.raim,
            radio_status: d.radio_status,
        }
    }
}

// ---------- BaseStationReport (Types 4 and 11) ----------

/// Base station report (Type 4) or UTC/date response (Type 11).
///
/// Both types share this class, and `AisMessage.type_tag` tells them apart.
/// The date, time, position and EPFD properties are
/// `marlin.field.FieldState`s; `long_range_broadcast_requested` is the
/// transmission control for the Type 27 satellite message. The constructor
/// accepts `FieldState[T] | T | None` for the keyword of each field-state
/// property and defaults every such keyword to `FieldState.NotAvailable()`.
#[allow(clippy::struct_excessive_bools)] // flags are the wire-format reality
#[pyclass(name = "BaseStationReport", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyBaseStationReport {
    #[pyo3(get)]
    mmsi: u32,
    year: FieldState<u16>,
    month: FieldState<u8>,
    day: FieldState<u8>,
    hour: FieldState<u8>,
    minute: FieldState<u8>,
    second: FieldState<u8>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    epfd: FieldState<PyEpfdType>,
    #[pyo3(get)]
    long_range_broadcast_requested: bool,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    radio_status: u32,
}

#[pymethods]
impl PyBaseStationReport {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        year = None,
        month = None,
        day = None,
        hour = None,
        minute = None,
        second = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        epfd = None,
        long_range_broadcast_requested = false,
        raim = false,
        radio_status = 0,
    ))]
    fn new(
        mmsi: u32,
        year: Option<&Bound<'_, PyAny>>,
        month: Option<&Bound<'_, PyAny>>,
        day: Option<&Bound<'_, PyAny>>,
        hour: Option<&Bound<'_, PyAny>>,
        minute: Option<&Bound<'_, PyAny>>,
        second: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        epfd: Option<&Bound<'_, PyAny>>,
        long_range_broadcast_requested: bool,
        raim: bool,
        radio_status: u32,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            year: field_arg(year)?,
            month: field_arg(month)?,
            day: field_arg(day)?,
            hour: field_arg(hour)?,
            minute: field_arg(minute)?,
            second: field_arg(second)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            epfd: field_arg(epfd)?,
            long_range_broadcast_requested,
            raim,
            radio_status,
        })
    }

    #[getter]
    fn year(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.year)
    }
    #[getter]
    fn month(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.month)
    }
    #[getter]
    fn day(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.day)
    }
    #[getter]
    fn hour(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.hour)
    }
    #[getter]
    fn minute(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.minute)
    }
    #[getter]
    fn second(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.second)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn epfd(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.epfd)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "year",
        "month",
        "day",
        "hour",
        "minute",
        "second",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "epfd",
        "long_range_broadcast_requested",
        "raim",
        "radio_status",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustBaseStationReport> for PyBaseStationReport {
    type Error = PyErr;

    fn try_from(d: RustBaseStationReport) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            year: d.year,
            month: d.month,
            day: d.day,
            hour: d.hour,
            minute: d.minute,
            second: d.second,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            epfd: enum_state(d.epfd)?,
            long_range_broadcast_requested: d.long_range_broadcast_requested,
            raim: d.raim,
            radio_status: d.radio_status,
        })
    }
}

// ---------- LongRangePositionReport (Type 27) ----------

/// Satellite (long-range) position report (Type 27).
///
/// The navigation status, position, speed and course properties are
/// `marlin.field.FieldState`s; speed is in whole knots and course in whole
/// degrees. `high_position_latency` is True when the position latency is
/// above 5 seconds (wire bit 1). The constructor accepts
/// `FieldState[T] | T | None` for the keyword of each field-state property
/// and defaults every such keyword to `FieldState.NotAvailable()`;
/// `high_position_latency` defaults to True, the wire code 1.
#[pyclass(name = "LongRangePositionReport", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLongRangePositionReport {
    #[pyo3(get)]
    mmsi: u32,
    #[pyo3(get)]
    position_accuracy: bool,
    #[pyo3(get)]
    raim: bool,
    navigation_status: FieldState<PyNavStatus>,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    speed_over_ground_kn: FieldState<u8>,
    course_over_ground_deg: FieldState<u16>,
    #[pyo3(get)]
    high_position_latency: bool,
}

#[pymethods]
impl PyLongRangePositionReport {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        position_accuracy = false,
        raim = false,
        navigation_status = None,
        longitude_deg = None,
        latitude_deg = None,
        speed_over_ground_kn = None,
        course_over_ground_deg = None,
        high_position_latency = true,
    ))]
    fn new(
        mmsi: u32,
        position_accuracy: bool,
        raim: bool,
        navigation_status: Option<&Bound<'_, PyAny>>,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        speed_over_ground_kn: Option<&Bound<'_, PyAny>>,
        course_over_ground_deg: Option<&Bound<'_, PyAny>>,
        high_position_latency: bool,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            position_accuracy,
            raim,
            navigation_status: field_arg(navigation_status)?,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            speed_over_ground_kn: field_arg(speed_over_ground_kn)?,
            course_over_ground_deg: field_arg(course_over_ground_deg)?,
            high_position_latency,
        })
    }

    #[getter]
    fn navigation_status(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.navigation_status)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn speed_over_ground_kn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.speed_over_ground_kn)
    }
    #[getter]
    fn course_over_ground_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.course_over_ground_deg)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "position_accuracy",
        "raim",
        "navigation_status",
        "longitude_deg",
        "latitude_deg",
        "speed_over_ground_kn",
        "course_over_ground_deg",
        "high_position_latency",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustLongRangePositionReport> for PyLongRangePositionReport {
    type Error = PyErr;

    fn try_from(d: RustLongRangePositionReport) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            position_accuracy: d.position_accuracy,
            raim: d.raim,
            navigation_status: enum_state(d.navigation_status)?,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            speed_over_ground_kn: d.speed_over_ground_kn,
            course_over_ground_deg: d.course_over_ground_deg,
            high_position_latency: d.high_position_latency,
        })
    }
}

// ---------- ExtendedPositionReportB (Type 19) ----------

/// Class B extended position report (Type 19).
///
/// The Type 18 position properties plus the Type 5 static tail
/// (`vessel_name`, `ship_type`, `dimensions`, `epfd`), each a
/// `marlin.field.FieldState` where the wire can leave it without a
/// value. `dte` is a plain `bool`: the 312-bit floor covers the bit.
/// The constructor accepts `FieldState[T] | T | None` for the keyword of
/// each field-state property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `dimensions` defaults to all properties
/// not available.
// 4 bools (`position_accuracy`, `raim`, `dte`, `assigned_flag`) are
// ITU-R M.1371 wire-format flags — the wire reality.
#[allow(clippy::struct_excessive_bools)]
#[pyclass(name = "ExtendedPositionReportB", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyExtendedPositionReportB {
    #[pyo3(get)]
    mmsi: u32,
    speed_over_ground_kn: FieldState<f64>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    course_over_ground_deg: FieldState<f64>,
    true_heading_deg: FieldState<u16>,
    timestamp: FieldState<PyTimestamp>,
    vessel_name: FieldState<String>,
    ship_type: FieldState<PyShipType>,
    #[pyo3(get)]
    dimensions: PyDimensions,
    epfd: FieldState<PyEpfdType>,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    dte: bool,
    #[pyo3(get)]
    assigned_flag: bool,
}

#[pymethods]
impl PyExtendedPositionReportB {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        speed_over_ground_kn = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        course_over_ground_deg = None,
        true_heading_deg = None,
        timestamp = None,
        vessel_name = None,
        ship_type = None,
        dimensions = None,
        epfd = None,
        raim = false,
        dte = false,
        assigned_flag = false,
    ))]
    fn new(
        mmsi: u32,
        speed_over_ground_kn: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        course_over_ground_deg: Option<&Bound<'_, PyAny>>,
        true_heading_deg: Option<&Bound<'_, PyAny>>,
        timestamp: Option<&Bound<'_, PyAny>>,
        vessel_name: Option<&Bound<'_, PyAny>>,
        ship_type: Option<&Bound<'_, PyAny>>,
        dimensions: Option<PyDimensions>,
        epfd: Option<&Bound<'_, PyAny>>,
        raim: bool,
        dte: bool,
        assigned_flag: bool,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            speed_over_ground_kn: field_arg(speed_over_ground_kn)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            course_over_ground_deg: field_arg(course_over_ground_deg)?,
            true_heading_deg: field_arg(true_heading_deg)?,
            timestamp: field_arg(timestamp)?,
            vessel_name: field_arg(vessel_name)?,
            ship_type: field_arg(ship_type)?,
            dimensions: dimensions.unwrap_or_else(PyDimensions::all_not_available),
            epfd: field_arg(epfd)?,
            raim,
            dte,
            assigned_flag,
        })
    }

    #[getter]
    fn speed_over_ground_kn(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.speed_over_ground_kn)
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn course_over_ground_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.course_over_ground_deg)
    }
    #[getter]
    fn true_heading_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.true_heading_deg)
    }
    #[getter]
    fn timestamp(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.timestamp.clone())
    }
    #[getter]
    fn vessel_name(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.vessel_name.clone())
    }
    #[getter]
    fn ship_type(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.ship_type)
    }
    #[getter]
    fn epfd(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.epfd)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "speed_over_ground_kn",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "course_over_ground_deg",
        "true_heading_deg",
        "timestamp",
        "vessel_name",
        "ship_type",
        "dimensions",
        "epfd",
        "raim",
        "dte",
        "assigned_flag",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustExtendedPositionReportB> for PyExtendedPositionReportB {
    type Error = PyErr;

    fn try_from(d: RustExtendedPositionReportB) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            speed_over_ground_kn: d.speed_over_ground_kn,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            course_over_ground_deg: d.course_over_ground_deg,
            true_heading_deg: d.true_heading_deg,
            timestamp: d.timestamp.map(PyTimestamp::from),
            vessel_name: d.vessel_name,
            ship_type: d.ship_type.map(PyShipType),
            dimensions: d.dimensions.into(),
            epfd: enum_state(d.epfd)?,
            raim: d.raim,
            dte: d.dte,
            assigned_flag: d.assigned_flag,
        })
    }
}

// ---------- AidToNavigationReport (Type 21) ----------

/// Aid-to-navigation report (Type 21).
///
/// `name` is the 20-character name joined with the optional extension
/// (up to 14 more characters) and trimmed of trailing `@` / spaces; the
/// `@` padding of a shorter name is dropped before the name extension
/// is appended; all padding is `FieldState.NotAvailable()`. A name
/// extension that starts with `@@@` is the `label`, the text to show in
/// place of the name, and `name` is then the 20-character name alone.
/// Every property of `dimensions` is a field state, and all are not
/// available for virtual AtoN and reference points; `aton_status` is
/// the plain 8-bit field. The constructor accepts
/// `FieldState[T] | T | None` for the keyword of each field-state
/// property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `dimensions` defaults to all properties
/// not available. `aton_type` defaults to `AtonType.NOT_SPECIFIED`, the
/// wire code 0.
// 5 bools (`position_accuracy`, `off_position`, `raim`, `virtual_aton`,
// `assigned_flag`) are ITU-R M.1371 wire-format flags — the wire reality.
#[allow(clippy::struct_excessive_bools)]
#[pyclass(name = "AidToNavigationReport", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyAidToNavigationReport {
    #[pyo3(get)]
    mmsi: u32,
    #[pyo3(get)]
    aton_type: PyAtonType,
    name: FieldState<String>,
    label: FieldState<String>,
    #[pyo3(get)]
    position_accuracy: bool,
    longitude_deg: FieldState<f64>,
    latitude_deg: FieldState<f64>,
    #[pyo3(get)]
    dimensions: PyDimensions,
    epfd: FieldState<PyEpfdType>,
    timestamp: FieldState<PyTimestamp>,
    #[pyo3(get)]
    off_position: bool,
    #[pyo3(get)]
    aton_status: u8,
    #[pyo3(get)]
    raim: bool,
    #[pyo3(get)]
    virtual_aton: bool,
    #[pyo3(get)]
    assigned_flag: bool,
}

#[pymethods]
impl PyAidToNavigationReport {
    #[new]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        aton_type = PyAtonType::NotSpecified,
        name = None,
        label = None,
        position_accuracy = false,
        longitude_deg = None,
        latitude_deg = None,
        dimensions = None,
        epfd = None,
        timestamp = None,
        off_position = false,
        aton_status = 0,
        raim = false,
        virtual_aton = false,
        assigned_flag = false,
    ))]
    fn new(
        mmsi: u32,
        aton_type: PyAtonType,
        name: Option<&Bound<'_, PyAny>>,
        label: Option<&Bound<'_, PyAny>>,
        position_accuracy: bool,
        longitude_deg: Option<&Bound<'_, PyAny>>,
        latitude_deg: Option<&Bound<'_, PyAny>>,
        dimensions: Option<PyDimensions>,
        epfd: Option<&Bound<'_, PyAny>>,
        timestamp: Option<&Bound<'_, PyAny>>,
        off_position: bool,
        aton_status: u8,
        raim: bool,
        virtual_aton: bool,
        assigned_flag: bool,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            aton_type,
            name: field_arg(name)?,
            label: field_arg(label)?,
            position_accuracy,
            longitude_deg: field_arg(longitude_deg)?,
            latitude_deg: field_arg(latitude_deg)?,
            dimensions: dimensions.unwrap_or_else(PyDimensions::all_not_available),
            epfd: field_arg(epfd)?,
            timestamp: field_arg(timestamp)?,
            off_position,
            aton_status,
            raim,
            virtual_aton,
            assigned_flag,
        })
    }

    #[getter]
    fn name(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.name.clone())
    }
    #[getter]
    fn label(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.label.clone())
    }
    #[getter]
    fn longitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.longitude_deg)
    }
    #[getter]
    fn latitude_deg(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.latitude_deg)
    }
    #[getter]
    fn epfd(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.epfd)
    }
    #[getter]
    fn timestamp(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.timestamp.clone())
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "aton_type",
        "name",
        "label",
        "position_accuracy",
        "longitude_deg",
        "latitude_deg",
        "dimensions",
        "epfd",
        "timestamp",
        "off_position",
        "aton_status",
        "raim",
        "virtual_aton",
        "assigned_flag",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustAidToNavigationReport> for PyAidToNavigationReport {
    type Error = PyErr;

    fn try_from(d: RustAidToNavigationReport) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            aton_type: d.aton_type.try_into()?,
            name: d.name,
            label: d.label,
            position_accuracy: d.position_accuracy,
            longitude_deg: d.longitude_deg,
            latitude_deg: d.latitude_deg,
            dimensions: d.dimensions.into(),
            epfd: enum_state(d.epfd)?,
            timestamp: d.timestamp.map(PyTimestamp::from),
            off_position: d.off_position,
            aton_status: d.aton_status,
            raim: d.raim,
            virtual_aton: d.virtual_aton,
            assigned_flag: d.assigned_flag,
        })
    }
}

// ---------- StaticDataB24A (Type 24 Part A) ----------

/// Class B static data Part A (Type 24 Part A): the vessel name as a
/// `marlin.field.FieldState[str]`, `FieldState.NotAvailable()` on all
/// padding. The constructor accepts `FieldState[str] | str | None` and
/// defaults to `FieldState.NotAvailable()`.
#[pyclass(name = "StaticDataB24A", frozen, eq, hash, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyStaticDataB24A {
    #[pyo3(get)]
    mmsi: u32,
    vessel_name: FieldState<String>,
}

#[pymethods]
impl PyStaticDataB24A {
    #[new]
    #[pyo3(signature = (*, mmsi = 0, vessel_name = None))]
    fn new(mmsi: u32, vessel_name: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            vessel_name: field_arg(vessel_name)?,
        })
    }

    #[getter]
    fn vessel_name(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.vessel_name.clone())
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, &["mmsi", "vessel_name"])
    }
}

impl From<RustStaticDataB24A> for PyStaticDataB24A {
    fn from(d: RustStaticDataB24A) -> Self {
        Self {
            mmsi: d.mmsi,
            vessel_name: d.vessel_name,
        }
    }
}

// ---------- StaticDataB24B (Type 24 Part B) ----------

/// Class B static data Part B (Type 24 Part B).
///
/// `extent` is a `Type24BExtent`: `Type24BExtent.Dimensions(dimensions)`
/// for every ordinary MMSI, `Type24BExtent.MothershipMmsi(mmsi)` for an
/// auxiliary craft (`98MIDxxxx`). `vendor_id` and `manufacturer_id` are
/// two readings of one 42-bit field: a `FieldState[str]` of up to seven
/// characters, and the `ManufacturerId` of three properties.
/// Every other property the wire can leave without a value is a
/// `marlin.field.FieldState`. The constructor accepts
/// `FieldState[T] | T | None` for the keyword of each field-state
/// property and defaults every such keyword to
/// `FieldState.NotAvailable()`; `manufacturer_id` defaults to a
/// `ManufacturerId` with every property not available, and `extent` to
/// dimensions with every property not available.
/// `vdes_capabilities` is plain and defaults to
/// `VdesCapabilities.AIS_ONLY`, the wire code 0.
#[pyclass(name = "StaticDataB24B", frozen, eq, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq)]
pub struct PyStaticDataB24B {
    #[pyo3(get)]
    mmsi: u32,
    ship_type: FieldState<PyShipType>,
    vendor_id: FieldState<String>,
    #[pyo3(get)]
    manufacturer_id: PyManufacturerId,
    call_sign: FieldState<String>,
    #[pyo3(get)]
    extent: PyType24BExtent,
    epfd: FieldState<PyEpfdType>,
    #[pyo3(get)]
    vdes_capabilities: PyVdesCapabilities,
}

#[pymethods]
impl PyStaticDataB24B {
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        *,
        mmsi = 0,
        ship_type = None,
        vendor_id = None,
        manufacturer_id = None,
        call_sign = None,
        extent = None,
        epfd = None,
        vdes_capabilities = PyVdesCapabilities::AisOnly,
    ))]
    fn new(
        mmsi: u32,
        ship_type: Option<&Bound<'_, PyAny>>,
        vendor_id: Option<&Bound<'_, PyAny>>,
        manufacturer_id: Option<PyManufacturerId>,
        call_sign: Option<&Bound<'_, PyAny>>,
        extent: Option<PyType24BExtent>,
        epfd: Option<&Bound<'_, PyAny>>,
        vdes_capabilities: PyVdesCapabilities,
    ) -> PyResult<Self> {
        Ok(Self {
            mmsi,
            ship_type: field_arg(ship_type)?,
            vendor_id: field_arg(vendor_id)?,
            manufacturer_id: manufacturer_id.unwrap_or_else(PyManufacturerId::all_not_available),
            call_sign: field_arg(call_sign)?,
            extent: extent.unwrap_or_else(|| PyType24BExtent::Dimensions {
                dimensions: PyDimensions::all_not_available(),
            }),
            epfd: field_arg(epfd)?,
            vdes_capabilities,
        })
    }

    #[getter]
    fn ship_type(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.ship_type)
    }
    #[getter]
    fn vendor_id(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.vendor_id.clone())
    }
    #[getter]
    fn call_sign(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.call_sign.clone())
    }
    #[getter]
    fn epfd(&self, py: Python<'_>) -> PyResult<PyFieldState> {
        to_py(py, self.epfd)
    }

    const PROPERTIES: &'static [&'static str] = &[
        "mmsi",
        "ship_type",
        "vendor_id",
        "manufacturer_id",
        "call_sign",
        "extent",
        "epfd",
        "vdes_capabilities",
    ];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl TryFrom<RustStaticDataB24B> for PyStaticDataB24B {
    type Error = PyErr;

    fn try_from(d: RustStaticDataB24B) -> PyResult<Self> {
        Ok(Self {
            mmsi: d.mmsi,
            ship_type: d.ship_type.map(PyShipType),
            vendor_id: d.vendor_id,
            manufacturer_id: d.manufacturer_id.into(),
            call_sign: d.call_sign,
            extent: d.extent.into(),
            epfd: enum_state(d.epfd)?,
            vdes_capabilities: d.vdes_capabilities.into(),
        })
    }
}

// ---------- Other (the body of a message that is not decoded) ----------

/// Body of an AIS message that the bindings do not decode: a message
/// of a message type with no body class, or a Type 24 with a reserved
/// part number. It keeps the message type, the payload as sent and its
/// length in bits, so that a caller can decode it.
///
/// A later version can give such a message type a body class, and a
/// message of that type then no longer arrives as `Other`. That is not
/// a breaking change.
#[pyclass(name = "Other", frozen, eq, hash, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyOther {
    #[pyo3(get)]
    msg_type: u8,
    // Not `#[pyo3(get)]` — needs `PyBytes` conversion via manual getter.
    raw_payload: Vec<u8>,
    #[pyo3(get)]
    total_bits: usize,
}

#[pymethods]
impl PyOther {
    #[new]
    #[pyo3(signature = (*, msg_type = 0, raw_payload = None, total_bits = 0))]
    fn new(msg_type: u8, raw_payload: Option<Vec<u8>>, total_bits: usize) -> Self {
        Self {
            msg_type,
            raw_payload: raw_payload.unwrap_or_default(),
            total_bits,
        }
    }

    #[getter]
    fn raw_payload<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.raw_payload)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, &["msg_type", "raw_payload", "total_bits"])
    }
}

// ---------- AisMessageBody dispatch helper ----------

/// Convert a `marlin_ais::AisMessageBody` into a typed Python object.
///
/// Types 1/2/3 all produce `PyPositionReportA` — the variant
/// distinction is preserved at the `AisMessage` wrapper level, not
/// here. The upstream enum is `#[non_exhaustive]`: an unsupported
/// variant is the `RuntimeError` of `unsupported_variant`, never a
/// payload routed to the wrong class.
pub(crate) fn message_body_to_py(py: Python<'_>, body: AisMessageBody) -> PyResult<Py<PyAny>> {
    Ok(match body {
        AisMessageBody::Type1(d) | AisMessageBody::Type2(d) | AisMessageBody::Type3(d) => {
            Py::new(py, PyPositionReportA::try_from(d)?)?.into_any()
        }
        AisMessageBody::Type4(d) | AisMessageBody::Type11(d) => {
            Py::new(py, PyBaseStationReport::try_from(d)?)?.into_any()
        }
        AisMessageBody::Type5(d) => Py::new(py, PyStaticAndVoyageA::try_from(d)?)?.into_any(),
        AisMessageBody::Type9(d) => Py::new(py, PySarAircraftPositionReport::from(d))?.into_any(),
        AisMessageBody::Type18(d) => Py::new(py, PyPositionReportB::from(d))?.into_any(),
        AisMessageBody::Type19(d) => {
            Py::new(py, PyExtendedPositionReportB::try_from(d)?)?.into_any()
        }
        AisMessageBody::Type21(d) => Py::new(py, PyAidToNavigationReport::try_from(d)?)?.into_any(),
        AisMessageBody::Type24A(d) => Py::new(py, PyStaticDataB24A::from(d))?.into_any(),
        AisMessageBody::Type24B(d) => Py::new(py, PyStaticDataB24B::try_from(d)?)?.into_any(),
        AisMessageBody::Type27(d) => {
            Py::new(py, PyLongRangePositionReport::try_from(d)?)?.into_any()
        }
        AisMessageBody::Other {
            msg_type,
            raw_payload,
            total_bits,
            ..
        } => Py::new(
            py,
            PyOther {
                msg_type,
                raw_payload,
                total_bits,
            },
        )?
        .into_any(),
        other => return Err(unsupported_variant("AisMessageBody", &other)),
    })
}

// ---------- AisMessage (wrapper) ----------

/// Declares `TypeTag` from one list, so that a type tag has its string
/// and its place in `ALL` by being listed.
macro_rules! type_tags {
    ($($variant:ident => $string:literal,)+) => {
        /// The type tag of an `AisMessage`: the string that names the
        /// kind of its body. Python's `marlin.ais.TypeTag` lists the
        /// same strings in the same order.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum TypeTag {
            $($variant,)+
        }

        impl TypeTag {
            /// Every type tag, in the order they are declared.
            const ALL: &'static [Self] = &[$(Self::$variant,)+];

            const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string,)+
                }
            }
        }
    };
}

type_tags! {
    Type1 => "type1",
    Type2 => "type2",
    Type3 => "type3",
    Type4 => "type4",
    Type5 => "type5",
    Type9 => "type9",
    Type11 => "type11",
    Type18 => "type18",
    Type19 => "type19",
    Type21 => "type21",
    Type24A => "type24a",
    Type24B => "type24b",
    Type27 => "type27",
    Other => "other",
}

impl TypeTag {
    /// The type tag a string names. Any other string is a `ValueError`
    /// that lists `ALL`.
    fn parse(s: &str) -> PyResult<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|tag| tag.as_str() == s)
            .ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err(format!(
                    "type_tag must be {}, got {s:?}",
                    Self::listed(Self::ALL)
                ))
            })
    }

    /// Type tags as an error message lists them: `'type24a'` for one,
    /// `one of 'type1', 'type2', 'type3'` for several.
    fn listed(tags: &[Self]) -> String {
        let quoted = |tag: &Self| format!("'{}'", tag.as_str());
        if let [only] = tags {
            quoted(only)
        } else {
            let all: Vec<String> = tags.iter().map(quoted).collect();
            format!("one of {}", all.join(", "))
        }
    }
}

/// Declares the body classes the `AisMessage` constructor takes, each
/// with its type tags, so that the classes its check walks and the names
/// its `TypeError` lists are one list. Python's
/// `marlin.ais.AisMessageBody` lists the same classes in the same order.
///
/// What a parser yields is chosen elsewhere: the class in
/// `message_body_to_py`, the type tag in `tag_for`. The Python tests
/// hold this list to those two.
macro_rules! body_classes {
    ($($class:ty => [$($tag:ident),+],)+) => {
        /// The name of every body class, in the order they are declared.
        const BODY_CLASS_NAMES: &[&str] = &[$(<$class as PyClass>::NAME,)+];

        /// The name of the body class `body` is an instance of, with the
        /// type tags that class takes. `None` for a value that is no
        /// message body.
        fn body_class_of(body: &Bound<'_, PyAny>) -> Option<(&'static str, &'static [TypeTag])> {
            $(
                if body.is_instance_of::<$class>() {
                    return Some((<$class as PyClass>::NAME, &[$(TypeTag::$tag,)+]));
                }
            )+
            None
        }
    };
}

body_classes! {
    PyPositionReportA => [Type1, Type2, Type3],
    PyStaticAndVoyageA => [Type5],
    PySarAircraftPositionReport => [Type9],
    PyPositionReportB => [Type18],
    PyExtendedPositionReportB => [Type19],
    PyAidToNavigationReport => [Type21],
    PyStaticDataB24A => [Type24A],
    PyStaticDataB24B => [Type24B],
    PyBaseStationReport => [Type4, Type11],
    PyLongRangePositionReport => [Type27],
    PyOther => [Other],
}

/// An AIS message as a parser yields it: `is_own_ship`, the repeat
/// indicator (0 to 3), the type tag and the message body.
///
/// `type_tag` is one of the `TypeTag` strings. It names the kind of the
/// body, and tells apart Types 1, 2 and 3, whose bodies are all a
/// `PositionReportA`. A later version can add a string, for a message
/// whose type tag is `"other"` today.
///
/// The constructor raises `TypeError` for a `body` that is no instance
/// of a body class. It raises `ValueError` for a `type_tag` that is no
/// `TypeTag` string, and for one that the class of the body does not
/// take, such as `"type24a"` over a `PositionReportA`. It does not hold
/// `repeat_indicator` to 0 to 3, and it checks nothing the body holds.
#[pyclass(name = "AisMessage", frozen, module = "marlin.ais")]
#[derive(Debug)]
pub struct PyAisMessage {
    is_own_ship: bool,
    type_tag: TypeTag,
    body: Py<PyAny>,
    repeat_indicator: u8,
    corrections: Vec<PyAisCorrection>,
}

#[pymethods]
impl PyAisMessage {
    #[new]
    #[pyo3(signature = (*, is_own_ship, type_tag, body, repeat_indicator = 0, corrections = None))]
    fn new(
        is_own_ship: bool,
        type_tag: &str,
        body: Bound<'_, PyAny>,
        repeat_indicator: u8,
        corrections: Option<Vec<PyAisCorrection>>,
    ) -> PyResult<Self> {
        let Some((body_class, tags_of_class)) = body_class_of(&body) else {
            return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                "body must be one of {}, got {}",
                BODY_CLASS_NAMES.join(", "),
                body.get_type().fully_qualified_name()?
            )));
        };
        let type_tag = TypeTag::parse(type_tag)?;
        if !tags_of_class.contains(&type_tag) {
            return Err(pyo3::exceptions::PyValueError::new_err(format!(
                "type_tag must be {} for body class {body_class}, got {:?}",
                TypeTag::listed(tags_of_class),
                type_tag.as_str()
            )));
        }
        Ok(Self {
            is_own_ship,
            type_tag,
            body: body.unbind(),
            repeat_indicator,
            corrections: corrections.unwrap_or_default(),
        })
    }

    #[getter]
    fn repeat_indicator(&self) -> u8 {
        self.repeat_indicator
    }

    #[getter]
    fn is_own_ship(&self) -> bool {
        self.is_own_ship
    }

    #[getter]
    fn type_tag(&self) -> &'static str {
        self.type_tag.as_str()
    }

    #[getter]
    fn body(&self, py: Python<'_>) -> Py<PyAny> {
        // `Py<PyAny>` isn't `Clone`; `clone_ref` bumps the GIL-tracked
        // refcount so the returned handle points at the same Python
        // object (identity check `msg.body is body` holds).
        self.body.clone_ref(py)
    }

    #[getter]
    fn corrections<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, self.corrections.iter().cloned())
    }

    const PROPERTIES: &'static [&'static str] = &[
        "is_own_ship",
        "type_tag",
        "body",
        "repeat_indicator",
        "corrections",
    ];

    // Written out because `body` is a Python object: the bodies compare
    // as Python compares them.
    fn __eq__(&self, py: Python<'_>, other: &Self) -> PyResult<bool> {
        Ok(self.is_own_ship == other.is_own_ship
            && self.type_tag == other.type_tag
            && self.repeat_indicator == other.repeat_indicator
            && self.corrections == other.corrections
            && self.body.bind(py).eq(other.body.bind(py))?)
    }

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

impl PyAisMessage {
    /// Convert an owned Rust `AisMessage` into the Python wrapper.
    /// Called by `PyAisParser::next_message`.
    pub(crate) fn from_rust(py: Python<'_>, msg: marlin_ais::AisMessage) -> PyResult<Self> {
        let type_tag = Self::tag_for(&msg.body)?;
        let body = message_body_to_py(py, msg.body)?;
        let corrections = msg
            .corrections
            .into_iter()
            .map(PyAisCorrection::try_from)
            .collect::<PyResult<_>>()?;
        Ok(Self {
            is_own_ship: msg.is_own_ship,
            type_tag,
            body,
            repeat_indicator: msg.repeat_indicator,
            corrections,
        })
    }

    /// The type tag of a message body. `AisMessageBody` is
    /// `#[non_exhaustive]`: an unsupported variant is the `RuntimeError`
    /// of `unsupported_variant`, never a type tag of its own.
    fn tag_for(body: &AisMessageBody) -> PyResult<TypeTag> {
        Ok(match body {
            AisMessageBody::Type1(_) => TypeTag::Type1,
            AisMessageBody::Type2(_) => TypeTag::Type2,
            AisMessageBody::Type3(_) => TypeTag::Type3,
            AisMessageBody::Type4(_) => TypeTag::Type4,
            AisMessageBody::Type11(_) => TypeTag::Type11,
            AisMessageBody::Type5(_) => TypeTag::Type5,
            AisMessageBody::Type9(_) => TypeTag::Type9,
            AisMessageBody::Type18(_) => TypeTag::Type18,
            AisMessageBody::Type19(_) => TypeTag::Type19,
            AisMessageBody::Type21(_) => TypeTag::Type21,
            AisMessageBody::Type24A(_) => TypeTag::Type24A,
            AisMessageBody::Type24B(_) => TypeTag::Type24B,
            AisMessageBody::Type27(_) => TypeTag::Type27,
            AisMessageBody::Other { .. } => TypeTag::Other,
            other => return Err(unsupported_variant("AisMessageBody", other)),
        })
    }
}

// ---------- BitReader (power-user primitive) ----------

/// Bit-level reader over an AIS payload.
///
/// `data` is the payload with its armor removed, as `bytes`, and
/// `total_bits` is its length in bits: `Other.raw_payload` and
/// `Other.total_bits` hold both for a message the bindings do not
/// decode. The reader keeps a copy of the bytes and a cursor, which each
/// read advances and `skip(n)` moves; `position()` is where it is.
// A live `marlin_ais::BitReader` borrows the bytes, so storing one
// beside them would need a self-referential struct. Each call builds
// one at the cursor and takes the cursor back from it: see
// `with_reader`.
#[pyclass(name = "BitReader", module = "marlin.ais")]
pub struct PyBitReader {
    data: Vec<u8>,
    total_bits: usize,
    cursor: usize,
}

#[pymethods]
impl PyBitReader {
    #[new]
    fn new(data: &[u8], total_bits: usize) -> Self {
        Self {
            data: data.to_vec(),
            total_bits,
            cursor: 0,
        }
    }

    /// Read `n` unsigned bits, at most 64: a larger `n` raises
    /// `ValueError` and reads nothing. Past-end reads saturate to zero.
    fn u(&mut self, n: usize) -> PyResult<u64> {
        Self::check_width(n)?;
        Ok(self.with_reader(|r| r.u(n)))
    }

    /// Read `n` bits as signed two's complement, at most 64: a larger
    /// `n` raises `ValueError` and reads nothing.
    fn i(&mut self, n: usize) -> PyResult<i64> {
        Self::check_width(n)?;
        Ok(self.with_reader(|r| r.i(n)))
    }

    /// Read a single bit as `bool`.
    #[allow(clippy::redundant_closure_for_method_calls)] // the path fixes the lifetime of the reader
    fn b(&mut self) -> bool {
        self.with_reader(|r| r.b())
    }

    /// Read `chars` 6-bit AIS characters. Trailing `@` padding is kept
    /// as sent: trim `@` and spaces for a clean vessel name or
    /// destination. The body classes trim theirs, as in
    /// `StaticAndVoyageA.vessel_name`.
    ///
    /// The string stops at the end of the payload, so it is shorter
    /// than `chars` when the payload is: it has a character for each
    /// 6-bit group that starts before the end, and a group the end cuts
    /// is read with zeros for its missing bits. The cursor advances by
    /// `chars` × 6 bits whatever the string holds.
    fn string(&mut self, chars: usize) -> String {
        self.with_reader(|r| r.string(chars))
    }

    /// Move the cursor `n` bits on and read none of them. `n` has no
    /// limit of 64, as the width of `u` and `i` has. A skip past the
    /// end of the payload raises nothing: a `u`, `i` or `b` read after
    /// it returns zeros and `string` returns an empty string, and
    /// `remaining()` is 0 once the cursor is at or past `total_bits`.
    fn skip(&mut self, n: usize) {
        self.with_reader(|r| r.skip(n));
    }

    /// Bits remaining between the cursor and `total_bits`.
    fn remaining(&self) -> usize {
        self.at_cursor().remaining()
    }

    /// The position of the cursor, in bits from the start of the
    /// payload. A read or a skip past the end moves the cursor as one
    /// before the end does, so the position can be above `total_bits`.
    /// It stops at `2 * sys.maxsize + 1`, the largest count a machine
    /// word holds.
    fn position(&self) -> usize {
        self.cursor
    }

    fn __repr__(&self) -> String {
        format!(
            "BitReader(total_bits={}, cursor={}, remaining={})",
            self.total_bits,
            self.cursor,
            self.remaining(),
        )
    }
}

impl PyBitReader {
    /// The widest read of `u` and `i`. `marlin_ais::BitReader` returns
    /// 64 bits at most and clamps a wider read to them: a caller that
    /// asked for 100 bits would get 64 and a cursor 64 bits on, with
    /// nothing to say so.
    const MAX_READ_BITS: usize = 64;

    /// Raise `ValueError` for a read wider than
    /// [`MAX_READ_BITS`](Self::MAX_READ_BITS), before anything is read.
    fn check_width(n: usize) -> PyResult<()> {
        if n > Self::MAX_READ_BITS {
            return Err(pyo3::exceptions::PyValueError::new_err(format!(
                "n must be at most {}, got {n}",
                Self::MAX_READ_BITS
            )));
        }
        Ok(())
    }

    /// Run one operation of a `marlin_ais::BitReader` at the cursor and
    /// take the cursor back from it. That reader alone decides how far
    /// an operation moves the cursor: this class repeats none of its
    /// arithmetic.
    fn with_reader<T>(&mut self, operation: impl FnOnce(&mut RustBitReader<'_>) -> T) -> T {
        let mut r = self.at_cursor();
        let v = operation(&mut r);
        self.cursor = r.position();
        v
    }

    /// A `marlin_ais::BitReader` over the bytes, at the cursor.
    fn at_cursor(&self) -> RustBitReader<'_> {
        let mut r = RustBitReader::new(&self.data, self.total_bits);
        r.skip(self.cursor);
        r
    }
}

// ---------- TaggedAisMessage ----------

/// A tagged message: a decoded AIS message together with the TAG blocks
/// of the lines that carried it. `AisParser.next_tagged_message()` and
/// `AisParser.tagged()` yield it.
///
/// `message` is the `AisMessage`, as `AisParser.next_message()` yields
/// it. `tag_blocks` is a `marlin.envelope.TagBlocks`: the TAG block run
/// of the line of each fragment, or, for a fragment whose line is in a
/// TAG block group, the runs of every line of the group, read as one
/// TAG block run in the order sent. A group stands once for a message.
/// It is empty when none of the lines had a TAG block.
///
/// So `tag_blocks.source` and `tag_blocks.unix_time` are the `s:` and
/// the `c:` of the message: the last of each among its TAG blocks.
#[pyclass(name = "TaggedAisMessage", frozen, module = "marlin.ais")]
#[derive(Debug)]
pub struct PyTaggedAisMessage {
    message: Py<PyAisMessage>,
    tag_blocks: Py<PyTagBlocks>,
}

impl PyTaggedAisMessage {
    fn from_rust(py: Python<'_>, tagged: marlin_ais::TaggedAisMessage) -> PyResult<Self> {
        let tag_blocks = Py::new(py, PyTagBlocks::from_borrowed(tagged.tag_blocks()))?;
        let message = Py::new(py, PyAisMessage::from_rust(py, tagged.message)?)?;
        Ok(Self {
            message,
            tag_blocks,
        })
    }
}

#[pymethods]
impl PyTaggedAisMessage {
    /// The decoded message.
    #[getter]
    fn message(&self, py: Python<'_>) -> Py<PyAisMessage> {
        self.message.clone_ref(py)
    }

    /// The TAG blocks of the lines that carried the message, as one TAG
    /// block run.
    #[getter]
    fn tag_blocks(&self, py: Python<'_>) -> Py<PyTagBlocks> {
        self.tag_blocks.clone_ref(py)
    }

    // Written out because both fields are Python objects.
    fn __eq__(&self, py: Python<'_>, other: &Self) -> PyResult<bool> {
        Ok(self.message.bind(py).eq(other.message.bind(py))?
            && self.tag_blocks.get() == other.tag_blocks.get())
    }

    const PROPERTIES: &'static [&'static str] = &["message", "tag_blocks"];

    fn __hash__(slf: &Bound<'_, Self>) -> PyResult<isize> {
        hash_properties(slf, Self::PROPERTIES)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

// ---------- DiscardedPartial ----------

/// A discard record: the report of one partial, a multi-fragment AIS
/// message whose fragments had not all arrived, that the reassembler of
/// an `AisParser` gave up.
///
/// `cause` says why: `"replaced"` (a new first fragment arrived on its
/// channel and sequential id), `"timed_out"` (it waited longer than the
/// age limit for its next fragment), `"evicted"` (it was the oldest when
/// a new partial opened with every slot full) or `"out_of_order"` (a
/// fragment arrived on its channel and sequential id with a fragment
/// number or a fragment count it did not expect; a first fragment is
/// never out of order, see `"replaced"`). A later version can add a
/// string. `fragments` is how many fragments it held, never 0; a
/// fragment that was out of order is not among them, it raised its own
/// `ReassemblyError`. `channel` is its channel as one byte, as a rule
/// `b"A"` or `b"B"`, or `None` when its sentences gave none.
/// `sequential_id` is its sequential id.
///
/// Two records are equal when they have the same cause, the same count
/// of fragments, the same channel and the same sequential id.
#[pyclass(name = "DiscardedPartial", frozen, eq, hash, module = "marlin.ais")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PyDiscardedPartial {
    inner: RustDiscardedPartial,
    /// The `cause` string of `inner.cause`, checked when the record was
    /// wrapped.
    cause: &'static str,
}

impl PyDiscardedPartial {
    /// Wrap a record that the reassembler gave, or `None` for a cause
    /// these bindings have no string for.
    pub(crate) fn from_rust(inner: RustDiscardedPartial) -> Option<Self> {
        let cause = match inner.cause {
            DiscardCause::Replaced => "replaced",
            DiscardCause::TimedOut => "timed_out",
            DiscardCause::Evicted => "evicted",
            DiscardCause::OutOfOrder => "out_of_order",
            _ => return None,
        };
        Some(Self { inner, cause })
    }
}

#[pymethods]
impl PyDiscardedPartial {
    /// Why the partial was discarded: `"replaced"`, `"timed_out"`,
    /// `"evicted"` or `"out_of_order"`. A later version can add a string.
    #[getter]
    fn cause(&self) -> &'static str {
        self.cause
    }

    /// How many fragments the partial held. Never 0: a partial holds at
    /// least its first fragment.
    #[getter]
    fn fragments(&self) -> u8 {
        self.inner.fragments
    }

    /// The channel of the partial as one byte, or `None` when its
    /// sentences gave none.
    #[getter]
    fn channel<'py>(&self, py: Python<'py>) -> Option<Bound<'py, PyBytes>> {
        self.inner.channel.map(|byte| PyBytes::new(py, &[byte]))
    }

    /// The sequential id of the partial.
    #[getter]
    fn sequential_id(&self) -> u8 {
        self.inner.sequential_id
    }

    const PROPERTIES: &'static [&'static str] = &["cause", "fragments", "channel", "sequential_id"];

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr_properties(slf, Self::PROPERTIES)
    }
}

// ---------- AisParser (with reassembly and a clock mode) ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClockMode {
    Auto,
    Manual,
}

impl ClockMode {
    fn parse(s: &str) -> PyResult<Self> {
        match s {
            "auto" => Ok(Self::Auto),
            "manual" => Ok(Self::Manual),
            other => Err(pyo3::exceptions::PyValueError::new_err(format!(
                "clock must be 'auto' or 'manual', got {other:?}"
            ))),
        }
    }
}

fn build_reassembler(timeout_ms: Option<u64>, clock_mode: ClockMode) -> AisReassembler {
    let Some(t) = timeout_ms else {
        return AisReassembler::with_max_partials(DEFAULT_MAX_PARTIALS);
    };
    let mut reassembler = AisReassembler::with_timeout_ms(DEFAULT_MAX_PARTIALS, t);
    if clock_mode == ClockMode::Manual {
        // The manual clock starts at 0, as it always has, so a fragment
        // fed before the first `tick()` is stamped 0 and still times out.
        reassembler.tick(0);
    }
    reassembler
}

/// The TAG block group assembler of a parser, with its clock started as
/// `build_reassembler` starts the reassembler's.
fn build_group_assembler(
    max_open_groups: usize,
    max_group_lines: u32,
    group_timeout_ms: Option<u64>,
    clock_mode: ClockMode,
) -> TagBlockGroupAssembler {
    let mut assembler = TagBlockGroupAssembler::with_limits(max_open_groups, max_group_lines);
    assembler.set_timeout_ms(group_timeout_ms);
    if group_timeout_ms.is_some() && clock_mode == ClockMode::Manual {
        assembler.tick(0);
    }
    assembler
}

/// AIS parser with multi-fragment reassembly and a clock mode.
///
/// Two pulls, and a parser is driven by one of them. `next_message()`,
/// and a `for` loop over the parser, yield an `AisMessage` for each
/// message and ignore the TAG blocks of the feed. `next_tagged_message()`
/// and `tagged()` yield a `TaggedAisMessage`: the message with the TAG
/// blocks of the lines that carried it, those of its whole TAG block
/// group when a `g:` field links its line into one.
///
/// Two age limits, each off when `None`: `timeout_ms` for a partial that
/// waits for its next fragment, and `group_timeout_ms` for an open TAG
/// block group that waits for its next line. `max_open_groups` and
/// `max_group_lines` are the limits of the groups, as for
/// `marlin.envelope.TagBlockGroupAssembler`. The three group arguments
/// are keyword-only and matter to the tagged pull alone.
///
/// `checksum`, keyword-only, is the checksum policy of the parser:
/// `marlin.envelope.ChecksumPolicy.REQUIRED` unless given. It holds for
/// both pulls.
///
/// `max_line_len`, keyword-only and taken by `streaming()` alone, is the
/// maximum line length in bytes, as for
/// `marlin.envelope.StreamingParser`.
///
/// The clock:
/// - no age limit set: nothing times out, and the parser never reads
///   the clock.
/// - an age limit set, `clock="auto"` (default): reads
///   `time.monotonic_ns` and ticks at the start of every pull that uses
///   an age limit.
/// - an age limit set, `clock="manual"`: the caller ticks through
///   `tick(now_ms=...)`; the clock starts at 0. Never touches Python's
///   `time` module. Enables deterministic replay of historical data.
///
/// `clock`, keyword-only, is `"auto"` or `"manual"`; any other string
/// raises `ValueError`.
///
/// One clock serves both age limits.
///
/// `options`, keyword-only, is the payload length policy of both pulls, an
/// `AisDecodeOptions`; `None` is the default policy.
#[pyclass(name = "AisParser", module = "marlin.ais")]
pub struct PyAisParser {
    inner: AisFragmentParser<Parser>,
    clock_mode: ClockMode,
    timeout_ms: Option<u64>,
    group_timeout_ms: Option<u64>,
}

#[pymethods]
impl PyAisParser {
    #[staticmethod]
    #[pyo3(signature = (
        timeout_ms = None,
        *,
        clock = "auto",
        max_open_groups = 16,
        max_group_lines = 16,
        group_timeout_ms = None,
        checksum = PyChecksumPolicy::Required,
        options = None,
    ))]
    fn one_shot(
        timeout_ms: Option<u64>,
        clock: &str,
        max_open_groups: usize,
        max_group_lines: u32,
        group_timeout_ms: Option<u64>,
        checksum: PyChecksumPolicy,
        options: Option<PyAisDecodeOptions>,
    ) -> PyResult<Self> {
        // The signature writes the number, for Python to show it.
        const _: () = assert!(DEFAULT_MAX_OPEN_GROUPS == 16);
        const _: () = assert!(DEFAULT_MAX_GROUP_LINES == 16);
        Self::build(
            Parser::one_shot().with_checksum_policy(checksum.into()),
            timeout_ms,
            clock,
            max_open_groups,
            max_group_lines,
            group_timeout_ms,
            options,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[staticmethod]
    #[pyo3(signature = (
        timeout_ms = None,
        *,
        clock = "auto",
        max_line_len = 4096,
        max_open_groups = 16,
        max_group_lines = 16,
        group_timeout_ms = None,
        checksum = PyChecksumPolicy::Required,
        options = None,
    ))]
    fn streaming(
        timeout_ms: Option<u64>,
        clock: &str,
        max_line_len: usize,
        max_open_groups: usize,
        max_group_lines: u32,
        group_timeout_ms: Option<u64>,
        checksum: PyChecksumPolicy,
        options: Option<PyAisDecodeOptions>,
    ) -> PyResult<Self> {
        // The signature writes the number, for Python to show it.
        const _: () = assert!(DEFAULT_MAX_LINE_LEN == 4096);
        const _: () = assert!(DEFAULT_MAX_OPEN_GROUPS == 16);
        const _: () = assert!(DEFAULT_MAX_GROUP_LINES == 16);
        Self::build(
            Parser::from(Streaming::new().with_max_line_len(max_line_len))
                .with_checksum_policy(checksum.into()),
            timeout_ms,
            clock,
            max_open_groups,
            max_group_lines,
            group_timeout_ms,
            options,
        )
    }

    /// The payload length policy the parser decodes with.
    #[getter]
    fn options(&self) -> PyAisDecodeOptions {
        PyAisDecodeOptions {
            inner: *self.inner.options(),
        }
    }

    fn feed(&mut self, data: &[u8]) {
        self.inner.feed(data);
    }

    /// Manual-clock tick — advance the clock to `now_ms`.
    ///
    /// Partials last touched more than `timeout_ms` ago are discarded here;
    /// each timeout surfaces as a `PartialDiscardedError` from a later
    /// `next_message()` or `next_tagged_message()` call. Open TAG block
    /// groups last touched more than `group_timeout_ms` ago are discarded
    /// here too; each surfaces as a `GroupDiscardedError` from a later
    /// `next_tagged_message()` call.
    ///
    /// Only valid when the parser was built with `clock="manual"`.
    /// Raises `ValueError` otherwise.
    fn tick(&mut self, now_ms: u64) -> PyResult<()> {
        if self.clock_mode != ClockMode::Manual {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "tick() is only valid when clock=\"manual\"",
            ));
        }
        self.tick_inner(now_ms);
        Ok(())
    }

    /// Return the next decoded AIS message, or `None` when there is
    /// nothing to yield until more bytes are fed or a partial times out.
    /// Raises `AisError` or `ReassemblyError` on decode or reassembly
    /// failure. An envelope failure is an `AisError` whose cause is the
    /// `EnvelopeError`; a one-shot parser raises it for a frame with a
    /// truncated sentence.
    ///
    /// A `ReassemblyError` is raised for a fragment out of order, and a
    /// `PartialDiscardedError`, its subclass, once for each partial the
    /// reassembler discards; its `partial` is the discard record, with
    /// the cause and how many fragments the partial held.
    fn next_message(&mut self, py: Python<'_>) -> PyResult<Option<PyAisMessage>> {
        if let Some(now) = self.auto_time_ms(py, false)? {
            self.tick_inner(now);
        }
        let result = self.inner.next_message();
        match result {
            None => Ok(None),
            Some(Ok(msg)) => Ok(Some(PyAisMessage::from_rust(py, msg)?)),
            Some(Err(e)) => Err(ais_err(py, e)),
        }
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyResult<Py<PyAisMessageIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(
            py,
            PyAisMessageIterator {
                parser,
                strict: false,
            },
        )
    }

    /// Iterate over the messages. Lenient iteration, the default and what
    /// `for msg in parser` does, skips a `MarlinError` and raises any
    /// other exception. Strict iteration (`strict=True`) raises the
    /// `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn iter(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyAisMessageIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyAisMessageIterator { parser, strict })
    }

    /// Return the next decoded AIS message as a `TaggedAisMessage`, with
    /// the TAG blocks of the lines that carried it, or `None` when there
    /// is nothing to yield until more bytes are fed or an age limit
    /// passes. Drive a parser with this pull or with `next_message()`,
    /// not both.
    ///
    /// The lines that a `g:` field links into a TAG block group are held
    /// until the last line of the group arrives. Each message of the
    /// group then comes with the TAG blocks of every line of it, so a
    /// feed that sends `s:` and `c:` on one line of a group gives them to
    /// the message. The order of what the pull yields is that of the
    /// Rust pull:
    /// <https://docs.rs/marlin-ais/latest/marlin_ais/struct.AisFragmentParser.html#method.next_tagged_message>
    ///
    /// Raises what `next_message()` raises and, for a line that is then
    /// not decoded: `marlin.envelope.EnvelopeGroupError` for a line that
    /// cannot join the group its `g:` field claims, and
    /// `GroupDiscardedError`, once for each open group that is discarded,
    /// with the lines the group held. `next_message()` ignores `g:` and
    /// decodes every sentence.
    fn next_tagged_message(&mut self, py: Python<'_>) -> PyResult<Option<PyTaggedAisMessage>> {
        if let Some(now) = self.auto_time_ms(py, true)? {
            self.tick_inner(now);
        }
        let result = self.inner.next_tagged_message();
        match result {
            None => Ok(None),
            Some(Ok(tagged)) => Ok(Some(PyTaggedAisMessage::from_rust(py, tagged)?)),
            Some(Err(e)) => Err(ais_err(py, e)),
        }
    }

    /// Iterate over the tagged messages, as `iter()` does over the
    /// messages. Lenient iteration, the default, skips a `MarlinError` and
    /// raises any other exception. Strict iteration (`strict=True`) raises
    /// the `MarlinError` too.
    #[pyo3(signature = (strict = false))]
    fn tagged(slf: PyRef<'_, Self>, strict: bool) -> PyResult<Py<PyTaggedAisMessageIterator>> {
        let py = slf.py();
        let parser: Py<Self> = slf.into();
        Py::new(py, PyTaggedAisMessageIterator { parser, strict })
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (_exc_type, _exc_val, _exc_tb))]
    #[allow(clippy::unused_self)] // __exit__ protocol requires &self; body is stateless
    fn __exit__(
        &self,
        _exc_type: Option<&Bound<'_, PyAny>>,
        _exc_val: Option<&Bound<'_, PyAny>>,
        _exc_tb: Option<&Bound<'_, PyAny>>,
    ) -> bool {
        false // do not suppress exceptions
    }
}

impl PyAisParser {
    /// A parser over `source`, with the reassembler and the TAG block
    /// group assembler the arguments of a constructor ask for.
    #[allow(clippy::too_many_arguments)]
    fn build(
        source: Parser,
        timeout_ms: Option<u64>,
        clock: &str,
        max_open_groups: usize,
        max_group_lines: u32,
        group_timeout_ms: Option<u64>,
        options: Option<PyAisDecodeOptions>,
    ) -> PyResult<Self> {
        let clock_mode = ClockMode::parse(clock)?;
        let mut inner = AisFragmentParser::with_group_assembler(
            source,
            build_reassembler(timeout_ms, clock_mode),
            build_group_assembler(
                max_open_groups,
                max_group_lines,
                group_timeout_ms,
                clock_mode,
            ),
        );
        inner.set_options(options.unwrap_or_default().inner);
        Ok(Self {
            inner,
            clock_mode,
            timeout_ms,
            group_timeout_ms,
        })
    }

    fn tick_inner(&mut self, now_ms: u64) {
        self.inner.tick(now_ms);
    }

    /// The monotonic clock reading an auto-clock pull ticks with; `None`
    /// when there is nothing to tick for (no age limit that the pull
    /// uses, or the caller drives the clock through `tick()`).
    /// `groups` says whether the pull assembles TAG block groups: the
    /// age limit of the groups is nothing to `next_message()`.
    fn auto_time_ms(&self, py: Python<'_>, groups: bool) -> PyResult<Option<u64>> {
        let age_limit = self.timeout_ms.is_some() || (groups && self.group_timeout_ms.is_some());
        if !age_limit || self.clock_mode == ClockMode::Manual {
            return Ok(None);
        }
        let time_mod = py.import("time")?;
        let ns: u64 = time_mod.getattr("monotonic_ns")?.call0()?.extract()?;
        Ok(Some(ns / 1_000_000))
    }
}

/// The iterator a parser's `iter()` and a `for` loop over it return.
#[pyclass(name = "AisMessageIterator", module = "marlin.ais")]
pub struct PyAisMessageIterator {
    parser: Py<PyAisParser>,
    strict: bool,
}

#[pymethods]
impl PyAisMessageIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<PyAisMessage> {
        pull_next(py, self.strict, || {
            self.parser.borrow_mut(py).next_message(py)
        })
    }
}

/// The iterator a parser's `tagged()` returns.
#[pyclass(name = "TaggedAisMessageIterator", module = "marlin.ais")]
pub struct PyTaggedAisMessageIterator {
    parser: Py<PyAisParser>,
    strict: bool,
}

#[pymethods]
impl PyTaggedAisMessageIterator {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<PyTaggedAisMessage> {
        pull_next(py, self.strict, || {
            self.parser.borrow_mut(py).next_tagged_message(py)
        })
    }
}

// ---------- Registration ----------

pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = PyModule::new(py, "ais")?;
    // Enums and value types:
    m.add_class::<PyNavStatus>()?;
    m.add_class::<PyManoeuvreIndicator>()?;
    m.add_class::<PyTurnDirection>()?;
    m.add_class::<PyPositioningStatus>()?;
    m.add_class::<PyAltitudeSensor>()?;
    m.add_class::<PyTransmitPower>()?;
    m.add_class::<PyVdesCapabilities>()?;
    m.add_class::<PyAtonType>()?;
    m.add_class::<PyEpfdType>()?;
    m.add_class::<PyAisVersion>()?;
    m.add_class::<PyShipCategory>()?;
    m.add_class::<PyHazardCategory>()?;
    m.add_class::<PyShipSubtype>()?;
    m.add_class::<PyShipType>()?;
    m.add_class::<PyDimensions>()?;
    m.add_class::<PyEta>()?;
    m.add_class::<PyManufacturerId>()?;
    // Sum types in field position, their variant classes named after
    // their variants:
    m.add_class::<PyRateOfTurn>()?;
    name_and_document_variants(&py.get_type::<PyRateOfTurn>(), &PyRateOfTurn::VARIANTS)?;
    m.add_class::<PyTimestamp>()?;
    name_and_document_variants(&py.get_type::<PyTimestamp>(), &PyTimestamp::VARIANTS)?;
    m.add_class::<PyType24BExtent>()?;
    name_and_document_variants(
        &py.get_type::<PyType24BExtent>(),
        &PyType24BExtent::VARIANTS,
    )?;
    // Decode options and the corrections they report:
    m.add_class::<PyShortPayload>()?;
    name_and_document_variants(&py.get_type::<PyShortPayload>(), &PyShortPayload::VARIANTS)?;
    m.add_class::<PyLongPayload>()?;
    m.add_class::<PyAisDecodeOptions>()?;
    m.add_class::<PyAisCorrection>()?;
    name_and_document_variants(
        &py.get_type::<PyAisCorrection>(),
        &PyAisCorrection::VARIANTS,
    )?;
    // Message variants:
    m.add_class::<PyPositionReportA>()?;
    m.add_class::<PyStaticAndVoyageA>()?;
    m.add_class::<PySarAircraftPositionReport>()?;
    m.add_class::<PyPositionReportB>()?;
    m.add_class::<PyExtendedPositionReportB>()?;
    m.add_class::<PyAidToNavigationReport>()?;
    m.add_class::<PyStaticDataB24A>()?;
    m.add_class::<PyStaticDataB24B>()?;
    m.add_class::<PyBaseStationReport>()?;
    m.add_class::<PyLongRangePositionReport>()?;
    m.add_class::<PyOther>()?;
    // Outer message wrapper:
    m.add_class::<PyAisMessage>()?;
    // Power-user primitive:
    m.add_class::<PyBitReader>()?;
    // Parser + iterator:
    m.add_class::<PyAisParser>()?;
    m.add_class::<PyAisMessageIterator>()?;
    m.add_class::<PyTaggedAisMessageIterator>()?;
    // What the tagged pull yields:
    m.add_class::<PyTaggedAisMessage>()?;
    // The discard record of a `PartialDiscardedError`:
    m.add_class::<PyDiscardedPartial>()?;
    parent.add_submodule(&m)?;
    Ok(())
}
