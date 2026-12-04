// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The exchange with the rig, against a port that the test controls. Time is
//! the number passed to `poll` and `timer_tick`, in milliseconds.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use omnirig::testing::{MockHandle, MockPort};
use omnirig::{FlowControl, Profile, Rig, RigCommands, RigEvent, RigParam, RigParamSet, RigStatus};

struct Fixture {
    rig: Rig,
    port: MockHandle,
    log: Arc<Mutex<Vec<String>>>,
}

impl Fixture {
    fn new(commands: RigCommands) -> Fixture {
        assert!(commands.log.is_empty(), "{:?}", commands.log);
        let (port, handle) = MockPort::new();
        let mut rig = Rig::new(1, port);
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = log.clone();
        rig.set_logger(Some(Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_string()))));
        rig.set_rig_commands(Some(Arc::new(commands)));
        Fixture { rig, port: handle, log }
    }

    fn ts480() -> Fixture {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rigs/TS-480.ini");
        Fixture::new(RigCommands::from_file(&path).unwrap())
    }

    fn inline(text: &str) -> Fixture {
        Fixture::new(RigCommands::from_profile("TEST", &Profile::parse(text)))
    }

    /// What was sent since the last call, as text.
    fn sent(&self) -> Vec<String> {
        self.port.take_sent().iter().map(|b| String::from_utf8_lossy(b).into_owned()).collect()
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.log.lock().unwrap())
    }

    /// Starts a TS-480 and answers its first round of status commands.
    fn ts480_online() -> Fixture {
        let mut f = Fixture::ts480();
        f.rig.set_enabled(true);
        f.rig.poll(0); // AI0;
        f.rig.poll(5); // IF;
        f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '2', '0', false));
        f.rig.poll(10); // FA;
        f.port.reply(b"FA00014074000;");
        f.rig.poll(15); // FB;
        f.port.reply(b"FB00007030000;");
        f.rig.poll(20);
        assert_eq!(f.sent(), ["AI0;", "IF;", "FA;", "FB;"]);
        assert_eq!(f.rig.status(), RigStatus::OnLine);
        f.rig.take_events();
        f.take_log();
        f
    }
}

/// The answer of a Kenwood TS-480 to `IF;`.
#[allow(clippy::too_many_arguments)]
fn kenwood_if(
    freq: i32,
    rit: i32,
    rit_on: bool,
    xit_on: bool,
    tx: bool,
    mode: char,
    vfo: char,
    split: bool,
) -> Vec<u8> {
    let text = format!(
        "IF{freq:011}     {rit:+05}{}{}000{}{mode}{vfo}0{}0000;",
        rit_on as u8, xit_on as u8, tx as u8, split as u8
    );
    assert_eq!(text.len(), 38);
    text.into_bytes()
}

fn params(list: &[RigParam]) -> i32 {
    RigParamSet::of(list).to_int()
}

#[test]
fn a_rig_without_a_description_is_not_configured() {
    let (port, _) = MockPort::new();
    let mut rig = Rig::new(1, port);
    assert_eq!(rig.status(), RigStatus::NotConfigured);
    assert_eq!(rig.rig_type(), "NONE");
    rig.set_enabled(true);
    assert!(!rig.enabled());
    assert!(rig.take_events().is_empty());
}

