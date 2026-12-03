// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, RigCmds.pas and CustRig.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Rig parameters, value formats and the rig status.

use std::fmt;

/// `RigCmds.pas, TRigParam`: something that a rig can report or be told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum RigParam {
    #[default]
    None,
    Freq,
    FreqA,
    FreqB,
    Pitch,
    RitOffset,
    Rit0,
    VfoAA,
    VfoAB,
    VfoBA,
    VfoBB,
    VfoA,
    VfoB,
    VfoEqual,
    VfoSwap,
    SplitOn,
    SplitOff,
    RitOn,
    RitOff,
    XitOn,
    XitOff,
    Rx,
    Tx,
    CwU,
    CwL,
    SsbU,
    SsbL,
    DigU,
    DigL,
    Am,
    Fm,
}

impl RigParam {
    /// All parameters in the order of the Pascal enumeration.
    pub const ALL: [RigParam; 31] = [
        RigParam::None,
        RigParam::Freq,
        RigParam::FreqA,
        RigParam::FreqB,
        RigParam::Pitch,
        RigParam::RitOffset,
        RigParam::Rit0,
        RigParam::VfoAA,
        RigParam::VfoAB,
        RigParam::VfoBA,
        RigParam::VfoBB,
        RigParam::VfoA,
        RigParam::VfoB,
        RigParam::VfoEqual,
        RigParam::VfoSwap,
        RigParam::SplitOn,
        RigParam::SplitOff,
        RigParam::RitOn,
        RigParam::RitOff,
        RigParam::XitOn,
        RigParam::XitOff,
        RigParam::Rx,
        RigParam::Tx,
        RigParam::CwU,
        RigParam::CwL,
        RigParam::SsbU,
        RigParam::SsbL,
        RigParam::DigU,
        RigParam::DigL,
        RigParam::Am,
        RigParam::Fm,
    ];

    const NAMES: [&'static str; 31] = [
        "pmNone",
        "pmFreq",
        "pmFreqA",
        "pmFreqB",
        "pmPitch",
        "pmRitOffset",
        "pmRit0",
        "pmVfoAA",
        "pmVfoAB",
        "pmVfoBA",
        "pmVfoBB",
        "pmVfoA",
        "pmVfoB",
        "pmVfoEqual",
        "pmVfoSwap",
        "pmSplitOn",
        "pmSplitOff",
        "pmRitOn",
        "pmRitOff",
        "pmXitOn",
        "pmXitOff",
        "pmRx",
        "pmTx",
        "pmCW_U",
        "pmCW_L",
        "pmSSB_U",
        "pmSSB_L",
        "pmDIG_U",
        "pmDIG_L",
        "pmAM",
        "pmFM",
    ];

    /// `RigCmds.pas, TRigCommands.ParamToStr`: the name used in rig files.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// `GetEnumValue(TypeInfo(TRigParam), S)`: case is ignored, and `pmNone`
    /// is a name like any other.
    pub fn from_name(name: &str) -> Option<RigParam> {
        Self::NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| Self::ALL[i])
    }

    /// `RigCmds.pas, ParamToInt`: the `PM_` constant of the COM interface,
    /// one bit per parameter. `RigParam::None` is `PM_UNKNOWN`, 1.
    pub fn to_int(self) -> i32 {
        1 << (self as u32)
    }

    /// `RigCmds.pas, IntToParam`: `RigParam::None` for anything that is not
    /// exactly one known bit.
    pub fn from_int(int: i32) -> RigParam {
        Self::ALL.into_iter().find(|p| p.to_int() == int).unwrap_or(RigParam::None)
    }

    pub fn is_in(self, set: RigParamSet) -> bool {
        set.contains(self)
    }
}

impl fmt::Display for RigParam {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `RigCmds.pas, TRigParamSet`. The bits are those of [`RigParam::to_int`].
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RigParamSet(u32);

impl RigParamSet {
    pub const EMPTY: RigParamSet = RigParamSet(0);
    /// `NumericParams = [pmFreq..pmRitOffset]`
    pub const NUMERIC: RigParamSet =
        RigParamSet::of(&[RigParam::Freq, RigParam::FreqA, RigParam::FreqB, RigParam::Pitch, RigParam::RitOffset]);
    /// `VfoParams = [pmVfoAA..pmVfoSwap]`
    pub const VFO: RigParamSet = RigParamSet::of(&[
        RigParam::VfoAA,
        RigParam::VfoAB,
        RigParam::VfoBA,
        RigParam::VfoBB,
        RigParam::VfoA,
        RigParam::VfoB,
        RigParam::VfoEqual,
        RigParam::VfoSwap,
    ]);
    pub const SPLIT: RigParamSet = RigParamSet::of(&[RigParam::SplitOn, RigParam::SplitOff]);
    pub const RIT_ON: RigParamSet = RigParamSet::of(&[RigParam::RitOn, RigParam::RitOff]);
    pub const XIT_ON: RigParamSet = RigParamSet::of(&[RigParam::XitOn, RigParam::XitOff]);
    pub const TX: RigParamSet = RigParamSet::of(&[RigParam::Rx, RigParam::Tx]);
    pub const MODE: RigParamSet = RigParamSet::of(&[
        RigParam::CwU,
        RigParam::CwL,
        RigParam::SsbU,
        RigParam::SsbL,
        RigParam::DigU,
        RigParam::DigL,
        RigParam::Am,
        RigParam::Fm,
    ]);

