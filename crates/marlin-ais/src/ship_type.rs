//! Ship type — the 8-bit field of Types 5, 19 and 24 Part B, per ITU-R
//! M.1371-6 Table 51.
//!
//! The table lists the codes 1..=99 in ten groups, one per first digit.
//! In eight of them the group is the ship category and the second digit
//! adds a hazard category or a ship subtype; in the two "special craft"
//! groups (30..=39 and 50..=59) each code is assigned by itself.

use marlin_field::FieldState;

use crate::shared_types::{coded, sentinel};
use crate::BitReader;

/// A ship type: a Table 51 code, 1..=99.
///
/// Code 0 is the not-available field state, and the codes 100..=255
/// (regional use, and reserved) are the invalid field state with the
/// raw code; neither is a ship type.
///
/// A code the table reserves keeps the ship category of its group: 87
/// is a tanker and 8 a special purpose ship, with no hazard category
/// and no ship subtype stated (ADR-0015). Codes that share a ship
/// category differ through [`hazard`](Self::hazard),
/// [`subtype`](Self::subtype) and [`code`](Self::code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShipType {
    code: u8,
    category: ShipCategory,
}

impl ShipType {
    /// The ship type for a Table 51 code; `None` for the not-available
    /// code 0 and for the codes above 99.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        let category = match code {
            1..=9 => ShipCategory::SpecialPurpose,
            10..=19 => ShipCategory::Support,
            20..=29 => ShipCategory::WingInGround,
            30 => ShipCategory::Fishing,
            31 => ShipCategory::Towing,
            32 => ShipCategory::TowingLarge,
            33 => ShipCategory::Dredging,
            34 => ShipCategory::Diving,
            35 => ShipCategory::Military,
            36 => ShipCategory::Sailing,
            37 => ShipCategory::PleasureCraft,
            38 => ShipCategory::Trawler,
            39 => ShipCategory::PatrolVessel,
            40..=49 => ShipCategory::HighSpeedCraft,
            50 => ShipCategory::PilotVessel,
            51 => ShipCategory::SearchAndRescue,
            52 => ShipCategory::Tug,
            53 => ShipCategory::PortTender,
            54 => ShipCategory::AntiPollution,
            55 => ShipCategory::LawEnforcement,
            56 | 57 => ShipCategory::LocalVessel,
            58 => ShipCategory::MedicalTransport,
            59 => ShipCategory::NonCombatant,
            60..=69 => ShipCategory::Passenger,
            70..=79 => ShipCategory::Cargo,
            80..=89 => ShipCategory::Tanker,
            90..=99 => ShipCategory::Other,
            _ => return None,
        };
        Some(Self { code, category })
    }

    /// The Table 51 code this ship type was decoded from.
    #[must_use]
    pub const fn code(self) -> u8 {
        self.code
    }

    /// The ship category of this ship type.
    #[must_use]
    pub const fn category(self) -> ShipCategory {
        self.category
    }

    /// The hazard category this ship type states: the second digit 1..=4
    /// of a wing-in-ground vessel, a high-speed craft, a passenger ship,
    /// a cargo ship, a tanker or another ship.
    ///
    /// `None` for every other code. A ship type states a hazard category
    /// or a ship subtype, never both.
    #[must_use]
    pub const fn hazard(self) -> Option<HazardCategory> {
        if !matches!(
            self.category,
            ShipCategory::WingInGround
                | ShipCategory::HighSpeedCraft
                | ShipCategory::Passenger
                | ShipCategory::Cargo
                | ShipCategory::Tanker
                | ShipCategory::Other
        ) {
            return None;
        }
        match self.code % 10 {
            1 => Some(HazardCategory::X),
            2 => Some(HazardCategory::Y),
            3 => Some(HazardCategory::Z),
            4 => Some(HazardCategory::Os),
            _ => None,
        }
    }

    /// The ship subtype this ship type states: what the ship is within
    /// its ship category, such as an ice breaker among special purpose
    /// ships or a container ship among cargo ships.
    ///
    /// `None` for a code that states a hazard category, a code the
    /// table reserves, a code that says "all ships of this type" or "no
    /// additional information", and the codes 30..=39 and 50..=59, where
    /// the ship category says it all.
    #[must_use]
    pub const fn subtype(self) -> Option<ShipSubtype> {
        Some(match self.code {
            1 => ShipSubtype::ResearchVessel,
            2 => ShipSubtype::TrainingVessel,
            3 => ShipSubtype::GovernmentShip,
            4 => ShipSubtype::IceBreaker,
            5 => ShipSubtype::BuoyTender,
            6 => ShipSubtype::CableLayer,
            7 => ShipSubtype::PipeLayer,
            11 => ShipSubtype::Fpso,
            12 => ShipSubtype::FishFactoryShip,
            13 => ShipSubtype::FishFarmSupportVessel,
            14 => ShipSubtype::OffshoreSupportVessel,
            17 => ShipSubtype::ConstructionVessel,
            18 => ShipSubtype::CrewBoat,
            45 => ShipSubtype::HighSpeedPassengerCraft,
            46 => ShipSubtype::HighSpeedRoRoShip,
            65 => ShipSubtype::CruiseShip,
            66 => ShipSubtype::Ferry,
            67 => ShipSubtype::ExcursionShip,
            75 => ShipSubtype::BulkCarrier,
            76 => ShipSubtype::ContainerShip,
            77 => ShipSubtype::RoRoCarrier,
            78 => ShipSubtype::LandingCraft,
            85 => ShipSubtype::NonHazardousCarrier,
            86 => ShipSubtype::TugAndTankBarge,
            _ => return None,
        })
    }
}

