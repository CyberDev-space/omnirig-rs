// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, RigSett.pas and Main.dfm
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The settings of one rig, as the settings window shows them and the
//! settings file keeps them.
//!
//! As in OmniRig, all but the rig type, the port and the two times are
//! positions in the lists of the window.

use crate::port::{FlowControl, Parity, StopBits};
use crate::profile::Profile;
use crate::rig::Rig;
use crate::rig_types::{NONE, RigTypes};

/// `Main.pas, TMainForm.ListBaudRates`.
pub const BAUD_RATES: [u32; 15] =
    [110, 300, 600, 1200, 2400, 4800, 9600, 14400, 19200, 38400, 56000, 57600, 115200, 128000, 256000];
pub const DATA_BITS: [&str; 4] = ["5", "6", "7", "8"];
pub const PARITIES: [&str; 5] = ["None", "Odd", "Even", "Mark", "Space"];
pub const STOP_BITS: [&str; 3] = ["1", "1.5", "2"];
pub const RTS_MODES: [&str; 3] = ["Low", "High", "Handshake"];
pub const DTR_MODES: [&str; 2] = ["Low", "High"];
/// The limits of the spin edits of the window.
pub const POLL_MS_RANGE: std::ops::RangeInclusive<i32> = 100..=2000;
pub const TIMEOUT_MS_RANGE: std::ops::RangeInclusive<i32> = 100..=4000;

/// `RigSett.pas, TRigSettings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RigSettings {
    /// The name of the rig type. OmniRig keeps the position in the list and
    /// writes the name to the file.
    pub rig_type: String,
    /// The name of the port. OmniRig keeps the number of a COM port.
    pub port: String,
    pub baud_rate: usize,
    pub data_bits: usize,
    pub parity: usize,
    pub stop_bits: usize,
    pub rts_mode: usize,
    pub dtr_mode: usize,
    pub poll_ms: i32,
    pub timeout_ms: i32,
}

impl Default for RigSettings {
    /// The defaults of `TRigSettings.FromIni`: 9600 baud, 8 data bits, no
    /// parity, 1 stop bit, RTS and DTR high.
    fn default() -> RigSettings {
        RigSettings {
            rig_type: NONE.to_string(),
            port: String::new(),
            baud_rate: 6,
            data_bits: 3,
            parity: 0,
            stop_bits: 0,
            rts_mode: 1,
            dtr_mode: 1,
            poll_ms: 500,
            timeout_ms: 4000,
        }
    }
}

/// `COM3` for 3: the port names of Windows.
fn com_name(number: i32) -> String {
    format!("COM{number}")
}

fn com_number(name: &str) -> Option<i32> {
    let digits = name.strip_prefix("COM")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { None } else { digits.parse().ok() }
}

impl RigSettings {
    /// `RigSett.pas, TRigSettings.FromIni`.
    ///
    /// A rig type that is not in the list becomes `NONE`. A position outside
    /// its list becomes the default; OmniRig fails on it later. `Port` is a
    /// COM port number in a file written by OmniRig and a name otherwise.
    pub fn from_ini(ini: &Profile, section: &str, rig_types: &RigTypes) -> RigSettings {
        let default = RigSettings::default();
        let index = |key: &str, default: usize, count: usize| {
            usize::try_from(ini.read_integer(section, key, default as i32))
                .ok()
                .filter(|i| *i < count)
                .unwrap_or(default)
        };
        let rig_name = ini.read_string(section, "RigType", NONE);
        let port = ini.read_string(section, "Port", "");
        RigSettings {
            rig_type: rig_types.find(&rig_name).map_or(NONE, |t| t.name.as_str()).to_string(),
            port: crate::delphi::str_to_int(&port).map_or(port, com_name),
            baud_rate: index("BaudRate", default.baud_rate, BAUD_RATES.len()),
            data_bits: index("DataBits", default.data_bits, DATA_BITS.len()),
            parity: index("Parity", default.parity, PARITIES.len()),
            stop_bits: index("StopBits", default.stop_bits, STOP_BITS.len()),
            rts_mode: index("RtsMode", default.rts_mode, RTS_MODES.len()),
            dtr_mode: index("DtrMode", default.dtr_mode, DTR_MODES.len()),
            poll_ms: ini.read_integer(section, "PollMs", default.poll_ms),
            timeout_ms: ini.read_integer(section, "TimeoutMs", default.timeout_ms),
        }
    }

    /// `RigSett.pas, TRigSettings.ToIni`.
    pub fn to_ini(&self, ini: &mut Profile, section: &str) {
        // erase the obsolete Flow entry
        ini.erase_section(section);

        ini.write_string(section, "RigType", &self.rig_type);
        match com_number(&self.port) {
            Some(number) => ini.write_integer(section, "Port", number),
            None => ini.write_string(section, "Port", &self.port),
        }
        ini.write_integer(section, "BaudRate", self.baud_rate as i32);
        ini.write_integer(section, "DataBits", self.data_bits as i32);
        ini.write_integer(section, "Parity", self.parity as i32);
        ini.write_integer(section, "StopBits", self.stop_bits as i32);
        ini.write_integer(section, "RtsMode", self.rts_mode as i32);
        ini.write_integer(section, "DtrMode", self.dtr_mode as i32);
        ini.write_integer(section, "PollMs", self.poll_ms);
        ini.write_integer(section, "TimeoutMs", self.timeout_ms);
    }

