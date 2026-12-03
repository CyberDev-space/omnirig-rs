// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! A port without hardware, for tests of the rig and of programs that use
//! it.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::port::{Port, PortConfig};

/// What plays the radio: gets each block of bytes that the rig sends and
/// returns the bytes that come back.
pub type Radio = Box<dyn FnMut(&[u8]) -> Vec<u8> + Send>;

/// The state of a [`MockPort`], shared with the test through [`MockHandle`].
pub struct MockState {
    /// whether opening the port succeeds
    pub can_open: bool,
    pub open: bool,
    /// the settings the port was last opened with
    pub config: Option<PortConfig>,
    /// every block of bytes sent, oldest first
    pub sent: Vec<Vec<u8>>,
    /// bytes that the rig has not read yet
    pub incoming: Vec<u8>,
    /// what `tx_queue` reports: bytes that are still being sent
    pub tx_pending: usize,
    pub rx_purges: usize,
    pub tx_purges: usize,
    pub rts: bool,
    pub dtr: bool,
    pub cts: bool,
    pub dsr: bool,
    pub radio: Option<Radio>,
}

/// A [`Port`] that records what is sent and returns what the test supplies.
pub struct MockPort(Arc<Mutex<MockState>>);

/// The test's side of a [`MockPort`].
#[derive(Clone)]
pub struct MockHandle(Arc<Mutex<MockState>>);

impl MockPort {
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> (Box<dyn Port>, MockHandle) {
        let state = Arc::new(Mutex::new(MockState {
            can_open: true,
            open: false,
            config: None,
            sent: Vec::new(),
            incoming: Vec::new(),
            tx_pending: 0,
            rx_purges: 0,
            tx_purges: 0,
            rts: false,
            dtr: false,
            cts: false,
            dsr: false,
            radio: None,
        }));
        (Box::new(MockPort(state.clone())), MockHandle(state))
    }

    fn state(&self) -> MutexGuard<'_, MockState> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl MockHandle {
    pub fn state(&self) -> MutexGuard<'_, MockState> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Makes bytes arrive from the radio.
    pub fn reply(&self, data: &[u8]) {
        self.state().incoming.extend_from_slice(data);
    }

    /// The blocks sent since the last call.
    pub fn take_sent(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.state().sent)
    }

    /// Lets a function answer everything that is sent.
    pub fn set_radio(&self, radio: impl FnMut(&[u8]) -> Vec<u8> + Send + 'static) {
        self.state().radio = Some(Box::new(radio));
    }
}

impl Port for MockPort {
    fn open(&mut self, config: &PortConfig) -> bool {
        let mut state = self.state();
        if !state.open && state.can_open {
            state.open = true;
            state.config = Some(config.clone());
        }
        state.open
    }

    fn close(&mut self) {
        let mut state = self.state();
        state.open = false;
        state.incoming.clear();
    }

    fn is_open(&self) -> bool {
        self.state().open
    }

    fn send(&mut self, data: &[u8]) {
        let mut state = self.state();
        state.sent.push(data.to_vec());
        if let Some(mut radio) = state.radio.take() {
            let reply = radio(data);
            state.incoming.extend_from_slice(&reply);
            state.radio = Some(radio);
        }
    }

    fn tx_queue(&mut self) -> usize {
        self.state().tx_pending
    }

    fn read(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.state().incoming)
    }

    fn purge_rx(&mut self) {
        let mut state = self.state();
        state.rx_purges += 1;
        state.incoming.clear();
    }

    fn purge_tx(&mut self) {
        let mut state = self.state();
        state.tx_purges += 1;
        state.tx_pending = 0;
    }

    fn set_rts(&mut self, value: bool) {
        self.state().rts = value;
    }

    fn set_dtr(&mut self, value: bool) {
        self.state().dtr = value;
    }

    fn cts(&mut self) -> bool {
        self.state().cts
    }

    fn dsr(&mut self) -> bool {
        self.state().dsr
    }
}