/// The ship category of a ship type: what the ship is, or what it is
/// engaged in (ITU-R M.1371-6 Table 51).
///
/// Where a group of ten codes has a code for "no additional
/// information" (first digits 0, 1, 2, 4, 6, 7, 8 and 9) the group is
/// one variant. Under first digits 3 and 5 each code is a variant,
/// except 56 and 57, which the table gives one meaning.
/// `#[non_exhaustive]` because a future edition may add a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShipCategory {
    /// 1..=9 — special purpose ship.
    SpecialPurpose,
    /// 10..=19 — support vessel.
    Support,
    /// 20..=29 — wing-in-ground vessel (WIG).
    WingInGround,
    /// 30 — fishing vessel.
    Fishing,
    /// 31 — towing.
    Towing,
    /// 32 — towing, and the tow is longer than 200 m or wider than 25 m.
    TowingLarge,
    /// 33 — dredger.
    Dredging,
    /// 34 — diving vessel.
    Diving,
    /// 35 — warship or naval auxiliary.
    Military,
    /// 36 — sailing vessel.
    Sailing,
    /// 37 — pleasure motor craft.
    PleasureCraft,
    /// 38 — trawler.
    Trawler,
    /// 39 — patrol vessel.
    PatrolVessel,
    /// 40..=49 — high-speed craft (HSC).
    HighSpeedCraft,
    /// 50 — pilot vessel.
    PilotVessel,
    /// 51 — search and rescue vessel.
    SearchAndRescue,
    /// 52 — tug.
    Tug,
    /// 53 — port or fish tender.
    PortTender,
    /// 54 — anti-pollution or firefighting responder.
    AntiPollution,
    /// 55 — law enforcement vessel.
    LawEnforcement,
    /// 56 and 57 — spare, for assignment to local vessels.
    LocalVessel,
    /// 58 — medical transport, as the 1949 Geneva Conventions and their
    /// Additional Protocols define it.
    MedicalTransport,
    /// 59 — ship of a state that is not party to an armed conflict.
    NonCombatant,
    /// 60..=69 — passenger ship.
    Passenger,
    /// 70..=79 — cargo ship.
    Cargo,
    /// 80..=89 — tanker.
    Tanker,
    /// 90..=99 — any other ship.
    Other,
}

/// The IMO hazard or pollutant category of the dangerous goods,
/// materials hazardous only in bulk, harmful substances or marine
/// pollutants a ship carries (ITU-R M.1371-6 Table 51, second digit
/// 1..=4).
///
/// Editions before M.1371-5 label the four A, B, C and D.
/// `#[non_exhaustive]` because a future edition may add a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HazardCategory {
    /// Second digit 1 — category X.
    X,
    /// Second digit 2 — category Y.
    Y,
    /// Second digit 3 — category Z.
    Z,
    /// Second digit 4 — category OS.
    Os,
}