#[test]
fn starting_sends_the_init_commands_and_then_asks_for_the_status() {
    let mut f = Fixture::ts480();
    assert_eq!(f.rig.status(), RigStatus::Disabled);
    f.rig.set_enabled(true);
    assert_eq!(f.rig.status(), RigStatus::NotResponding);
    assert_eq!(f.rig.take_events(), [RigEvent::RigTypeChange, RigEvent::StatusChange]);
    assert_eq!(f.port.state().config.as_ref().unwrap().baud_rate, 19200);

    f.rig.poll(0);
    assert_eq!(f.sent(), ["AI0;"]);
    // the init command has no reply: the next one follows when it is sent
    f.rig.poll(5);
    assert_eq!(f.sent(), ["IF;"]);
    f.rig.poll(10);
    assert_eq!(f.sent(), [] as [&str; 0]);

    f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '2', '0', false));
    f.rig.poll(15);
    assert_eq!(f.sent(), ["FA;"]);
    assert_eq!(f.rig.status(), RigStatus::OnLine);
    assert_eq!(f.rig.freq(), 14_074_000);
    assert_eq!(f.rig.mode(), RigParam::SsbU);
    assert_eq!(f.rig.vfo(), RigParam::VfoAA);
    assert_eq!(f.rig.split(), RigParam::SplitOff);
    assert_eq!(f.rig.rit(), RigParam::RitOff);
    assert_eq!(f.rig.xit(), RigParam::XitOff);
    assert_eq!(f.rig.tx(), RigParam::Rx);
    assert_eq!(
        f.rig.take_events(),
        [
            RigEvent::ParamsChange(params(&[
                RigParam::Freq,
                RigParam::RitOff,
                RigParam::XitOff,
                RigParam::Rx,
                RigParam::SsbU,
                RigParam::VfoAA,
                RigParam::SplitOff
            ])),
            RigEvent::StatusChange
        ]
    );

    f.port.reply(b"FA00014074000;");
    f.rig.poll(20);
    f.port.reply(b"FB00007030000;");
    f.rig.poll(25);
    assert_eq!(f.sent(), ["FB;"]);
    assert_eq!((f.rig.freq_a(), f.rig.freq_b()), (14_074_000, 7_030_000));
    assert_eq!(
        f.rig.take_events(),
        [RigEvent::ParamsChange(params(&[RigParam::FreqA])), RigEvent::ParamsChange(params(&[RigParam::FreqB]))]
    );

    // nothing is left to do
    f.rig.poll(30);
    assert_eq!(f.sent(), [] as [&str; 0]);
}

#[test]
fn the_debug_log_has_the_lines_of_omnirig() {
    let mut f = Fixture::ts480();
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.rig.poll(5);
    f.rig.poll(10);
    f.port.reply(&kenwood_if(7_030_000, -50, true, false, false, '3', '0', false));
    f.rig.poll(15);
    assert_eq!(
        f.take_log(),
        [
            "Starting RIG1",
            "RIG1 sending init command: 4149303B",
            "RIG1 ComPort.Send called, 0 bytes in TX buffer",
            "RIG1 data sent, 0 bytes in TX buffer",
            "RIG1 sending status command: 49463B",
            "RIG1 ComPort.Send called, 0 bytes in TX buffer",
            "RIG1 data sent, 0 bytes in TX buffer",
            "RIG1 reply received: 4946303030303730333030303020202020202D3030353031303030303033303030303030303B",
            "RIG1 status changed: pmRitOffset = -50",
            "RIG1 status changed: pmFreq = 7030000",
            "RIG1 status changed: pmRitOn enabled",
            "RIG1 status changed: pmXitOff enabled",
            "RIG1 status changed: pmRx enabled",
            "RIG1 status changed: pmCW_U enabled",
            "RIG1 status changed: pmVfoAA enabled",
            "RIG1 status changed: pmSplitOff enabled",
            "RIG1 sending status command: 46413B",
            "RIG1 ComPort.Send called, 0 bytes in TX buffer",
        ]
    );
}

#[test]
fn a_reply_is_complete_when_its_end_arrives() {
    let mut f = Fixture::ts480();
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.rig.poll(5);
    let reply = kenwood_if(14_074_000, 0, false, false, false, '2', '0', false);
    f.port.reply(&reply[..20]);
    f.rig.poll(10);
    assert_eq!(f.rig.freq(), 0);
    f.port.reply(&reply[20..]);
    f.rig.poll(15);
    assert_eq!(f.rig.freq(), 14_074_000);
}

const ICOM: &str = "[STATUS1]\nCommand=FEFE94E0.03.FD\nReplyLength=17\n\
    Validate=FEFE94E003FD.FEFEE094.03.0000000000.FD\nValue1=11|5|vfBcdLU|1|0|pmFreq\n\
    [pmFreq]\nCommand=FEFE94E0.05.0000000000.FD\nValue=5|5|vfBcdLU|1|0\nReplyLength=17\n\
    Validate=FEFE94E0050000000000FD.FEFEE094FBFD\n";

