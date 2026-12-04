// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, AutoRig.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! What a client asks of a rig: the methods of the COM object `RigX`.
//!
//! The properties of `RigX` are the getters and setters of [`Rig`]; here are
//! the methods that do more than pass a value on.

use crate::params::{RigParam, RigParamSet};
use crate::rig::Rig;

impl Rig {
    /// `AutoRig.pas, TRigX.Get_RigType`.
    pub fn rig_type(&self) -> &str {
        self.rig_commands().map_or("NONE", |c| c.rig_type.as_str())
    }

    /// `AutoRig.pas, TRigX.Get_ReadableParams`.
    pub fn readable_params(&self) -> RigParamSet {
        self.rig_commands().map_or(RigParamSet::EMPTY, |c| c.readable_params)
    }

    /// `AutoRig.pas, TRigX.Get_WriteableParams`.
    pub fn writeable_params(&self) -> RigParamSet {
        self.rig_commands().map_or(RigParamSet::EMPTY, |c| c.writeable_params)
    }

    /// `AutoRig.pas, TRigX.Set_Mode`. `set_both_modes` is the `SetBothModes`
    /// entry of the settings file.
    pub fn set_mode_x(&mut self, value: RigParam, set_both_modes: bool) {
        if set_both_modes {
            self.set_both_modes(value);
        } else {
            self.set_mode(value);
        }
    }

    /// `AutoRig.pas, TRigX.SetBothModes`: sets the mode of both VFOs, unless
    /// it is the mode set last and the rig has not reported another since.
    ///
    /// For a mode that the rig cannot set, or a value that is not a mode,
    /// OmniRig switches the VFOs back and forth and sets nothing; here
    /// nothing is sent.
    fn set_both_modes(&mut self, new_mode: RigParam) {
        self.log(&format!("RIG{} Entering SetMode", self.rig_number));

        let wr_params = self.writeable_params();
        if new_mode != self.last_written_mode && RigParamSet::MODE.contains(new_mode) && wr_params.contains(new_mode) {
            self.last_written_mode = new_mode;

            if wr_params.contains(RigParam::VfoSwap) {
                // the best way to set mode for both VFO's
                self.force_vfo(RigParam::VfoSwap);
                self.set_mode(new_mode);
                self.force_vfo(RigParam::VfoSwap);
                self.set_mode(new_mode);
            } else if wr_params.contains(RigParam::VfoB) {
                // changes VFO selection as a side effect
                self.force_vfo(RigParam::VfoB);
                self.set_mode(new_mode);
                self.force_vfo(RigParam::VfoA);
                self.set_mode(new_mode);
            } else if wr_params.contains(RigParam::VfoBB) {
                // changes VFO selection as a side effect
                self.force_vfo(RigParam::VfoBB);
                self.set_mode(new_mode);
                self.force_vfo(RigParam::VfoAA);
                self.set_mode(new_mode);
            } else if wr_params.contains(RigParam::VfoEqual) {
                // changes the frequency of the other VFO as a side effect
                self.set_mode(new_mode);
                self.force_vfo(RigParam::VfoEqual);
            } else {
                // for the radios without VFO selection
                self.set_mode(new_mode);
            }
        }

        self.log(&format!("RIG{} Leaving SetMode", self.rig_number));
    }

    /// `AutoRig.pas, TRigX.ClearRit`. OmniRig queues the command for a rig
    /// that is not enabled, too, where it waits for nothing.
    pub fn clear_rit(&mut self) {
        if self.enabled() {
            self.add_write_command(RigParam::Rit0, 0);
        }
    }