    pub const fn of(params: &[RigParam]) -> RigParamSet {
        let mut bits = 0;
        let mut i = 0;
        while i < params.len() {
            bits |= 1 << (params[i] as u32);
            i += 1;
        }
        RigParamSet(bits)
    }

    pub fn contains(self, param: RigParam) -> bool {
        self.0 & (1 << (param as u32)) != 0
    }

    /// True if every parameter of `other` is in this set.
    pub fn contains_all(self, other: RigParamSet) -> bool {
        other.0 & !self.0 == 0
    }

    pub fn insert(&mut self, param: RigParam) {
        self.0 |= 1 << (param as u32);
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The parameters of this set that are not in `other`.
    pub fn minus(self, other: RigParamSet) -> RigParamSet {
        RigParamSet(self.0 & !other.0)
    }

    /// `RigCmds.pas, ParamsToInt`: the set as the bit mask of the COM
    /// interface.
    pub fn to_int(self) -> i32 {
        self.0 as i32
    }

    pub fn iter(self) -> impl Iterator<Item = RigParam> {
        RigParam::ALL.into_iter().filter(move |p| self.contains(*p))
    }

    /// `RigCmds.pas, TRigCommands.ParamListToStr`.
    pub fn names(self) -> String {
        self.iter().map(RigParam::name).collect::<Vec<_>>().join(",")
    }
}

impl fmt::Debug for RigParamSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}]", self.names())
    }
}

/// `RigCmds.pas, TValueFormat`: how a number is written in a command or a
/// reply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ValueFormat {
    #[default]
    None,
    /// ASCII codes of decimal digits
    Text,
    /// integer, little endian
    BinL,
    /// integer, big endian
    BinB,
    /// BCD, little endian, unsigned
    BcdLU,
    /// BCD, little endian, the sign in the high byte (00 or FF)
    BcdLS,
    /// BCD, big endian, unsigned
    BcdBU,
    /// BCD, big endian, the sign in the high byte (00 or FF)
    BcdBS,
    /// big endian integer with the sign in the top bit
    Yaesu,
    /// megahertz with a decimal point, Icom marine radios
    DPIcom,
    /// text with `U` for plus and `D` for minus, Yaesu
    TextUD,
    /// text with leading spaces and a decimal point
    Float,
}

impl ValueFormat {
    const ALL: [ValueFormat; 12] = [
        ValueFormat::None,
        ValueFormat::Text,
        ValueFormat::BinL,
        ValueFormat::BinB,
        ValueFormat::BcdLU,
        ValueFormat::BcdLS,
        ValueFormat::BcdBU,
        ValueFormat::BcdBS,
        ValueFormat::Yaesu,
        ValueFormat::DPIcom,
        ValueFormat::TextUD,
        ValueFormat::Float,
    ];

    const NAMES: [&'static str; 12] = [
        "vfNone", "vfText", "vfBinL", "vfBinB", "vfBcdLU", "vfBcdLS", "vfBcdBU", "vfBcdBS", "vfYaesu", "vfDPIcom",
        "vfTextUD", "vfFloat",
    ];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// `GetEnumValue(TypeInfo(TValueFormat), S)`: case is ignored.
    pub fn from_name(name: &str) -> Option<ValueFormat> {
        Self::NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| Self::ALL[i])
    }
}

/// `CustRig.pas, TRigCtlStatus`. The numbers are the `ST_` constants of the
/// COM interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RigStatus {
    NotConfigured,
    Disabled,
    PortBusy,
    NotResponding,
    OnLine,
}

impl RigStatus {
    /// `CustRig.pas, TCustomRig.GetStatusStr`.
    pub fn as_str(self) -> &'static str {
        match self {
            RigStatus::NotConfigured => "Rig is not configured",
            RigStatus::Disabled => "Rig is disabled",
            RigStatus::PortBusy => "Port is not available",
            RigStatus::NotResponding => "Rig is not responding",
            RigStatus::OnLine => "On-line",
        }
    }
}