#[test]
fn a_reply_of_a_known_length_is_complete_when_all_bytes_have_arrived() {
    let mut f = Fixture::inline(ICOM);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    assert_eq!(f.port.take_sent(), [[0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD]]);
    // the echo of the command, then the answer in two parts
    f.port.reply(&[0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD]);
    f.rig.poll(5);
    f.port.reply(&[0xFE, 0xFE, 0xE0, 0x94, 0x03, 0x00, 0x40]);
    f.rig.poll(10);
    assert_eq!(f.rig.freq(), 0);
    assert_eq!(f.rig.status(), RigStatus::NotResponding);
    f.port.reply(&[0x07, 0x14, 0x00, 0xFD]);
    f.rig.poll(15);
    assert_eq!(f.rig.freq(), 14_074_000);
    assert_eq!(f.rig.status(), RigStatus::OnLine);
}

#[test]
fn a_reply_that_fails_the_validation_is_not_used_and_the_rig_is_not_online() {
    let mut f = Fixture::inline(ICOM);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    // one byte too many
    f.port.reply(&[
        0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD, 0xFE, 0xFE, 0xE0, 0x94, 0x03, 0x00, 0x40, 0x07, 0x14, 0x00, 0xFD, 0xFD,
    ]);
    f.rig.poll(5);
    assert_eq!(f.rig.freq(), 0);
    // OmniRig reports the rig on-line
    assert_eq!(f.rig.status(), RigStatus::NotResponding);
    assert!(f.take_log().contains(&"{!}RIG1 reply validation failed".to_string()));
    assert_eq!(f.rig.take_events(), [RigEvent::RigTypeChange, RigEvent::StatusChange]);
}

#[test]
fn a_write_command_carries_the_value_and_its_reply_is_awaited() {
    let mut f = Fixture::inline(ICOM);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.take_sent();
    f.rig.set_freq(7_030_000);
    // the status command is in progress: the write command waits for its reply
    f.rig.poll(5);
    assert!(f.port.take_sent().is_empty());
    f.port
        .reply(&[0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD, 0xFE, 0xFE, 0xE0, 0x94, 0x03, 0x00, 0x40, 0x07, 0x14, 0x00, 0xFD]);
    f.rig.poll(10);
    assert_eq!(f.port.take_sent(), [[0xFE, 0xFE, 0x94, 0xE0, 0x05, 0x00, 0x00, 0x03, 0x07, 0x00, 0xFD]]);
    f.take_log();
    // a reply that says "no good" is logged and nothing else happens
    f.port
        .reply(&[0xFE, 0xFE, 0x94, 0xE0, 0x05, 0x00, 0x00, 0x03, 0x07, 0x00, 0xFD, 0xFE, 0xFE, 0xE0, 0x94, 0xFA, 0xFD]);
    f.rig.poll(15);
    let log = f.take_log();
    assert_eq!(log[0], "RIG1 data sent, 0 bytes in TX buffer");
    assert_eq!(log[2], "{!}RIG1 reply validation failed");
    assert_eq!(f.rig.status(), RigStatus::OnLine);
}

#[test]
fn a_command_without_a_reply_is_dropped_after_the_timeout() {
    let mut f = Fixture::ts480_online();
    f.rig.timeout_ms = 1000;
    f.rig.timer_tick(100); // status commands: IF; goes out
    assert_eq!(f.sent(), ["IF;"]);
    f.rig.poll(105);
    for t in (200..=1100).step_by(100) {
        f.rig.timer_tick(t);
    }
    // 105 + 1000 has not passed at 1100
    assert_eq!(f.rig.status(), RigStatus::OnLine);
    assert_eq!(f.sent(), [] as [&str; 0]);
    f.rig.last_written_mode = RigParam::CwU;
    f.rig.timer_tick(1200);
    assert_eq!(f.rig.status(), RigStatus::NotResponding);
    assert_eq!(f.rig.take_events(), [RigEvent::StatusChange]);
    assert_eq!(f.rig.last_written_mode, RigParam::None);
    // the next status command follows at once
    assert_eq!(f.sent(), ["FA;"]);
    let log = f.take_log();
    assert!(log.contains(&"RIG1 {!}recv timeout. RX Buffer: \"\"".to_string()), "{log:?}");
    // what the rig said before is kept
    assert_eq!(f.rig.freq(), 14_074_000);

    // an answer brings the rig back online
    f.rig.poll(1205);
    f.port.reply(b"FA00014074000;");
    f.rig.poll(1210);
    assert_eq!(f.rig.status(), RigStatus::OnLine);
    assert_eq!(f.rig.take_events(), [RigEvent::StatusChange]);
}