/// A radio that answers the commands of `rigs/TS-480.ini`, to try the rig
/// and the programs around it without hardware.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KenwoodRadio {
    pub freq_a: i32,
    pub freq_b: i32,
    pub rit_offset: i32,
    pub rit: bool,
    pub xit: bool,
    pub tx: bool,
    /// the digit of the `MD` command: 1 LSB, 2 USB, 3 CW, 4 FM, 5 AM, 6 FSK, 7 CW-R, 9 FSK-R
    pub mode: char,
    /// the VFO of the receiver, 0 for A and 1 for B
    pub rx_vfo: u8,
    pub tx_vfo: u8,
}

impl Default for KenwoodRadio {
    fn default() -> KenwoodRadio {
        KenwoodRadio {
            freq_a: 14_074_000,
            freq_b: 7_030_000,
            rit_offset: 0,
            rit: false,
            xit: false,
            tx: false,
            mode: '2',
            rx_vfo: 0,
            tx_vfo: 0,
        }
    }
}

impl KenwoodRadio {
    /// Takes commands, each ended by `;`, and returns the answers.
    pub fn command(&mut self, data: &[u8]) -> Vec<u8> {
        let text = String::from_utf8_lossy(data);
        text.split_terminator(';').map(|command| self.one(command)).collect::<String>().into_bytes()
    }

    fn one(&mut self, command: &str) -> String {
        let (name, arg) = command.split_at(command.len().min(2));
        let number = arg.parse::<i32>().ok();
        match (name, arg) {
            ("AI", _) | ("RX", "") => self.tx = self.tx && name != "RX",
            ("TX", _) => self.tx = true,
            ("IF", "") => {
                let freq = if self.rx_vfo == 0 { self.freq_a } else { self.freq_b };
                let (rit, xit, tx, split) =
                    (self.rit as u8, self.xit as u8, self.tx as u8, (self.rx_vfo != self.tx_vfo) as u8);
                return format!(
                    "IF{freq:011}     {:+05}{rit}{xit}000{tx}{}{}0{split}0000;",
                    self.rit_offset, self.mode, self.rx_vfo
                );
            }
            ("FA", "") => return format!("FA{:011};", self.freq_a),
            ("FB", "") => return format!("FB{:011};", self.freq_b),
            ("ID", "") => return "ID020;".to_string(),
            ("FA", _) if number.is_some() => self.freq_a = number.unwrap_or_default(),
            ("FB", _) if number.is_some() => self.freq_b = number.unwrap_or_default(),
            ("FR", "0" | "1") => self.rx_vfo = (arg == "1") as u8,
            ("FT", "0" | "1") => self.tx_vfo = (arg == "1") as u8,
            ("RT", "0" | "1") => self.rit = arg == "1",
            ("XT", "0" | "1") => self.xit = arg == "1",
            ("RC", "") => self.rit_offset = 0,
            ("MD", _) if arg.len() == 1 => self.mode = arg.chars().next().unwrap_or('2'),
            _ => return "?;".to_string(),
        }
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kenwood_radio_answers_like_a_ts480() {
        let mut radio = KenwoodRadio::default();
        assert_eq!(radio.command(b"AI0;"), b"");
        assert_eq!(
            radio.command(b"IF;"),
            b"IF00014074000     +0000".iter().chain(b"00000020000000;").copied().collect::<Vec<u8>>()
        );
        assert_eq!(radio.command(b"FA00021074000;MD3;FR0;FT1;FA;"), b"FA00021074000;");
        // RIT on, transmitting, CW, receiving on VFO A, split
        let answer = radio.command(b"RT1;TX1;IF;");
        assert_eq!(answer, b"IF00021074000     +0000".iter().chain(b"10000130010000;").copied().collect::<Vec<u8>>());
        assert_eq!(answer.len(), 38);
        assert_eq!(radio.command(b"RX;XX;ID;"), b"?;ID020;");
        assert!(!radio.tx);
    }
}