/// The ship subtype of a ship type: what the ship is within its ship
/// category (ITU-R M.1371-6 Table 51).
///
/// Each variant is one code. `#[non_exhaustive]` because a future
/// edition may assign one of the reserved codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShipSubtype {
    /// 1 — science or research vessel.
    ResearchVessel,
    /// 2 — training vessel.
    TrainingVessel,
    /// 3 — ship owned or operated by a government.
    GovernmentShip,
    /// 4 — ice breaker.
    IceBreaker,
    /// 5 — buoy (aids to navigation) tender.
    BuoyTender,
    /// 6 — cable layer.
    CableLayer,
    /// 7 — pipe layer.
    PipeLayer,
    /// 11 — floating production, storage and offloading vessel (FPSO).
    Fpso,
    /// 12 — fish factory ship.
    FishFactoryShip,
    /// 13 — fish farm support vessel.
    FishFarmSupportVessel,
    /// 14 — offshore support vessel, and vessels like it.
    OffshoreSupportVessel,
    /// 17 — construction vessel.
    ConstructionVessel,
    /// 18 — crew boat.
    CrewBoat,
    /// 45 — high-speed craft carrying passengers.
    HighSpeedPassengerCraft,
    /// 46 — high-speed roll-on roll-off ship (vehicle or rail).
    HighSpeedRoRoShip,
    /// 65 — passenger cruise ship.
    CruiseShip,
    /// 66 — passenger ferry.
    Ferry,
    /// 67 — passenger excursion ship, such as a harbour cruise boat.
    ExcursionShip,
    /// 75 — bulk carrier.
    BulkCarrier,
    /// 76 — container ship.
    ContainerShip,
    /// 77 — roll-on roll-off carrier.
    RoRoCarrier,
    /// 78 — landing craft.
    LandingCraft,
    /// 85 — tanker that is a non-hazardous or non-pollutant carrier.
    NonHazardousCarrier,
    /// 86 — integrated or articulated tug and tank barge. The dimensions
    /// are those of the tug and the barge together.
    TugAndTankBarge,
}