#[test]
fn a_partial_reply_is_logged_and_dropped_at_the_timeout() {
    let mut f = Fixture::ts480_online();
    f.rig.timeout_ms = 300;
    f.rig.timer_tick(100);
    f.rig.poll(105);
    f.port.reply(b"IF0001");
    f.rig.poll(110);
    let purges = f.port.state().rx_purges;
    f.rig.timer_tick(500);
    assert!(f.take_log().contains(&"RIG1 {!}recv timeout. RX Buffer: \"494630303031\"".to_string()));
    let purges_after = f.port.state().rx_purges;
    assert_eq!(purges_after, purges + 1);
}

#[test]
fn a_command_that_cannot_be_sent_is_sent_again_after_the_timeout() {
    let mut f = Fixture::ts480();
    f.rig.timeout_ms = 300;
    f.rig.set_enabled(true);
    f.port.state().tx_pending = 4;
    f.rig.poll(0);
    assert_eq!(f.sent(), ["AI0;"]);
    f.rig.poll(5);
    f.rig.timer_tick(100);
    f.rig.timer_tick(300);
    assert_eq!(f.sent(), [] as [&str; 0]);
    f.port.state().tx_pending = 4;
    f.rig.timer_tick(400);
    assert_eq!(f.sent(), ["AI0;"]);
    assert_eq!(f.port.state().tx_purges, 1);
    assert!(f.take_log().contains(&"RIG1 {!}send timeout, 4 bytes still in TX buffer".to_string()));
}

#[test]
fn a_reply_is_accepted_while_the_command_is_still_being_sent() {
    let mut f = Fixture::ts480();
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.rig.poll(5);
    assert_eq!(f.sent(), ["AI0;", "IF;"]);
    // some ports never report that the transmit buffer is empty
    f.port.state().tx_pending = 3;
    f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '2', '0', false));
    f.rig.poll(10);
    assert_eq!(f.rig.freq(), 14_074_000);
    assert!(f.take_log().contains(&"RIG1 3 bytes in TX buffer, accepting reply".to_string()));
}

#[test]
fn data_that_nobody_asked_for_is_logged_and_dropped() {
    let mut f = Fixture::ts480_online();
    f.port.reply(b"FA00021074000;");
    f.rig.poll(50);
    assert_eq!(f.rig.freq_a(), 14_074_000);
    assert_eq!(f.take_log(), ["RIG1 {!}unexpected data received: 464130303032313037343030303B"]);
}

#[test]
fn the_status_is_asked_again_after_the_poll_interval() {
    let mut f = Fixture::ts480_online();
    // the first tick after the start sets the time of the next poll
    f.rig.timer_tick(100);
    assert_eq!(f.sent(), ["IF;"]);
    assert_eq!(f.take_log()[0], "RIG1 Adding status commands to queue");
    f.rig.poll(105);
    f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '2', '0', false));
    f.rig.poll(110);
    f.port.reply(b"FA00014074000;");
    f.rig.poll(115);
    f.port.reply(b"FB00007030000;");
    f.rig.poll(120);
    assert_eq!(f.sent(), ["FA;", "FB;"]);
    // nothing changed: no events
    assert!(f.rig.take_events().is_empty());

    for t in [200, 300, 400, 500, 600] {
        f.rig.timer_tick(t);
        assert_eq!(f.sent(), [] as [&str; 0], "at {t}");
    }
    f.take_log();
    // 100 + 500 has passed
    f.rig.timer_tick(700);
    assert_eq!(f.sent(), ["IF;"]);
    // the rig is slow: the commands are still in the queue at the next poll time
    f.rig.timer_tick(1300);
    assert_eq!(f.take_log().last().unwrap(), "RIG1 Status commands already in queue");
}

