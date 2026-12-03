// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Two rigs with their settings, and the thread that runs them in real time.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use omnirig::omni::lock;
use omnirig::testing::{KenwoodRadio, MockPort};
use omnirig::{OmniRig, Profile, RigEvent, RigParam, RigStatus, RigTypes, Runner};

fn rig_types() -> RigTypes {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rigs");
    RigTypes::load(RigTypes::read_dir(&dir), &|_| {})
}

/// Waits until the rigs are in the state that `done` asks for.
fn wait(omni_rig: &Mutex<OmniRig>, what: &str, done: impl Fn(&mut OmniRig) -> bool) {
    let start = Instant::now();
    while !done(&mut lock(omni_rig)) {
        assert!(start.elapsed() < Duration::from_secs(5), "timeout: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn settings_go_from_the_file_to_the_rigs_and_back() {
    let (port1, handle1) = MockPort::new();
    let (port2, handle2) = MockPort::new();
    let ini = Profile::parse(
        "[RIG1]\nRigType=TS-480\nPort=5\nBaudRate=8\nDataBits=3\nParity=0\nStopBits=2\nRtsMode=0\nDtrMode=1\nPollMs=300\nTimeoutMs=2000\n\
         [General]\nSetBothModes=1\n",
    );
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let logger: omnirig::Logger = Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_string()));
    let mut omni_rig = OmniRig::new(rig_types(), [port1, port2], &ini, Some(logger));

    assert!(omni_rig.set_both_modes);
    assert_eq!(omni_rig.rig1.rig_type(), "TS-480");
    assert_eq!(omni_rig.rig1.status(), RigStatus::NotResponding);
    assert_eq!((omni_rig.rig1.poll_ms, omni_rig.rig1.timeout_ms), (300, 2000));
    let config = handle1.state().config.clone().unwrap();
    assert_eq!((config.name.as_str(), config.baud_rate, config.data_bits), ("COM5", 19200, 8));
    assert_eq!(config.stop_bits, omnirig::StopBits::Two);
    assert_eq!((config.rts_mode, config.dtr_mode), (omnirig::FlowControl::Low, omnirig::FlowControl::High));
    // the second rig has no type: it does not open its port
    assert_eq!(omni_rig.rig2.status(), RigStatus::NotConfigured);
    assert!(handle2.state().config.is_none());
    assert_eq!(
        lines.lock().unwrap()[..3],
        [
            "RIG 1 settings: Rig=TS-480|Port=COM5|Baud=19200|Data=8|Parity=None|Stop=2|RTS=Low|Dtr=High|Poll=300|Timeout=2000",
            "RIG 2 settings: Rig=NONE|Port=|Baud=9600|Data=8|Parity=None|Stop=1|RTS=High|Dtr=High|Poll=500|Timeout=4000",
            "Starting RIG1",
        ]
    );

    // the window changes the second rig and OK is pressed
    omni_rig.sett2.rig_type = "IC-7300".to_string();
    omni_rig.sett2.port = "/dev/ttyUSB0".to_string();
    omni_rig.sett2.baud_rate = 12;
    omni_rig.apply_settings();
    assert_eq!(omni_rig.rig2.status(), RigStatus::NotResponding);
    assert_eq!(handle2.state().config.as_ref().unwrap().baud_rate, 115200);
    // the first rig was stopped and started again
    assert_eq!(omni_rig.rig1.take_events().iter().filter(|e| **e == RigEvent::StatusChange).count(), 3);

    let mut saved = Profile::parse("[Debug]\nLog=1\n");
    omni_rig.save_settings(&mut saved);
    assert_eq!(saved.read_string("RIG2", "RigType", ""), "IC-7300");
    assert_eq!(saved.read_string("RIG2", "Port", ""), "/dev/ttyUSB0");
    assert_eq!(saved.read_string("RIG1", "Port", ""), "5");
    assert_eq!(saved.read_integer("Debug", "Log", 0), 1);

    // the window is opened again: it shows what the rigs have
    omni_rig.sett1.poll_ms = 1;
    omni_rig.settings_from_rigs();
    assert_eq!(omni_rig.sett1.poll_ms, 300);
    assert_eq!(
        omni_rig.sett2.text(),
        "Rig=IC-7300|Port=/dev/ttyUSB0|Baud=115200|Data=8|Parity=None|Stop=1|RTS=High|Dtr=High|Poll=500|Timeout=4000"
    );
}

#[test]
fn the_runner_keeps_a_rig_in_step_with_its_radio() {
    let (port1, handle1) = MockPort::new();
    let (port2, _) = MockPort::new();
    let radio = Arc::new(Mutex::new(KenwoodRadio::default()));
    let answering = radio.clone();
    handle1.set_radio(move |data| answering.lock().unwrap().command(data));

    let ini = Profile::parse("[RIG1]\nRigType=TS-480\nPort=1\nPollMs=100\nTimeoutMs=1000\n");
    let omni_rig = Arc::new(Mutex::new(OmniRig::new(rig_types(), [port1, port2], &ini, None)));
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let runner =
        Runner::start(omni_rig.clone(), Some(Box::new(move |rig, event| sink.lock().unwrap().push((rig, event)))));

    wait(&omni_rig, "online", |o| o.rig1.status() == RigStatus::OnLine && o.rig1.freq_b() == 7_030_000);
    assert_eq!(lock(&omni_rig).rig1.get_rx_frequency(), 14_074_000);

    // a client sets the frequency and the mode
    lock(&omni_rig).rig1.set_freq_a(21_074_000);
    lock(&omni_rig).rig1.set_mode(RigParam::CwU);
    wait(&omni_rig, "frequency and mode set", |o| o.rig1.freq_a() == 21_074_000 && o.rig1.mode() == RigParam::CwU);
    assert_eq!(radio.lock().unwrap().mode, '3');

    // the operator turns the knob
    radio.lock().unwrap().freq_a = 21_074_500;
    wait(&omni_rig, "frequency read", |o| o.rig1.get_rx_frequency() == 21_074_500);

    // the radio is switched off, then on again
    handle1.state().radio = None;
    wait(&omni_rig, "offline", |o| o.rig1.status() == RigStatus::NotResponding);
    let answering = radio.clone();
    handle1.set_radio(move |data| answering.lock().unwrap().command(data));
    wait(&omni_rig, "online again", |o| o.rig1.status() == RigStatus::OnLine);

    drop(runner);
    let events = events.lock().unwrap();
    // the second rig only learned that it has no type
    assert_eq!(events.iter().filter(|(rig, _)| *rig == 2).collect::<Vec<_>>(), [&(2, RigEvent::RigTypeChange)]);
    // started, online, offline, online
    assert_eq!(events.iter().filter(|event| **event == (1, RigEvent::StatusChange)).count(), 4);
    assert!(events.iter().any(|(_, e)| matches!(e, RigEvent::ParamsChange(_))));
    // the events were handed over: none are left in the rig
    assert!(lock(&omni_rig).rig1.take_events().is_empty());
}
