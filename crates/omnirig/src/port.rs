// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Lib/AlComPrt.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The serial port as the rig sees it.
//!
//! `TAlCommPort` is split in two. What depends on the operating system is
//! behind the [`Port`] trait. What OmniRig itself decides, when a reply is
//! complete and what the control lines are, is in `rig.rs`.

/// `Lib/AlComPrt.pas, TStopBits`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StopBits {
    #[default]
    One,
    OneAndHalf,
    Two,
}

/// `Lib/AlComPrt.pas, TParity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parity {
    #[default]
    None,
    Odd,
    Even,
    Mark,
    Space,
}

/// `Lib/AlComPrt.pas, TFlowControl`: what to do with the RTS or DTR line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlowControl {
    #[default]
    Low,
    High,
    HandShake,
}

/// `Lib/AlComPrt.pas, TRxBlockMode`: when received bytes make a reply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RxBlockMode {
    /// every byte that arrives
    #[default]
    Char,
    /// at least `RxBlockSize` bytes
    BlockSize,
    /// the bytes contain `RxBlockTerminator`
    Terminator,
}

/// The settings of a port: `Port` and the DCB of `TAlCommPort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortConfig {
    /// The name of the port: `COM3`, `/dev/ttyUSB0`. OmniRig has a number
    /// here because it runs only on Windows.
    pub name: String,
    pub baud_rate: u32,
    pub data_bits: u8,
    pub stop_bits: StopBits,
    pub parity: Parity,
    pub dtr_mode: FlowControl,
    pub rts_mode: FlowControl,
}

impl Default for PortConfig {
    /// `TAlCommPort.Create`.
    fn default() -> PortConfig {
        PortConfig {
            name: String::new(),
            baud_rate: 19200,
            data_bits: 8,
            stop_bits: StopBits::One,
            parity: Parity::None,
            dtr_mode: FlowControl::Low,
            rts_mode: FlowControl::Low,
        }
    }
}

/// The part of `TAlCommPort` that talks to the operating system.
///
/// Nothing here blocks: the rig asks for what has arrived and how much is
/// still to be sent each time it is polled.
pub trait Port: Send {
    /// `Open := true`: opens the port unless it is open. Returns whether it
    /// is open afterwards.
    fn open(&mut self, config: &PortConfig) -> bool;
    /// `Open := false`.
    fn close(&mut self);
    fn is_open(&self) -> bool;
    /// Why the port did not open the last time, in words for the user. Not
    /// in OmniRig, which says only that the port is not available.
    fn open_error(&self) -> Option<String> {
        None
    }
    /// `Send`: queues bytes for sending.
    fn send(&mut self, data: &[u8]);
    /// `TxQueue`: how many bytes are still to be sent.
    fn tx_queue(&mut self) -> usize;
    /// The bytes that have arrived since the last call.
    fn read(&mut self) -> Vec<u8>;
    /// `PurgeRx`: drops what has arrived and was not read.
    fn purge_rx(&mut self);
    /// `PurgeTx`: drops what was not sent yet.
    fn purge_tx(&mut self);
    /// `EscapeCommFunction(SETRTS / CLRRTS)`.
    fn set_rts(&mut self, value: bool);
    /// `EscapeCommFunction(SETDTR / CLRDTR)`.
    fn set_dtr(&mut self, value: bool);
    /// `GetCommModemStatus`, `MS_CTS_ON`.
    fn cts(&mut self) -> bool;
    /// `GetCommModemStatus`, `MS_DSR_ON`.
    fn dsr(&mut self) -> bool;
}