#[test]
fn setting_a_value_sends_the_write_command_before_the_status_commands() {
    let mut f = Fixture::ts480_online();
    f.rig.timer_tick(100);
    assert_eq!(f.sent(), ["IF;"]);
    f.rig.set_freq_a(21_074_000);
    f.rig.set_mode(RigParam::CwU);
    f.rig.poll(105);
    f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '2', '0', false));
    f.rig.poll(110);
    f.rig.poll(115);
    f.rig.poll(120);
    assert_eq!(f.sent(), ["FA00021074000;", "MD3;", "FA;"]);
}

#[test]
fn a_value_that_the_rig_already_has_is_not_sent() {
    let mut f = Fixture::ts480_online();
    f.rig.set_freq_a(14_074_000);
    f.rig.set_freq_b(7_030_000);
    f.rig.set_vfo(RigParam::VfoAA);
    f.rig.set_rit(RigParam::RitOff);
    f.rig.set_xit(RigParam::XitOff);
    f.rig.set_rit_offset(0);
    f.rig.poll(50);
    assert_eq!(f.sent(), [] as [&str; 0]);

    // these are sent without looking at what the rig has
    f.rig.set_mode(RigParam::SsbU);
    f.rig.set_tx(RigParam::Rx);
    f.rig.force_vfo(RigParam::VfoAA);
    for t in [55, 60, 65, 70] {
        f.rig.poll(t);
    }
    assert_eq!(f.sent(), ["MD2;", "RX;", "FR0;FT0;"]);

    // wrong kinds of parameters are ignored
    f.rig.set_mode(RigParam::Tx);
    f.rig.set_tx(RigParam::CwU);
    f.rig.set_vfo(RigParam::RitOn);
    f.rig.set_rit(RigParam::XitOn);
    f.rig.set_xit(RigParam::RitOn);
    f.rig.set_split(RigParam::Rx);
    f.rig.poll(75);
    assert_eq!(f.sent(), [] as [&str; 0]);
}

#[test]
fn a_command_that_the_rig_does_not_have_is_logged() {
    let mut f = Fixture::ts480_online();
    f.rig.set_freq(14_000_000);
    f.rig.poll(50);
    assert_eq!(f.sent(), [] as [&str; 0]);
    assert_eq!(
        f.take_log(),
        ["RIG1 Generating Write command for pmFreq", "RIG1 {!}Write command not supported for pmFreq"]
    );
}

#[test]
fn a_disabled_rig_sends_nothing_and_keeps_what_it_knew() {
    let mut f = Fixture::ts480_online();
    f.rig.set_enabled(false);
    assert_eq!(f.rig.status(), RigStatus::Disabled);
    assert_eq!(f.rig.take_events(), [RigEvent::StatusChange]);
    assert!(!f.port.state().open);
    f.rig.set_freq_a(21_000_000);
    f.rig.set_mode(RigParam::CwU);
    f.rig.timer_tick(100);
    f.rig.poll(105);
    assert_eq!(f.sent(), [] as [&str; 0]);
    assert_eq!(f.rig.freq(), 14_074_000);
}

#[test]
fn split_falls_back_to_the_vfo_commands() {
    // the TS-480 description has no split commands
    let mut f = Fixture::ts480_online();
    f.rig.set_split(RigParam::SplitOn);
    f.rig.poll(50);
    assert_eq!(f.sent(), ["FR0;FT1;"]);
    // the rig reports split off: asking for it again does nothing
    f.rig.set_split(RigParam::SplitOff);
    f.rig.poll(55);
    assert_eq!(f.sent(), [] as [&str; 0]);
}

const WITH_SPLIT: &str = "[pmSplitOn]\nCommand=(FT1;)\n[pmSplitOff]\nCommand=(FT0;)\n\
    [pmVfoA]\nCommand=(FR0;)\n[pmVfoB]\nCommand=(FR1;)\n\
    [pmFreq]\nCommand=(FA...........;)\nValue=2|11|vfText|1|0\n\
    [pmPitch]\nCommand=(PT..;)\nValue=2|2|vfText|0.1|0\n\
    [STATUS1]\nCommand=(IF;)\nReplyEnd=(;)\nFlag1=(S0;)|pmSplitOff\nFlag2=(S1;)|pmSplitOn\nFlag3=(A.;)|pmVfoAA\nFlag4=(B.;)|pmVfoAB\n";