/// Decode the 8-bit ship type field at the reader's current position:
/// 0 is not available, 1..=99 is a value, every other code is invalid
/// with the raw code.
pub(crate) fn read_ship_type(r: &mut BitReader<'_>) -> FieldState<ShipType> {
    coded(
        r.u(8),
        sentinel::SHIP_TYPE_NOT_AVAILABLE,
        ShipType::from_code,
    )
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_a_ship_type_exactly_from_1_to_99() {
        for code in 0..=u8::MAX {
            let in_the_table = matches!(code, 1..=99);
            assert_eq!(
                ShipType::from_code(code).map(ShipType::code),
                in_the_table.then_some(code),
                "code {code}"
            );
        }
    }

    #[test]
    fn every_code_has_the_ship_category_the_table_gives() {
        for (codes, category) in [
            (1u8..=9, ShipCategory::SpecialPurpose),
            (10..=19, ShipCategory::Support),
            (20..=29, ShipCategory::WingInGround),
            (30..=30, ShipCategory::Fishing),
            (31..=31, ShipCategory::Towing),
            (32..=32, ShipCategory::TowingLarge),
            (33..=33, ShipCategory::Dredging),
            (34..=34, ShipCategory::Diving),
            (35..=35, ShipCategory::Military),
            (36..=36, ShipCategory::Sailing),
            (37..=37, ShipCategory::PleasureCraft),
            (38..=38, ShipCategory::Trawler),
            (39..=39, ShipCategory::PatrolVessel),
            (40..=49, ShipCategory::HighSpeedCraft),
            (50..=50, ShipCategory::PilotVessel),
            (51..=51, ShipCategory::SearchAndRescue),
            (52..=52, ShipCategory::Tug),
            (53..=53, ShipCategory::PortTender),
            (54..=54, ShipCategory::AntiPollution),
            (55..=55, ShipCategory::LawEnforcement),
            (56..=57, ShipCategory::LocalVessel),
            (58..=58, ShipCategory::MedicalTransport),
            (59..=59, ShipCategory::NonCombatant),
            (60..=69, ShipCategory::Passenger),
            (70..=79, ShipCategory::Cargo),
            (80..=89, ShipCategory::Tanker),
            (90..=99, ShipCategory::Other),
        ] {
            for code in codes {
                let ship_type = ShipType::from_code(code).unwrap();
                assert_eq!(ship_type.category(), category, "code {code}");
            }
        }
    }

    #[test]
    fn a_reserved_code_keeps_the_ship_category_of_its_group() {
        for (code, category) in [
            (8, ShipCategory::SpecialPurpose),
            (10, ShipCategory::Support),
            (15, ShipCategory::Support),
            (16, ShipCategory::Support),
            (25, ShipCategory::WingInGround),
            (47, ShipCategory::HighSpeedCraft),
            (68, ShipCategory::Passenger),
            (87, ShipCategory::Tanker),
            (98, ShipCategory::Other),
        ] {
            let ship_type = ShipType::from_code(code).unwrap();
            assert_eq!(ship_type.category(), category, "code {code}");
            assert_eq!(ship_type.hazard(), None, "code {code}");
            assert_eq!(ship_type.subtype(), None, "code {code}");
            assert_eq!(ship_type.code(), code);
        }
    }

    #[test]
    fn second_digits_one_to_four_state_a_hazard_category() {
        for first_digit in [2u8, 4, 6, 7, 8, 9] {
            for (second_digit, hazard) in [
                (0, None),
                (1, Some(HazardCategory::X)),
                (2, Some(HazardCategory::Y)),
                (3, Some(HazardCategory::Z)),
                (4, Some(HazardCategory::Os)),
                (5, None),
                (6, None),
                (7, None),
                (8, None),
                (9, None),
            ] {
                let code = first_digit * 10 + second_digit;
                let ship_type = ShipType::from_code(code).unwrap();
                assert_eq!(ship_type.hazard(), hazard, "code {code}");
            }
        }
    }

    #[test]
    fn the_other_groups_state_no_hazard_category() {
        for code in (1u8..=19).chain(30..=39).chain(50..=59) {
            let ship_type = ShipType::from_code(code).unwrap();
            assert_eq!(ship_type.hazard(), None, "code {code}");
        }
    }

    #[test]
    fn every_code_has_the_ship_subtype_the_table_gives() {
        let subtypes = [
            (1u8, ShipSubtype::ResearchVessel),
            (2, ShipSubtype::TrainingVessel),
            (3, ShipSubtype::GovernmentShip),
            (4, ShipSubtype::IceBreaker),
            (5, ShipSubtype::BuoyTender),
            (6, ShipSubtype::CableLayer),
            (7, ShipSubtype::PipeLayer),
            (11, ShipSubtype::Fpso),
            (12, ShipSubtype::FishFactoryShip),
            (13, ShipSubtype::FishFarmSupportVessel),
            (14, ShipSubtype::OffshoreSupportVessel),
            (17, ShipSubtype::ConstructionVessel),
            (18, ShipSubtype::CrewBoat),
            (45, ShipSubtype::HighSpeedPassengerCraft),
            (46, ShipSubtype::HighSpeedRoRoShip),
            (65, ShipSubtype::CruiseShip),
            (66, ShipSubtype::Ferry),
            (67, ShipSubtype::ExcursionShip),
            (75, ShipSubtype::BulkCarrier),
            (76, ShipSubtype::ContainerShip),
            (77, ShipSubtype::RoRoCarrier),
            (78, ShipSubtype::LandingCraft),
            (85, ShipSubtype::NonHazardousCarrier),
            (86, ShipSubtype::TugAndTankBarge),
        ];
        for code in 1u8..=99 {
            let expected = subtypes
                .iter()
                .find(|(with_subtype, _)| *with_subtype == code)
                .map(|(_, subtype)| *subtype);
            let ship_type = ShipType::from_code(code).unwrap();
            assert_eq!(ship_type.subtype(), expected, "code {code}");
        }
    }

    #[test]
    fn no_ship_type_states_both_a_hazard_category_and_a_ship_subtype() {
        for code in 1u8..=99 {
            let ship_type = ShipType::from_code(code).unwrap();
            assert!(
                ship_type.hazard().is_none() || ship_type.subtype().is_none(),
                "code {code}"
            );
        }
    }
}
