// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Every rig description of the `rigs` folder goes through the parser.

use std::path::PathBuf;

use omnirig::{RigCommands, RigParam, RigTypes, ValueFormat};

fn rigs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rigs")
}

fn load(name: &str) -> RigCommands {
    RigCommands::from_file(&rigs_dir().join(format!("{name}.ini"))).unwrap()
}

#[test]
fn every_description_loads_without_a_complaint() {
    let lines = std::sync::Mutex::new(Vec::new());
    let types = RigTypes::load(RigTypes::read_dir(&rigs_dir()), &|m| lines.lock().unwrap().push(m.to_string()));
    let lines = lines.into_inner().unwrap();
    // one line for each file: no errors
    assert!(lines.iter().all(|l| l.starts_with("Loading commands from")), "{lines:#?}");
    assert_eq!(lines.len(), 172);

    // NONE and the 172 files
    assert_eq!(types.len(), 173);
    assert_eq!(types.names().next(), Some("NONE"));
    let names: Vec<&str> = types.names().skip(1).collect();
    assert!(names.is_sorted(), "{names:?}");
    assert!(types.iter().skip(1).all(|t| t.commands.is_some()));
    for name in ["FT-817", "IC-7300", "Kenwood", "TS-2000", "Elecraft K3", "TenTec Orion", "SmartSDR"] {
        assert!(types.commands(name).is_some(), "{name}");
    }
}

/// With these descriptions the value of a write command always fits the
/// command, so [`omnirig::Rig::add_write_command`] never has to drop one.
#[test]
fn every_value_of_a_write_command_fits_the_command() {
    for rig_type in RigTypes::load(RigTypes::read_dir(&rigs_dir()), &|_| {}).iter().skip(1) {
        let commands = rig_type.commands.as_ref().unwrap();
        for param in RigParam::ALL {
            let cmd = commands.write_cmd(param);
            let value = &cmd.value;
            if cmd.code.is_empty() || value.format == ValueFormat::None {
                continue;
            }
            let place = format!("{} [{}]", rig_type.name, param.name());
            assert_ne!(value.format, ValueFormat::Float, "{place}");
            assert!(value.start >= 0 && value.len > 0, "{place}");
            assert!((value.start + value.len) as usize <= cmd.code.len(), "{place}");
        }
    }
}

#[test]
fn the_icom_7300_description() {
    let commands = load("IC-7300");
    assert_eq!(commands.rig_type, "IC-7300");
    assert_eq!(commands.init_cmd[0].code, [0xFE, 0xFE, 0x94, 0xE0, 0x1A, 0x05, 0x00, 0x75, 0x01, 0xFD]);
    assert_eq!(commands.init_cmd[0].reply_length, 16);

    let freq_a = commands.write_cmd(RigParam::FreqA);
    assert_eq!(freq_a.code, [0xFE, 0xFE, 0x94, 0xE0, 0x25, 0x00, 0, 0, 0, 0, 0, 0xFD]);
    assert_eq!((freq_a.value.start, freq_a.value.len, freq_a.value.format), (6, 5, ValueFormat::BcdLU));
    assert_eq!(freq_a.reply_length, 18);
    assert_eq!(commands.write_cmd(RigParam::CwU).code, [0xFE, 0xFE, 0x94, 0xE0, 0x06, 0x07, 0xFD]);

    let status = &commands.status_cmd[0];
    assert_eq!(status.code, [0xFE, 0xFE, 0x94, 0xE0, 0x25, 0x00, 0xFD]);
    assert_eq!(status.reply_length, 19);
    assert_eq!((status.values[0].start, status.values[0].len, status.values[0].param), (13, 5, RigParam::FreqA));
    // in a mask written in hex the zero bytes are the ones that may differ
    let x = 0xFF;
    assert_eq!(status.validation.mask, [x, x, x, x, x, 0, x, x, x, x, x, x, 0, 0, 0, 0, 0, 0, x]);
    assert_eq!(
        status.validation.flags,
        [0xFE, 0xFE, 0x94, 0xE0, 0x25, 0, 0xFD, 0xFE, 0xFE, 0xE0, 0x94, 0x25, 0, 0, 0, 0, 0, 0, 0xFD]
    );

    assert!(commands.readable_params.contains(RigParam::FreqA));
    assert!(commands.writeable_params.contains(RigParam::FreqA));
}

#[test]
fn the_ft_817_multiplier_does_not_lose_ten_hertz() {
    // OmniRig keeps the multiplier 0.1 in single precision and sends 43 21 00 01
    let commands = load("FT-817");
    let freq = commands.write_cmd(RigParam::Freq);
    assert_eq!((freq.value.format, freq.value.mult), (ValueFormat::BcdBU, 0.1));
    let bytes = omnirig::value::format_value(1, 432_100_000, &freq.value, &mut |_| {}).unwrap();
    assert_eq!(bytes, [0x43, 0x21, 0x00, 0x00]);
}

#[test]
fn a_description_in_utf_16_is_read() {
    let bytes = std::fs::read(rigs_dir().join("IC-9100.ini")).unwrap();
    assert_eq!(bytes[..2], [0xFF, 0xFE]);
    let commands = load("IC-9100");
    assert!(commands.log.is_empty());
    assert!(!commands.status_cmd.is_empty());
    assert!(commands.writeable_params.contains(RigParam::Freq) || commands.writeable_params.contains(RigParam::FreqA));
}