#[test]
fn split_uses_the_split_commands_when_the_rig_has_them() {
    let mut f = Fixture::inline(WITH_SPLIT);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.reply(b"S0;");
    f.rig.poll(5);
    assert_eq!(f.rig.split(), RigParam::SplitOff);
    f.sent();

    f.rig.set_split(RigParam::SplitOff);
    f.rig.poll(10);
    assert_eq!(f.sent(), [] as [&str; 0]);
    f.rig.set_split(RigParam::SplitOn);
    f.rig.poll(15);
    assert_eq!(f.sent(), ["FT1;"]);
}

#[test]
fn split_follows_from_the_vfo_when_the_rig_does_not_report_it() {
    let mut f = Fixture::inline(WITH_SPLIT);
    f.rig.set_enabled(true);
    assert_eq!(f.rig.split(), RigParam::None);
    f.rig.poll(0);
    f.port.reply(b"B.;");
    f.rig.poll(5);
    assert_eq!(f.rig.vfo(), RigParam::VfoAB);
    assert_eq!(f.rig.split(), RigParam::SplitOn);
}

#[test]
fn the_pitch_is_remembered_when_the_rig_cannot_report_it() {
    let mut f = Fixture::inline(WITH_SPLIT);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.reply(b"S0;");
    f.rig.poll(5);
    f.sent();
    f.rig.set_pitch(600);
    f.rig.poll(10);
    assert_eq!(f.sent(), ["PT60;"]);
    assert_eq!(f.rig.pitch(), 600);
}

#[test]
fn a_value_that_does_not_fit_the_command_is_not_sent() {
    let mut f = Fixture::inline(
        "[pmFreq]\nCommand=(FA........;)\nValue=2|8|vfText|1|0\n[pmFreqA]\nCommand=(FA......;)\nValue=2|6|vfFloat|1|0\n\
         [pmFreqB]\nCommand=FE00000000FD\nValue=1|4|vfBcdLU|1|0\n",
    );
    f.rig.set_enabled(true);
    f.rig.set_freq(144_000_000);
    f.rig.set_freq_a(14_074_000);
    f.rig.set_freq_b(-1);
    f.rig.poll(0);
    f.rig.poll(5);
    // OmniRig sends FA14400000; and, for the negative number in unsigned
    // BCD, zeros
    assert!(f.port.take_sent().is_empty());
    let log = f.take_log();
    for message in [
        "144000000 does not fit in 8 bytes of vfText",
        "vfFloat values cannot be written",
        "-1 does not fit in 4 bytes of vfBcdLU",
    ] {
        assert!(log.contains(&format!("RIG1 {{!}}Generating command: {message}")), "{log:?}");
    }
}

#[test]
fn a_custom_command_gets_its_reply_back() {
    let mut f = Fixture::ts480_online();
    f.rig.send_custom_command(7, b"ID;", 0, b";");
    f.rig.send_custom_command(8, b"PS1;", 0, b"");
    f.rig.send_custom_command(9, b"", 0, b";");
    f.rig.poll(50);
    assert_eq!(f.sent(), ["ID;"]);
    f.rig.poll(55);
    f.port.reply(b"ID020;");
    f.rig.poll(60);
    assert_eq!(f.sent(), ["PS1;"]);
    assert_eq!(
        f.rig.take_events(),
        [RigEvent::CustomReply { sender: 7, command: b"ID;".to_vec(), reply: b"ID020;".to_vec() }]
    );
    f.rig.poll(65);
    assert!(f.rig.take_events().is_empty());
    assert!(f.take_log().contains(&"RIG1 sending custom command: 5053313B".to_string()));
}

#[test]
fn a_flag_of_the_wrong_length_is_logged() {
    let mut f = Fixture::inline("[STATUS1]\nCommand=(IF;)\nReplyEnd=(;)\nFlag1=(A;)|pmRx\nFlag2=(B..;)|pmTx\n");
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.reply(b"A;");
    f.rig.poll(5);
    assert_eq!(f.rig.tx(), RigParam::Rx);
    assert!(f.take_log().contains(&"{!}RIG1: incorrect reply length".to_string()));
}

