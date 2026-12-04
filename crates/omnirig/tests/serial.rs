// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The serial port layer, with a pseudo terminal in place of the cable and a
//! thread in place of the radio.

#![cfg(all(unix, feature = "serial"))]

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use omnirig::serial::SerialPort;
use omnirig::testing::KenwoodRadio;
use omnirig::{Port, PortConfig, Rig, RigCommands, RigParam, RigStatus};
use serialport::SerialPort as _;

/// Runs the rig in real time until `done`.
fn run(rig: &mut Rig, start: Instant, what: &str, done: impl Fn(&Rig) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut next_tick = start.elapsed().as_millis() as u64;
    while !done(rig) {
        assert!(Instant::now() < deadline, "timeout: {what}");
        let now = start.elapsed().as_millis() as u64;
        rig.poll(now);
        if now >= next_tick {
            rig.timer_tick(now);
            next_tick = now + 100;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_rig_talks_to_a_radio_through_a_serial_port() {
    let (mut radio_side, rig_side) = serialport::TTYPort::pair().unwrap();
    let name = rig_side.name().unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let radio = std::thread::spawn(move || {
        let mut radio = KenwoodRadio::default();
        let mut pending = Vec::new();
        let mut buffer = [0u8; 256];
        while !stopped.load(Ordering::Relaxed) {
            // a timeout of the read is not an error here
            let count = radio_side.read(&mut buffer).unwrap_or(0);
            pending.extend_from_slice(&buffer[..count]);
            while let Some(end) = pending.iter().position(|b| *b == b';') {
                let command: Vec<u8> = pending.drain(..=end).collect();
                radio_side.write_all(&radio.command(&command)).unwrap();
            }
        }
        radio
    });

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rigs/TS-480.ini");
    let mut rig = Rig::new(1, Box::new(SerialPort::new()));
    rig.set_rig_commands(Some(Arc::new(RigCommands::from_file(&path).unwrap())));
    rig.port_config = PortConfig { name, baud_rate: 9600, ..PortConfig::default() };
    rig.poll_ms = 100;
    rig.timeout_ms = 1000;
    rig.set_enabled(true);
    assert_eq!(rig.status(), RigStatus::NotResponding);

    let start = Instant::now();
    run(&mut rig, start, "online", |rig| rig.status() == RigStatus::OnLine && rig.freq_b() == 7_030_000);
    assert_eq!((rig.freq(), rig.freq_a(), rig.mode()), (14_074_000, 14_074_000, RigParam::SsbU));

    rig.set_freq_a(21_074_000);
    rig.set_mode(RigParam::CwL);
    rig.set_rit(RigParam::RitOn);
    run(&mut rig, start, "values set and read back", |rig| {
        rig.freq_a() == 21_074_000 && rig.mode() == RigParam::CwL && rig.rit() == RigParam::RitOn
    });

    // the port is closed and can be opened again
    rig.set_enabled(false);
    assert_eq!(rig.status(), RigStatus::Disabled);
    rig.set_enabled(true);
    run(&mut rig, start, "online again", |rig| rig.status() == RigStatus::OnLine);
    rig.set_enabled(false);

    stop.store(true, Ordering::Relaxed);
    let radio = radio.join().unwrap();
    assert_eq!((radio.freq_a, radio.mode, radio.rit), (21_074_000, '7', true));
    drop(rig_side);
}

#[test]
fn a_port_that_does_not_exist_is_not_available() {
    let mut port = SerialPort::new();
    let config = PortConfig { name: "/dev/omnirig-no-such-port".to_string(), ..PortConfig::default() };
    assert!(!port.open(&config));
    assert!(!port.is_open());
    assert_eq!(port.open_error().unwrap(), "/dev/omnirig-no-such-port: No such file or directory");
    // nothing here fails on a closed port
    port.send(b"FA;");
    assert_eq!(port.tx_queue(), 0);
    assert!(port.read().is_empty());
    port.purge_rx();
    port.purge_tx();
    port.set_rts(true);
    port.set_dtr(true);
    assert!(!port.cts() && !port.dsr());
    port.close();
}

#[test]
fn a_port_in_use_is_named_as_such() {
    let (_radio_side, rig_side) = serialport::TTYPort::pair().unwrap();
    let config = PortConfig { name: rig_side.name().unwrap(), ..PortConfig::default() };
    let mut first = SerialPort::new();
    assert!(first.open(&config));
    assert_eq!(first.open_error(), None);

    let mut rig = Rig::new(2, Box::new(SerialPort::new()));
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rigs/TS-480.ini");
    rig.set_rig_commands(Some(Arc::new(RigCommands::from_file(&path).unwrap())));
    rig.port_config = config.clone();
    rig.set_enabled(true);
    assert_eq!(rig.status(), RigStatus::PortBusy);
    assert_eq!(rig.port_error(), Some(format!("{} is used by another program", config.name)));

    // and the words go when the port opens
    first.close();
    rig.timer_tick(100);
    assert_eq!(rig.status(), RigStatus::NotResponding);
    assert_eq!(rig.port_error(), None);
}

#[test]
fn a_port_whose_device_went_away_is_closed() {
    let (radio_side, rig_side) = serialport::TTYPort::pair().unwrap();
    let mut port = SerialPort::new();
    let config = PortConfig { name: rig_side.name().unwrap(), ..PortConfig::default() };
    drop(rig_side);
    assert!(port.open(&config));
    // the other end of the pseudo terminal is closed: the device is gone
    drop(radio_side);
    let deadline = Instant::now() + Duration::from_secs(2);
    while port.is_open() && Instant::now() < deadline {
        port.send(b"FA;");
        port.read();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!port.is_open());
}