    /// `AutoRig.pas, TRigX.SetSimplexMode`: one frequency for receive and
    /// transmit, with split, RIT and XIT off.
    pub fn set_simplex_mode(&mut self, freq: i32) {
        if self.rig_commands().is_none() {
            return;
        }
        self.log(&format!("RIG{} Entering SetSimplexMode", self.rig_number));

        let wr_params = self.writeable_params();
        let has = |params: &[RigParam]| wr_params.contains_all(RigParamSet::of(params));

        if has(&[RigParam::FreqA, RigParam::VfoAA]) {
            self.force_vfo(RigParam::VfoAA);
            self.set_freq_a(freq);
        } else if has(&[RigParam::FreqA, RigParam::VfoA, RigParam::SplitOff]) {
            self.force_vfo(RigParam::VfoA);
            self.set_freq_a(freq);
        } else if has(&[RigParam::Freq, RigParam::VfoA, RigParam::VfoB]) {
            self.force_vfo(RigParam::VfoB);
            self.set_freq(freq);
            self.force_vfo(RigParam::VfoA);
            self.set_freq(freq);
        } else if has(&[RigParam::Freq, RigParam::VfoEqual]) {
            self.set_freq(freq);
            self.force_vfo(RigParam::VfoEqual);
        } else if has(&[RigParam::Freq, RigParam::VfoSwap]) {
            self.force_vfo(RigParam::VfoSwap);
            self.set_freq(freq);
            self.force_vfo(RigParam::VfoSwap);
            self.set_freq(freq);
        } else if freq_and_freq_b_only(wr_params) {
            // Added by RA6UAZ for Icom Marine Radio NMEA Command
            self.set_freq(freq);
            self.set_freq_b(freq);
        } else if has(&[RigParam::Freq]) {
            self.set_freq(freq);
        }

        if wr_params.contains(RigParam::SplitOff) {
            self.set_split(RigParam::SplitOff);
        }
        self.set_rit(RigParam::RitOff);
        self.set_xit(RigParam::XitOff);

        self.log(&format!("RIG{} Leaving SetSimplexMode", self.rig_number));
    }

    /// `AutoRig.pas, TRigX.SetSplitMode`: separate frequencies for receive
    /// and transmit, with RIT and XIT off.
    pub fn set_split_mode(&mut self, rx_freq: i32, tx_freq: i32) {
        if self.rig_commands().is_none() {
            return;
        }
        self.log(&format!("RIG{} Entering SetSplitMode", self.rig_number));

        let wr_params = self.writeable_params();
        let has = |params: &[RigParam]| wr_params.contains_all(RigParamSet::of(params));

        // set rx and tx frequencies and split
        if has(&[RigParam::FreqA, RigParam::FreqB, RigParam::VfoAB]) {
            // TS-570
            self.force_vfo(RigParam::VfoAB);
            self.set_freq_a(rx_freq);
            self.set_freq_b(tx_freq);
        } else if has(&[RigParam::Freq, RigParam::VfoEqual]) {
            // IC-746
            self.set_freq(tx_freq);
            self.force_vfo(RigParam::VfoEqual);
            self.set_freq(rx_freq);
        } else if has(&[RigParam::VfoB, RigParam::Freq, RigParam::VfoA]) {
            // FT-100D
            self.force_vfo(RigParam::VfoB);
            self.set_freq(tx_freq);
            self.force_vfo(RigParam::VfoA);
            self.set_freq(rx_freq);
        } else if has(&[RigParam::Freq, RigParam::VfoSwap]) {
            // FT-817 ?
            self.force_vfo(RigParam::VfoSwap);
            self.set_freq(tx_freq);
            self.force_vfo(RigParam::VfoSwap);
            self.set_freq(rx_freq);
        } else if has(&[RigParam::FreqA, RigParam::FreqB, RigParam::VfoA]) {
            // FT-1000 MP, IC-7610
            self.force_vfo(RigParam::VfoA);
            self.set_freq_a(rx_freq);
            self.set_freq_b(tx_freq);
        } else if freq_and_freq_b_only(wr_params) {
            // Added by RA6UAZ for Icom Marine Radio NMEA Command
            self.set_freq(rx_freq);
            self.set_freq_b(tx_freq);
        }

        if wr_params.contains(RigParam::SplitOn) {
            self.set_split(RigParam::SplitOn);
        }
        self.set_rit(RigParam::RitOff);
        self.set_xit(RigParam::XitOff);

        self.log(&format!("RIG{} Leaving SetSplitMode", self.rig_number));
    }