#[test]
fn a_bad_number_in_a_reply_is_skipped() {
    let mut f = Fixture::inline(
        "[STATUS1]\nCommand=(IF;)\nReplyEnd=(;)\nValue1=0|4|vfText|1|0|pmFreq\nValue2=4|4|vfText|1|0|pmFreqA\nValue3=8|4|vfText|1|0|pmFreqB\n",
    );
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.reply(b"0100xxxx0300;");
    f.rig.poll(5);
    assert_eq!((f.rig.freq(), f.rig.freq_a(), f.rig.freq_b()), (100, 0, 300));
    assert!(f.take_log().contains(&"RIG1: {!}invalid reply".to_string()));
    // too short for the third value
    f.rig.timer_tick(100);
    f.rig.poll(105);
    f.port.reply(b"0200;");
    f.rig.poll(110);
    assert_eq!((f.rig.freq(), f.rig.freq_a(), f.rig.freq_b()), (200, 0, 300));
}

#[test]
fn the_port_is_tried_again_until_it_opens() {
    let mut f = Fixture::ts480();
    f.port.state().can_open = false;
    f.rig.set_enabled(true);
    assert_eq!(f.rig.status(), RigStatus::PortBusy);
    assert_eq!(f.rig.status_str(), "Port is not available");
    assert!(f.take_log().contains(&"RIG1 {!} Unable to open port".to_string()));
    f.rig.timer_tick(100);
    f.rig.poll(105);
    assert_eq!(f.sent(), [] as [&str; 0]);

    f.port.state().can_open = true;
    f.rig.timer_tick(200);
    assert_eq!(f.rig.status(), RigStatus::NotResponding);
    assert_eq!(f.sent(), ["AI0;"]);
}

#[test]
fn simplex_and_split_on_a_ts480() {
    let mut f = Fixture::ts480_online();
    f.rig.set_simplex_mode(21_074_000);
    for t in [50, 55, 60] {
        f.rig.poll(t);
    }
    // RIT and XIT are off already
    assert_eq!(f.sent(), ["FR0;FT0;", "FA00021074000;"]);

    f.rig.set_split_mode(21_074_000, 21_076_000);
    for t in [65, 70, 75, 80] {
        f.rig.poll(t);
    }
    assert_eq!(f.sent(), ["FR0;FT1;", "FA00021074000;", "FB00021076000;"]);
    assert_eq!(
        f.take_log().iter().filter(|l| l.contains("tering") || l.contains("eaving")).collect::<Vec<_>>(),
        [
            "RIG1 Entering SetSimplexMode",
            "RIG1 Leaving SetSimplexMode",
            "RIG1 Entering SetSplitMode",
            "RIG1 Leaving SetSplitMode"
        ]
    );
}

#[test]
fn simplex_and_split_with_one_frequency_command() {
    let mut f = Fixture::inline(WITH_SPLIT);
    f.rig.set_enabled(true);
    f.rig.poll(0);
    f.port.reply(b"S0;");
    f.rig.poll(5);
    f.sent();

    // pmFreq, pmVfoA and pmVfoB: both VFOs get the frequency; split is off already
    f.rig.set_simplex_mode(7_030_000);
    for t in (10..40).step_by(5) {
        f.rig.poll(t);
    }
    assert_eq!(f.sent(), ["FR1;", "FA00007030000;", "FR0;", "FA00007030000;"]);

    f.rig.set_split_mode(7_030_000, 7_035_000);
    for t in (40..80).step_by(5) {
        f.rig.poll(t);
    }
    assert_eq!(f.sent(), ["FR1;", "FA00007035000;", "FR0;", "FA00007030000;", "FT1;"]);
}

#[test]
fn receive_and_transmit_frequencies() {
    let mut f = Fixture::ts480_online();
    // VFO A for both
    assert_eq!((f.rig.get_rx_frequency(), f.rig.get_tx_frequency()), (14_074_000, 14_074_000));

    // receive on A, transmit on B, RIT on
    f.rig.timer_tick(100);
    f.rig.poll(105);
    f.port.reply(&kenwood_if(14_074_000, 120, true, false, false, '2', '0', true));
    f.rig.poll(110);
    assert_eq!(f.rig.vfo(), RigParam::VfoAB);
    assert_eq!((f.rig.get_rx_frequency(), f.rig.get_tx_frequency()), (14_074_120, 7_030_000));

    // XIT moves the transmit frequency
    f.port.reply(b"FA00014074000;");
    f.rig.poll(115);
    f.port.reply(b"FB00007030000;");
    f.rig.poll(120);
    f.rig.timer_tick(700);
    f.rig.poll(705);
    f.port.reply(&kenwood_if(14_074_000, -50, false, true, false, '2', '0', true));
    f.rig.poll(710);
    assert_eq!((f.rig.get_rx_frequency(), f.rig.get_tx_frequency()), (14_074_000, 7_029_950));
}