impl fmt::Display for RigStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_pascal_enumeration() {
        assert_eq!(RigParam::ALL.len(), 31);
        for (i, p) in RigParam::ALL.into_iter().enumerate() {
            assert_eq!(p as usize, i);
        }
        assert_eq!(RigParam::Freq.name(), "pmFreq");
        assert_eq!(RigParam::CwU.name(), "pmCW_U");
        assert_eq!(RigParam::Fm.name(), "pmFM");
        assert_eq!(RigParam::from_name("PMFREQA"), Some(RigParam::FreqA));
        assert_eq!(RigParam::from_name("pmssb_l"), Some(RigParam::SsbL));
        assert_eq!(RigParam::from_name("pmNone"), Some(RigParam::None));
        assert_eq!(RigParam::from_name("pmBogus"), None);
        assert_eq!(RigParam::from_name(""), None);
    }

    #[test]
    fn integers_are_the_pm_constants_of_the_com_interface() {
        // OmniRig_TLB.pas
        assert_eq!(RigParam::None.to_int(), 0x0000_0001); // PM_UNKNOWN
        assert_eq!(RigParam::Freq.to_int(), 0x0000_0002); // PM_FREQ
        assert_eq!(RigParam::FreqA.to_int(), 0x0000_0004); // PM_FREQA
        assert_eq!(RigParam::FreqB.to_int(), 0x0000_0008); // PM_FREQB
        assert_eq!(RigParam::Pitch.to_int(), 0x0000_0010); // PM_PITCH
        assert_eq!(RigParam::RitOffset.to_int(), 0x0000_0020); // PM_RITOFFSET
        assert_eq!(RigParam::Rit0.to_int(), 0x0000_0040); // PM_RIT0
        assert_eq!(RigParam::VfoAA.to_int(), 0x0000_0080); // PM_VFOAA
        assert_eq!(RigParam::VfoSwap.to_int(), 0x0000_4000); // PM_VFOSWAP
        assert_eq!(RigParam::SplitOn.to_int(), 0x0000_8000); // PM_SPLITON
        assert_eq!(RigParam::Tx.to_int(), 0x0040_0000); // PM_TX
        assert_eq!(RigParam::CwU.to_int(), 0x0080_0000); // PM_CW_U
        assert_eq!(RigParam::Fm.to_int(), 0x4000_0000); // PM_FM
        assert_eq!(RigParam::from_int(0x0000_0004), RigParam::FreqA);
        assert_eq!(RigParam::from_int(0x4000_0000), RigParam::Fm);
        assert_eq!(RigParam::from_int(6), RigParam::None);
        assert_eq!(RigParam::from_int(0), RigParam::None);
    }

    #[test]
    fn sets_match_the_pascal_constants() {
        assert_eq!(RigParamSet::NUMERIC.names(), "pmFreq,pmFreqA,pmFreqB,pmPitch,pmRitOffset");
        assert_eq!(RigParamSet::VFO.names(), "pmVfoAA,pmVfoAB,pmVfoBA,pmVfoBB,pmVfoA,pmVfoB,pmVfoEqual,pmVfoSwap");
        assert_eq!(RigParamSet::MODE.names(), "pmCW_U,pmCW_L,pmSSB_U,pmSSB_L,pmDIG_U,pmDIG_L,pmAM,pmFM");
        assert!(!RigParamSet::NUMERIC.contains(RigParam::Rit0));
        let mut set = RigParamSet::EMPTY;
        set.insert(RigParam::Freq);
        set.insert(RigParam::Fm);
        assert_eq!(set.to_int(), 0x4000_0002);
        assert!(RigParamSet::VFO.contains_all(RigParamSet::of(&[RigParam::VfoA, RigParam::VfoB])));
        assert!(!set.contains_all(RigParamSet::of(&[RigParam::Freq, RigParam::Am])));
        assert_eq!(RigParamSet::of(&[RigParam::Freq, RigParam::FreqA]).minus(set).names(), "pmFreqA");
    }

    #[test]
    fn value_formats_are_found_by_name() {
        assert_eq!(ValueFormat::from_name("vfBcdLU"), Some(ValueFormat::BcdLU));
        assert_eq!(ValueFormat::from_name("VFTEXT"), Some(ValueFormat::Text));
        assert_eq!(ValueFormat::from_name("vfNone"), Some(ValueFormat::None));
        assert_eq!(ValueFormat::from_name("vfBcdL"), None);
        assert_eq!(ValueFormat::from_name(" vfText"), None);
        assert_eq!(ValueFormat::Float.name(), "vfFloat");
    }

    #[test]
    fn status_numbers_and_texts() {
        assert_eq!(RigStatus::NotConfigured as u8, 0);
        assert_eq!(RigStatus::OnLine as u8, 4);
        assert_eq!(RigStatus::PortBusy.as_str(), "Port is not available");
    }
}