    /// `RigSett.pas, TRigSettings.FromRig`.
    pub fn from_rig(rig: &Rig) -> RigSettings {
        let config = &rig.port_config;
        RigSettings {
            rig_type: rig.rig_type().to_string(),
            port: config.name.clone(),
            baud_rate: BAUD_RATES.iter().position(|r| *r == config.baud_rate).unwrap_or(0),
            data_bits: (config.data_bits as usize).saturating_sub(5),
            parity: config.parity as usize,
            stop_bits: config.stop_bits as usize,
            rts_mode: config.rts_mode as usize,
            dtr_mode: config.dtr_mode as usize,
            poll_ms: rig.poll_ms,
            timeout_ms: rig.timeout_ms,
        }
    }

    /// `RigSett.pas, TRigSettings.ToRig`: stops the rig, changes it and
    /// starts it again.
    pub fn to_rig(&self, rig: &mut Rig, rig_types: &RigTypes) {
        const PARITY: [Parity; 5] = [Parity::None, Parity::Odd, Parity::Even, Parity::Mark, Parity::Space];
        const STOP: [StopBits; 3] = [StopBits::One, StopBits::OneAndHalf, StopBits::Two];
        const FLOW: [FlowControl; 3] = [FlowControl::Low, FlowControl::High, FlowControl::HandShake];

        rig.set_enabled(false);
        rig.set_rig_commands(rig_types.commands(&self.rig_type));
        rig.port_config.name = self.port.clone();
        rig.port_config.baud_rate = BAUD_RATES.get(self.baud_rate).copied().unwrap_or(9600);
        rig.port_config.data_bits = (self.data_bits + 5).clamp(5, 8) as u8;
        rig.port_config.parity = PARITY.get(self.parity).copied().unwrap_or_default();
        rig.port_config.stop_bits = STOP.get(self.stop_bits).copied().unwrap_or_default();
        rig.port_config.dtr_mode = FLOW.get(self.dtr_mode).copied().unwrap_or_default();
        rig.port_config.rts_mode = FLOW.get(self.rts_mode).copied().unwrap_or_default();
        rig.poll_ms = self.poll_ms;
        rig.timeout_ms = self.timeout_ms;
        rig.set_enabled(true);
    }

    /// `RigSett.pas, TRigSettings.Text`: one line for the debug log.
    pub fn text(&self) -> String {
        let item = |list: &[&str], index: usize| list.get(index).copied().unwrap_or("").to_string();
        format!(
            "Rig={}|Port={}|Baud={}|Data={}|Parity={}|Stop={}|RTS={}|Dtr={}|Poll={}|Timeout={}",
            self.rig_type,
            self.port,
            BAUD_RATES.get(self.baud_rate).map(u32::to_string).unwrap_or_default(),
            item(&DATA_BITS, self.data_bits),
            item(&PARITIES, self.parity),
            item(&STOP_BITS, self.stop_bits),
            item(&RTS_MODES, self.rts_mode),
            item(&DTR_MODES, self.dtr_mode),
            self.poll_ms,
            self.timeout_ms
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig_types() -> RigTypes {
        RigTypes::load(vec![("TS-2000".to_string(), b"[pmRx]\nCommand=(RX;)\n".to_vec())], &|_| {})
    }

    #[test]
    fn defaults_are_those_of_omnirig() {
        let sett = RigSettings::from_ini(&Profile::default(), "RIG1", &rig_types());
        assert_eq!(sett, RigSettings::default());
        assert_eq!(
            sett.text(),
            "Rig=NONE|Port=|Baud=9600|Data=8|Parity=None|Stop=1|RTS=High|Dtr=High|Poll=500|Timeout=4000"
        );
    }

    #[test]
    fn a_file_written_by_omnirig_is_read() {
        let ini = Profile::parse(
            "[RIG1]\nRigType=ts-2000\nPort=3\nBaudRate=9\nDataBits=3\nParity=0\nStopBits=2\nRtsMode=2\nDtrMode=0\nPollMs=250\nTimeoutMs=1000\n\
             [RIG2]\nRigType=IC-0000\nPort=/dev/ttyUSB0\nBaudRate=99\nParity=-1\nDtrMode=2\n",
        );
        let sett = RigSettings::from_ini(&ini, "RIG1", &rig_types());
        assert_eq!(
            sett.text(),
            "Rig=TS-2000|Port=COM3|Baud=38400|Data=8|Parity=None|Stop=2|RTS=Handshake|Dtr=Low|Poll=250|Timeout=1000"
        );
        // an unknown rig and positions outside the lists
        let sett = RigSettings::from_ini(&ini, "RIG2", &rig_types());
        assert_eq!(
            sett.text(),
            "Rig=NONE|Port=/dev/ttyUSB0|Baud=9600|Data=8|Parity=None|Stop=1|RTS=High|Dtr=High|Poll=500|Timeout=4000"
        );
    }

    #[test]
    fn writing_keeps_the_keys_of_omnirig() {
        let mut ini = Profile::parse("[RIG1]\nFlow=0\n[Debug]\nLog=1\n");
        let mut sett =
            RigSettings { rig_type: "TS-2000".to_string(), port: "COM7".to_string(), ..RigSettings::default() };
        sett.to_ini(&mut ini, "RIG1");
        assert_eq!(
            ini.keys("RIG1"),
            [
                "RigType",
                "Port",
                "BaudRate",
                "DataBits",
                "Parity",
                "StopBits",
                "RtsMode",
                "DtrMode",
                "PollMs",
                "TimeoutMs"
            ]
        );
        assert_eq!(ini.read_string("RIG1", "Port", ""), "7");
        assert_eq!(ini.read_integer("Debug", "Log", 0), 1);

        sett.port = "/dev/ttyACM0".to_string();
        sett.to_ini(&mut ini, "RIG1");
        assert_eq!(RigSettings::from_ini(&ini, "RIG1", &rig_types()), sett);
    }
}