#[test]
fn the_frequency_of_a_tone_depends_on_the_mode() {
    let mut f = Fixture::ts480_online();
    assert_eq!(f.rig.frequency_of_tone(1500), 14_075_500); // USB
    for (mode, expected) in [('1', 14_072_500), ('3', 14_074_900), ('7', 14_073_100), ('5', 14_075_500)] {
        f.rig.timer_tick(100);
        f.rig.poll(105);
        f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, mode, '0', false));
        f.rig.poll(110);
        f.rig.set_pitch(600);
        assert_eq!(f.rig.frequency_of_tone(1500), expected, "mode {mode}");
        f.rig.set_enabled(false);
        f.rig.set_enabled(true);
        f.rig.poll(200);
        f.rig.poll(205);
    }
}

#[test]
fn the_mode_of_both_vfos_is_set_once() {
    let mut f = Fixture::ts480_online();
    f.rig.set_mode_x(RigParam::CwU, true);
    for t in (50..80).step_by(5) {
        f.rig.poll(t);
    }
    // the TS-480 description has pmVfoBB and pmVfoAA
    assert_eq!(f.sent(), ["FR1;FT1;", "MD3;", "FR0;FT0;", "MD3;"]);
    assert_eq!(f.rig.last_written_mode, RigParam::CwU);

    f.rig.set_mode_x(RigParam::CwU, true);
    f.rig.poll(80);
    assert_eq!(f.sent(), [] as [&str; 0]);

    // the rig reports another mode: the next request is sent again
    f.rig.timer_tick(100);
    f.rig.poll(105);
    f.port.reply(&kenwood_if(14_074_000, 0, false, false, false, '1', '0', false));
    f.rig.poll(110);
    assert_eq!(f.rig.last_written_mode, RigParam::None);
    assert_eq!(f.sent(), ["IF;", "FA;"]);
    f.rig.set_mode_x(RigParam::CwU, false);
    // FA; is waiting for its reply: the write command goes out after it, before FB;
    f.port.reply(b"FA00014074000;");
    f.rig.poll(115);
    assert_eq!(f.sent(), ["MD3;"]);
    f.rig.poll(120);
    assert_eq!(f.sent(), ["FB;"]);
}

#[test]
fn clear_rit_needs_an_enabled_rig() {
    let mut f = Fixture::ts480_online();
    f.rig.clear_rit();
    f.rig.poll(50);
    assert_eq!(f.sent(), ["RC;"]);
    // OmniRig queues it for a rig that is not enabled as well
    f.rig.set_enabled(false);
    f.take_log();
    f.rig.clear_rit();
    assert!(f.take_log().is_empty());
}

#[test]
fn the_vfos_are_not_switched_for_a_mode_that_cannot_be_set() {
    // OmniRig sends FR1;FT1; and FR0;FT0; for each
    let mut f = Fixture::ts480_online();
    f.rig.set_mode_x(RigParam::None, true);
    f.rig.set_mode_x(RigParam::Freq, true);
    for t in (50..80).step_by(5) {
        f.rig.poll(t);
    }
    assert_eq!(f.sent(), [] as [&str; 0]);
}

#[test]
fn control_lines() {
    let mut f = Fixture::ts480();
    assert!(!f.rig.rts_bit() && !f.rig.dtr_bit());
    f.rig.set_rts_bit(true);
    f.rig.set_dtr_bit(true);
    assert!(f.rig.rts_bit() && f.rig.dtr_bit());
    assert!(f.port.state().rts && f.port.state().dtr);

    // a line that does the handshake is left alone
    f.rig.port_config.rts_mode = FlowControl::HandShake;
    f.rig.set_rts_bit(false);
    assert!(f.rig.rts_bit() && f.port.state().rts);

    f.port.state().cts = true;
    assert!(f.rig.cts_bit() && !f.rig.dsr_bit());
}