    /// `AutoRig.pas, TRigX.FrequencyOfTone`: the frequency on the air of an
    /// audio tone in the receiver.
    pub fn frequency_of_tone(&self, tone: i32) -> i32 {
        let mut result = tone;
        if matches!(self.mode(), RigParam::CwU | RigParam::CwL) {
            result = result.wrapping_sub(self.pitch());
        }
        if matches!(self.mode(), RigParam::CwL | RigParam::SsbL) {
            result = result.wrapping_neg();
        }
        result.wrapping_add(self.freq())
    }

    /// `AutoRig.pas, TRigX.GetRxFrequency`. Zero when it is not known.
    pub fn get_rx_frequency(&self) -> i32 {
        if self.rig_commands().is_none() {
            return 0;
        }
        self.log(&format!("RIG{} Entering GetRxFrequency", self.rig_number));

        let rd_params = self.readable_params();
        let mut result = if rd_params.contains(RigParam::FreqA)
            && matches!(self.vfo(), RigParam::VfoA | RigParam::VfoAA | RigParam::VfoAB)
        {
            self.freq_a()
        } else if rd_params.contains(RigParam::FreqB)
            && matches!(self.vfo(), RigParam::VfoB | RigParam::VfoBA | RigParam::VfoBB)
        {
            self.freq_b()
        } else if self.tx() != RigParam::Tx || self.split() != RigParam::SplitOn {
            self.freq()
        } else {
            0
        };

        // include RIT
        if self.rit() == RigParam::RitOn {
            result = result.wrapping_add(self.rit_offset());
        }

        self.log(&format!("RIG{} Leaving GetRxFrequency", self.rig_number));
        result
    }

    /// `AutoRig.pas, TRigX.GetTxFrequency`. Zero when it is not known.
    // the branches are kept as they are in Pascal
    #[allow(clippy::if_same_then_else)]
    pub fn get_tx_frequency(&self) -> i32 {
        if self.rig_commands().is_none() {
            return 0;
        }
        self.log(&format!("RIG{} Entering GetTxFrequency", self.rig_number));

        let rd_params = self.readable_params();
        let (vfo, split) = (self.vfo(), self.split());
        let mut result = if matches!(vfo, RigParam::VfoAA | RigParam::VfoBA) && rd_params.contains(RigParam::FreqA) {
            self.freq_a()
        } else if matches!(vfo, RigParam::VfoAB | RigParam::VfoBB) && rd_params.contains(RigParam::FreqB) {
            self.freq_b()
        } else if vfo == RigParam::VfoA && split == RigParam::SplitOff {
            self.freq_a()
        } else if vfo == RigParam::VfoA && split == RigParam::SplitOn {
            self.freq_b()
        } else if vfo == RigParam::VfoB && split == RigParam::SplitOff {
            self.freq_b()
        } else if vfo == RigParam::VfoB && split == RigParam::SplitOn {
            self.freq_a()
        } else if self.tx() == RigParam::Tx {
            self.freq()
        } else {
            0
        };

        // include XIT
        if self.xit() == RigParam::XitOn {
            result = result.wrapping_add(self.rit_offset());
        }

        self.log(&format!("RIG{} Leaving GetTxFrequency {}", self.rig_number, result));
        result
    }

    /// `AutoRig.pas, TRigX.Set_Split`.
    pub fn set_split_x(&mut self, value: RigParam) {
        self.log(&format!("RIG{} Entering SetSplit", self.rig_number));
        self.set_split(value);
        self.log(&format!("RIG{} Leaving SetSplit", self.rig_number));
    }

    /// `AutoRig.pas, TRigX.SendCustomCommand`.
    pub fn send_custom_command(&mut self, sender: usize, command: &[u8], reply_length: i32, reply_end: &[u8]) {
        self.add_custom_command(sender, command.to_vec(), reply_length, reply_end.to_vec());
    }
}

/// `([pmFreq, pmFreqA, pmFreqB] - WrParams) = [pmFreqA]`: the rig can set the
/// operating frequency and VFO B, but not VFO A.
fn freq_and_freq_b_only(wr_params: RigParamSet) -> bool {
    RigParamSet::of(&[RigParam::Freq, RigParam::FreqA, RigParam::FreqB]).minus(wr_params)
        == RigParamSet::of(&[RigParam::FreqA])
}
