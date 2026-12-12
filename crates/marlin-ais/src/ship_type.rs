//! Ship type — the 8-bit field of Types 5, 19 and 24 Part B, per ITU-R
//! M.1371-5 Table 53.
//!
//! The table builds a code from two decimal digits. For a wing-in-ground
//! craft, a high-speed craft, a passenger ship, a cargo ship, a tanker
//! and the other ships the first digit gives the ship category and the
//! second can state a hazard category. Codes 30..=37 and 50..=59 are
//! assigned one by one.

use marlin_field::FieldState;

use crate::shared_types::{coded, sentinel};
use crate::BitReader;

/// A ship type: a Table 53 code that has a ship category.
///
/// The codes are 20..=37 and 40..=99. Code 0 is the not-available field
/// state, and a code the table gives no ship category (1..=19, 38, 39,
/// 100..=255) is the invalid field state with the raw code; neither is
/// a ship type.
///
/// A reserved second digit keeps its ship category: 85 is a tanker
/// whose hazard category is not stated (ADR-0015). Codes that share a
/// ship category differ through [`code`](Self::code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShipType {
    code: u8,
    category: ShipCategory,
}

impl ShipType {
    /// The ship type for a Table 53 code; `None` for the not-available
    /// code 0 and for a code the table gives no ship category.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        let category = match code {
            20..=29 => ShipCategory::WingInGround,
            30 => ShipCategory::Fishing,
            31 => ShipCategory::Towing,
            32 => ShipCategory::TowingLarge,
            33 => ShipCategory::Dredging,
            34 => ShipCategory::Diving,
            35 => ShipCategory::Military,
            36 => ShipCategory::Sailing,
            37 => ShipCategory::PleasureCraft,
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

    /// The Table 53 code this ship type was decoded from.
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
    /// of a wing-in-ground craft, a high-speed craft, a passenger ship,
    /// a cargo ship, a tanker or another ship.
    ///
    /// `None` for every other code: a second digit of 0 ("all ships of
    /// this type"), 5..=8 (reserved) or 9 ("no additional information"),
    /// and the codes 30..=37 and 50..=59, whose second digit is not a
    /// hazard category.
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
}

/// The ship category of a ship type: what the ship is, or what it is
/// engaged in (ITU-R M.1371-5 Table 53).
///
/// One variant per meaning the table gives: codes 31 and 32 differ in
/// meaning and are two variants, codes 56 and 57 share one and are one.
/// `#[non_exhaustive]` because a future edition may assign one of the
/// reserved codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ShipCategory {
    /// 20..=29 — wing-in-ground craft (WIG).
    WingInGround,
    /// 30 — fishing.
    Fishing,
    /// 31 — towing.
    Towing,
    /// 32 — towing, and the tow is longer than 200 m or wider than 25 m.
    TowingLarge,
    /// 33 — engaged in dredging or underwater operations.
    Dredging,
    /// 34 — engaged in diving operations.
    Diving,
    /// 35 — engaged in military operations.
    Military,
    /// 36 — sailing.
    Sailing,
    /// 37 — pleasure craft.
    PleasureCraft,
    /// 40..=49 — high-speed craft (HSC).
    HighSpeedCraft,
    /// 50 — pilot vessel.
    PilotVessel,
    /// 51 — search and rescue vessel.
    SearchAndRescue,
    /// 52 — tug.
    Tug,
    /// 53 — port tender.
    PortTender,
    /// 54 — vessel with anti-pollution facilities or equipment.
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

/// The IMO hazard or pollutant category of the dangerous goods, harmful
/// substances or marine pollutants a ship carries (ITU-R M.1371-5
/// Table 53, second digit 1..=4).
///
/// Editions before M.1371-5 label the four A, B, C and D.
/// `#[non_exhaustive]` because a future edition may assign one of the
/// reserved second digits 5..=8.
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

/// Decode the 8-bit ship type field at the reader's current position:
/// 0 is not available, a code with a ship category is a value, every
/// other code is invalid with the raw code.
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
    fn a_code_is_a_ship_type_exactly_when_the_table_gives_it_a_category() {
        for code in 0..=u8::MAX {
            let has_category = matches!(code, 20..=37 | 40..=99);
            assert_eq!(
                ShipType::from_code(code).map(ShipType::code),
                has_category.then_some(code),
                "code {code}"
            );
        }
    }

    #[test]
    fn every_code_has_the_ship_category_the_table_gives() {
        for (codes, category) in [
            (20u8..=29, ShipCategory::WingInGround),
            (30..=30, ShipCategory::Fishing),
            (31..=31, ShipCategory::Towing),
            (32..=32, ShipCategory::TowingLarge),
            (33..=33, ShipCategory::Dredging),
            (34..=34, ShipCategory::Diving),
            (35..=35, ShipCategory::Military),
            (36..=36, ShipCategory::Sailing),
            (37..=37, ShipCategory::PleasureCraft),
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
    fn a_reserved_second_digit_keeps_the_ship_category() {
        let ship_type = ShipType::from_code(85).unwrap();
        assert_eq!(ship_type.category(), ShipCategory::Tanker);
        assert_eq!(ship_type.hazard(), None);
        assert_eq!(ship_type.code(), 85);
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
    fn activities_and_special_craft_state_no_hazard_category() {
        for code in (30u8..=37).chain(50..=59) {
            let ship_type = ShipType::from_code(code).unwrap();
            assert_eq!(ship_type.hazard(), None, "code {code}");
        }
    }
}
