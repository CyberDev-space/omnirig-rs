// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, CustRig.pas, RigObj.pas and Lib/AlComPrt.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! One rig: the exchange of commands and replies, and what is known about
//! the rig from the replies.
//!
//! `TCustomRig` and `TRig` are one class split over two files in Pascal and
//! one type here. The rig does not own a thread or a clock. Whoever owns it
//! calls [`Rig::poll`] every few milliseconds and [`Rig::timer_tick`] every
//! 100 ms with the current time in milliseconds; the Windows messages and
//! the port events of the original are handled in those two calls.

use std::sync::Arc;

use crate::bytes::{bytes_and, bytes_to_hex};
use crate::commands::{BitMask, RigCommand, RigCommands};
use crate::params::{RigParam, RigParamSet, RigStatus, ValueFormat};
use crate::port::{FlowControl, Port, PortConfig, RxBlockMode};
use crate::queue::{CommandKind, CommandQueue, ExchangePhase, QueueItem};
use crate::value::{format_value, unformat_value};

/// Where the lines of the debug log go.
pub type Logger = Arc<dyn Fn(&str) + Send + Sync>;

/// What the COM object of OmniRig tells its clients (`IOmniRigXEvents`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RigEvent {
    /// `RigTypeChange`: another rig description was selected.
    RigTypeChange,
    /// `StatusChange`: see [`Rig::status`].
    StatusChange,
    /// `ParamsChange`: the bit mask of the parameters that changed, as
    /// [`RigParamSet::to_int`] gives it.
    ParamsChange(i32),
    /// `CustomReply`: the reply to a custom command.
    CustomReply { sender: usize, command: Vec<u8>, reply: Vec<u8> },
}

/// `CustRig.pas, TCustomRig` and `RigObj.pas, TRig`.
pub struct Rig {
    pub rig_number: i32,
    pub poll_ms: i32,
    pub timeout_ms: i32,
    pub last_written_mode: RigParam,
    /// The settings of the port. They take effect when the port is opened.
    pub port_config: PortConfig,

    port: Box<dyn Port>,
    // the receiving side of TAlCommPort
    rx_buffer: Vec<u8>,
    rx_block_mode: RxBlockMode,
    rx_block_size: i32,
    rx_block_terminator: Vec<u8>,
    last_dtr_bit: bool,
    last_rts_bit: bool,

    enabled: bool,
    online: bool,
    rig_commands: Option<Arc<RigCommands>>,
    /// `None` is a time that has passed
    next_status_time: Option<u64>,
    /// `None` is `NEVER`
    deadline_time: Option<u64>,
    queue: CommandQueue,

    freq: i32,
    freq_a: i32,
    freq_b: i32,
    rit_offset: i32,
    pitch: i32,
    vfo: RigParam,
    split: RigParam,
    rit: RigParam,
    xit: RigParam,
    tx: RigParam,
    mode: RigParam,

    changed_params: RigParamSet,
    events: Vec<RigEvent>,
    logger: Option<Logger>,
}

impl Rig {
    /// `TCustomRig.Create`. The poll interval and the timeout start with the
    /// defaults of the settings, 500 and 4000 ms.
    pub fn new(rig_number: i32, port: Box<dyn Port>) -> Rig {
        Rig {
            rig_number,
            poll_ms: 500,
            timeout_ms: 4000,
            last_written_mode: RigParam::None,
            port_config: PortConfig::default(),
            port,
            rx_buffer: Vec::new(),
            rx_block_mode: RxBlockMode::Char,
            rx_block_size: 0,
            rx_block_terminator: Vec::new(),
            last_dtr_bit: false,
            last_rts_bit: false,
            enabled: false,
            online: false,
            rig_commands: None,
            next_status_time: None,
            deadline_time: None,
            queue: CommandQueue::default(),
            freq: 0,
            freq_a: 0,
            freq_b: 0,
            rit_offset: 0,
            pitch: 0,
            vfo: RigParam::None,
            split: RigParam::None,
            rit: RigParam::None,
            xit: RigParam::None,
            tx: RigParam::None,
            mode: RigParam::None,
            changed_params: RigParamSet::EMPTY,
            events: Vec::new(),
            logger: None,
        }
    }

    /// Sends the debug log of this rig somewhere (`MainForm.Log`).
    pub fn set_logger(&mut self, logger: Option<Logger>) {
        self.logger = logger;
    }

    pub(crate) fn log(&self, message: &str) {
        if let Some(logger) = &self.logger {
            logger(message);
        }
    }

    /// The events since the last call, oldest first.
    pub fn take_events(&mut self) -> Vec<RigEvent> {
        std::mem::take(&mut self.events)
    }

    //--------------------------------------------------------------------------
    //                                 status
    //--------------------------------------------------------------------------

    /// `CustRig.pas, TCustomRig.GetStatus`.
    pub fn status(&self) -> RigStatus {
        if self.rig_commands.is_none() {
            RigStatus::NotConfigured
        } else if !self.enabled {
            RigStatus::Disabled
        } else if !self.port.is_open() {
            RigStatus::PortBusy
        } else if !self.online {
            RigStatus::NotResponding
        } else {
            RigStatus::OnLine
        }
    }

    /// `CustRig.pas, TCustomRig.GetStatusStr`.
    pub fn status_str(&self) -> &'static str {
        self.status().as_str()
    }

    /// Why the port is not open, when it is not: not in OmniRig.
    pub fn port_error(&self) -> Option<String> {
        if self.port.is_open() { None } else { self.port.open_error() }
    }

    pub fn rig_commands(&self) -> Option<&Arc<RigCommands>> {
        self.rig_commands.as_ref()
    }

    /// `CustRig.pas, TCustomRig.SetRigCommands`.
    pub fn set_rig_commands(&mut self, value: Option<Arc<RigCommands>>) {
        self.rig_commands = value;
        self.events.push(RigEvent::RigTypeChange);
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// `CustRig.pas, TCustomRig.SetEnabled`.
    pub fn set_enabled(&mut self, value: bool) {
        if self.enabled == value {
            return;
        }
        // check for valid RigCommands
        if value && self.rig_commands.is_none() {
            return;
        }
        if value {
            self.start();
        } else {
            self.stop();
        }
        self.events.push(RigEvent::StatusChange);
        self.last_written_mode = RigParam::None;
    }

    //--------------------------------------------------------------------------
    //                                Comm port
    //--------------------------------------------------------------------------

    /// `CustRig.pas, TCustomRig.Start`. The first command goes out on the
    /// next [`Rig::poll`].
    fn start(&mut self) {
        let Some(commands) = self.rig_commands.clone() else {
            return;
        };
        self.log(&format!("Starting RIG{}", self.rig_number));

        self.enabled = true;
        self.queue.clear();
        self.queue.phase = ExchangePhase::Idle;
        self.deadline_time = None;

        self.add_commands(&commands.init_cmd, CommandKind::Init);
        self.add_commands(&commands.status_cmd, CommandKind::Status);
        if !self.port.open(&self.port_config) {
            let reason = self.port.open_error().map(|words| format!(": {words}")).unwrap_or_default();
            self.log(&format!("RIG{} {{!}} Unable to open port{reason}", self.rig_number));
        }
    }

    /// `CustRig.pas, TCustomRig.Stop`.
    fn stop(&mut self) {
        self.log(&format!("Stopping RIG{}", self.rig_number));
        self.enabled = false;
        self.online = false;
        self.queue.clear();
        self.queue.phase = ExchangePhase::Idle;
        self.port.close();
        self.rx_buffer.clear();
    }

    /// What the Windows message loop does for the rig between timer ticks:
    /// the port events `EV_TXEMPTY` and `EV_RXCHAR`, then `WM_TXQUEUE`.
    pub fn poll(&mut self, now: u64) {
        if self.port.is_open() && self.queue.phase == ExchangePhase::Sending && self.port.tx_queue() == 0 {
            self.sent_event(now);
        }
        if self.port.is_open() {
            let data = self.port.read();
            if !data.is_empty() {
                self.data_from_port(&data, now);
            }
        }
        self.check_queue(now);
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.DataFromPort`: collects the bytes and
    /// decides if they make a reply.
    fn data_from_port(&mut self, data: &[u8], now: u64) {
        self.rx_buffer.extend_from_slice(data);
        let fire = match self.rx_block_mode {
            RxBlockMode::BlockSize => self.rx_buffer.len() as i64 >= self.rx_block_size as i64,
            RxBlockMode::Terminator => {
                let terminator = &self.rx_block_terminator;
                !terminator.is_empty() && self.rx_buffer.windows(terminator.len()).any(|w| w == terminator.as_slice())
            }
            RxBlockMode::Char => true,
        };
        if fire {
            self.recv_event(now);
            self.rx_buffer.clear();
        }
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.PurgeRx`.
    fn purge_rx(&mut self) {
        self.port.purge_rx();
        self.rx_buffer.clear();
    }

    /// `CustRig.pas, TCustomRig.SentEvent`.
    fn sent_event(&mut self, now: u64) {
        let tx_queue = self.port.tx_queue();
        self.log(&format!("RIG{} data sent, {} bytes in TX buffer", self.rig_number, tx_queue));
        if tx_queue > 0 {
            return;
        }

        // are we here by mistake?
        if !self.port.is_open() || self.queue.phase != ExchangePhase::Sending {
            return;
        }
        let Some(current) = self.queue.current_cmd() else {
            return;
        };

        if current.needs_reply() {
            // prepare to receive reply
            self.queue.phase = ExchangePhase::Receiving;
            self.deadline_time = Some(now + self.timeout());
        } else {
            // send next cmd if queue not empty
            self.queue.delete_current();
            self.queue.phase = ExchangePhase::Idle;
            self.deadline_time = None;
            self.check_queue(now);
        }
    }

    /// `CustRig.pas, TCustomRig.RecvEvent`.
    ///
    /// OmniRig takes any reply as a sign that the rig is on-line; here it
    /// has to pass the validation of its command, so that a rig that answers
    /// with noise, at a wrong baud rate for one, is not reported on-line.
    fn recv_event(&mut self, now: u64) {
        let data = std::mem::take(&mut self.rx_buffer);
        self.purge_rx();

        // some COM ports do not send EV_TXEMPTY
        if self.queue.phase == ExchangePhase::Sending {
            self.queue.phase = ExchangePhase::Receiving;
            let tx_queue = self.port.tx_queue();
            self.log(&format!("RIG{} {} bytes in TX buffer, accepting reply", self.rig_number, tx_queue));
        }

        if self.queue.phase == ExchangePhase::Receiving {
            self.log(&format!("RIG{} reply received: {}", self.rig_number, bytes_to_hex(&data)));
        } else {
            self.log(&format!("RIG{} {{!}}unexpected data received: {}", self.rig_number, bytes_to_hex(&data)));
        }

        // are we in the right state?
        if !self.port.is_open() || self.queue.phase != ExchangePhase::Receiving {
            return;
        }
        let Some(current) = self.queue.current_cmd().cloned() else {
            return;
        };

        // process data
        let valid = match current.kind {
            CommandKind::Init => self.process_init_reply(current.number, &data),
            CommandKind::Write => self.process_write_reply(current.param, &data),
            CommandKind::Status => self.process_status_reply(current.number, &data),
            CommandKind::Custom => self.process_custom_reply(current.cust_sender, current.code, data),
        };

        // we are receiving data, therefore we are online
        if valid && !self.online {
            self.online = true;
            self.events.push(RigEvent::StatusChange);
        }

        // send next command if queue not empty
        self.queue.delete_current();
        self.queue.phase = ExchangePhase::Idle;
        self.deadline_time = None;
        self.check_queue(now);
    }

    fn timeout(&self) -> u64 {
        self.timeout_ms.max(0) as u64
    }

    //--------------------------------------------------------------------------
    //                                  queue
    //--------------------------------------------------------------------------

    /// `CustRig.pas, TCustomRig.CheckQueue`: sends the first command of the
    /// queue if nothing is in progress.
    pub fn check_queue(&mut self, now: u64) {
        if !self.port.is_open() || self.queue.phase != ExchangePhase::Idle {
            return;
        }
        let Some(current) = self.queue.current_cmd().cloned() else {
            return;
        };

        // anything in rx buffer?
        if !self.rx_buffer.is_empty() {
            self.log(&format!(
                "RIG{} {{!}}unexpected bytes in RX buffer: {}",
                self.rig_number,
                bytes_to_hex(&self.rx_buffer)
            ));
            self.purge_rx();
        }

        // prepare port for receiving reply
        self.rx_block_size = current.reply_length;
        self.rx_block_terminator = current.reply_end.clone();
        self.rx_block_mode = if !current.reply_end.is_empty() {
            RxBlockMode::Terminator
        } else if current.reply_length > 0 {
            RxBlockMode::BlockSize
        } else {
            RxBlockMode::Char
        };

        let kind = match current.kind {
            CommandKind::Init => "init",
            CommandKind::Write => current.param.name(),
            CommandKind::Status => "status",
            CommandKind::Custom => "custom",
        };
        self.log(&format!("RIG{} sending {} command: {}", self.rig_number, kind, bytes_to_hex(&current.code)));

        // send command
        self.queue.phase = ExchangePhase::Sending;
        self.deadline_time = Some(now + self.timeout());
        self.port.send(&current.code);

        let tx_queue = self.port.tx_queue();
        self.log(&format!("RIG{} ComPort.Send called, {} bytes in TX buffer", self.rig_number, tx_queue));
    }

    /// `CustRig.pas, TCustomRig.TimerTick`, called every 100 ms: reopens the
    /// port, asks for the status when it is time and handles timeouts.
    pub fn timer_tick(&mut self, now: u64) {
        if !self.enabled {
            return;
        }

        // try to open port
        if !self.port.is_open() {
            self.port.open(&self.port_config);
        }

        // refresh params
        if self.port.is_open() && self.next_status_time.is_none_or(|t| now > t) {
            if self.queue.has_status_commands() {
                self.log(&format!("RIG{} Status commands already in queue", self.rig_number));
            } else {
                self.log(&format!("RIG{} Adding status commands to queue", self.rig_number));
                if let Some(commands) = self.rig_commands.clone() {
                    self.add_commands(&commands.status_cmd, CommandKind::Status);
                }
            }
            self.next_status_time = Some(now + self.poll_ms.max(0) as u64);
        }

        // on-line timeout occurred
        if self.deadline_time.is_some_and(|t| now > t) {
            // switch off-line
            if self.online {
                self.online = false;
                self.events.push(RigEvent::StatusChange);
                self.last_written_mode = RigParam::None;
            }

            // cancel pending operation
            match self.queue.phase {
                ExchangePhase::Sending => {
                    let tx_queue = self.port.tx_queue();
                    self.log(&format!(
                        "RIG{} {{!}}send timeout, {} bytes still in TX buffer",
                        self.rig_number, tx_queue
                    ));
                    // do not send the remaining part
                    self.port.purge_tx();
                    // send the same cmd again
                    self.queue.phase = ExchangePhase::Idle;
                    self.deadline_time = None;
                }
                ExchangePhase::Receiving => {
                    self.log(&format!(
                        "RIG{} {{!}}recv timeout. RX Buffer: \"{}\"",
                        self.rig_number,
                        bytes_to_hex(&self.rx_buffer)
                    ));
                    // waste partial reply
                    self.purge_rx();
                    self.rx_block_mode = RxBlockMode::Char;
                    // consider current cmd unreplied
                    self.queue.delete_current();
                    // allow next cmd
                    self.queue.phase = ExchangePhase::Idle;
                    self.deadline_time = None;
                }
                ExchangePhase::Idle => {}
            }
        }

        self.check_queue(now);
    }

    //--------------------------------------------------------------------------
    //                          add command to queue
    //--------------------------------------------------------------------------

    /// `RigObj.pas, TRig.AddCommands`.
    fn add_commands(&mut self, commands: &[RigCommand], kind: CommandKind) {
        for (number, command) in commands.iter().enumerate() {
            let mut item = QueueItem::new(kind, command.code.clone(), command.reply_length, command.reply_end.clone());
            item.number = number;
            self.queue.add(item);
        }
    }

    /// `RigObj.pas, TRig.AddCustomCommand`: any bytes, with the reply sent
    /// back to `sender` as [`RigEvent::CustomReply`].
    pub fn add_custom_command(&mut self, sender: usize, code: Vec<u8>, reply_length: i32, reply_end: Vec<u8>) {
        if code.is_empty() {
            return;
        }
        let mut item = QueueItem::new(CommandKind::Custom, code, reply_length, reply_end);
        item.cust_sender = sender;
        self.queue.add(item);
    }

    /// `RigObj.pas, TRig.AddWriteCommand`.
    ///
    /// When the value cannot be put in the command, nothing is sent. In
    /// Pascal the exception handler at that point raises an exception of its
    /// own (the format string of its log line is malformed), which takes the
    /// same way out.
    pub fn add_write_command(&mut self, param: RigParam, value: i32) {
        self.log(&format!("RIG{} Generating Write command for {}", self.rig_number, param.name()));

        // is cmd supported?
        let Some(commands) = self.rig_commands.clone() else {
            return;
        };
        let cmd = commands.write_cmd(param);
        if cmd.code.is_empty() {
            self.log(&format!("RIG{} {{!}}Write command not supported for {}", self.rig_number, param.name()));
            return;
        }

        // generate cmd
        let mut new_code = cmd.code.clone();
        if cmd.value.format != ValueFormat::None {
            let formatted = format_value(value, &cmd.value).and_then(|bytes| {
                let start = usize::try_from(cmd.value.start).map_err(|_| "{!}Value too long")?;
                match new_code.get_mut(start..start + bytes.len()) {
                    Some(place) => {
                        place.copy_from_slice(&bytes);
                        Ok(())
                    }
                    None => Err("{!}Value too long".to_string()),
                }
            });
            if let Err(message) = formatted {
                self.log(&format!("RIG{} {{!}}Generating command: {}", self.rig_number, message));
                return;
            }
        }

        // add to queue
        let mut item = QueueItem::new(CommandKind::Write, new_code, cmd.reply_length, cmd.reply_end.clone());
        item.param = param;
        self.queue.add_before_status_commands(item);
    }

    //--------------------------------------------------------------------------
    //                           interpret reply
    //--------------------------------------------------------------------------

    /// `RigObj.pas, TRig.ValidateReply`.
    fn validate_reply(&self, data: &[u8], mask: &BitMask) -> bool {
        let result = mask.mask.is_empty()
            || (data.len() == mask.mask.len()
                && data.len() == mask.flags.len()
                && bytes_and(data, &mask.mask) == mask.flags);
        if !result {
            self.log(&format!("{{!}}RIG{} reply validation failed", self.rig_number));
        }
        result
    }

    /// `RigObj.pas, TRig.ProcessCustomReply`. Whether a reply is valid is
    /// for the client to decide.
    fn process_custom_reply(&mut self, sender: usize, code: Vec<u8>, data: Vec<u8>) -> bool {
        self.events.push(RigEvent::CustomReply { sender, command: code, reply: data });
        true
    }

    /// `RigObj.pas, TRig.ProcessInitReply`. A reply that does not pass the
    /// validation is logged and nothing else happens.
    fn process_init_reply(&mut self, number: usize, data: &[u8]) -> bool {
        self.rig_commands
            .as_ref()
            .and_then(|c| c.init_cmd.get(number))
            .is_some_and(|command| self.validate_reply(data, &command.validation))
    }

    /// `RigObj.pas, TRig.ProcessWriteReply`.
    fn process_write_reply(&mut self, param: RigParam, data: &[u8]) -> bool {
        self.rig_commands.as_ref().is_some_and(|c| self.validate_reply(data, &c.write_cmd(param).validation))
    }

    /// `RigObj.pas, TRig.ProcessStatusReply`. A value or a flag that cannot
    /// be read does not make the reply invalid.
    fn process_status_reply(&mut self, number: usize, data: &[u8]) -> bool {
        let Some(commands) = self.rig_commands.clone() else {
            return false;
        };
        let Some(cmd) = commands.status_cmd.get(number) else {
            return false;
        };

        // validate reply
        if !self.validate_reply(data, &cmd.validation) {
            return false;
        }

        // extract numeric values
        for value in &cmd.values {
            if let Ok(number) = unformat_value(self.rig_number, data, value, &mut |m| self.log(&m)) {
                self.store_value(value.param, number);
            }
        }

        // extract bit flags
        for flag in &cmd.flags {
            if data.len() != flag.mask.len() || data.len() != flag.flags.len() {
                self.log(&format!("{{!}}RIG{}: incorrect reply length", self.rig_number));
            } else if bytes_and(data, &flag.mask) == flag.flags {
                self.store_param(flag.param);
            }
        }

        // tell clients
        if !self.changed_params.is_empty() {
            self.events.push(RigEvent::ParamsChange(self.changed_params.to_int()));
        }
        self.changed_params = RigParamSet::EMPTY;
        true
    }

    //--------------------------------------------------------------------------
    //                         store extracted param
    //--------------------------------------------------------------------------

    /// `RigObj.pas, TRig.StoreParam(Param)`.
    fn store_param(&mut self, param: RigParam) {
        let place = if RigParamSet::VFO.contains(param) {
            &mut self.vfo
        } else if RigParamSet::SPLIT.contains(param) {
            &mut self.split
        } else if RigParamSet::RIT_ON.contains(param) {
            &mut self.rit
        } else if RigParamSet::XIT_ON.contains(param) {
            &mut self.xit
        } else if RigParamSet::TX.contains(param) {
            &mut self.tx
        } else if RigParamSet::MODE.contains(param) {
            &mut self.mode
        } else {
            return;
        };

        if param == *place {
            return;
        }
        *place = param;
        self.changed_params.insert(param);

        // unsolved problem:
        // there is no command to read the mode of the other VFO,
        // its change goes undetected.
        if RigParamSet::MODE.contains(param) && param != self.last_written_mode {
            self.last_written_mode = RigParam::None;
        }

        self.log(&format!("RIG{} status changed: {} enabled", self.rig_number, param.name()));
    }

    /// `RigObj.pas, TRig.StoreParam(Param, Value)`.
    fn store_value(&mut self, param: RigParam, value: i32) {
        let place = match param {
            RigParam::FreqA => &mut self.freq_a,
            RigParam::FreqB => &mut self.freq_b,
            RigParam::Freq => &mut self.freq,
            RigParam::Pitch => &mut self.pitch,
            RigParam::RitOffset => &mut self.rit_offset,
            _ => return,
        };

        if value == *place {
            return;
        }
        *place = value;
        self.changed_params.insert(param);

        self.log(&format!("RIG{} status changed: {} = {}", self.rig_number, param.name(), value));
    }

    //--------------------------------------------------------------------------
    //                               get param
    //--------------------------------------------------------------------------

    pub fn freq(&self) -> i32 {
        self.freq
    }

    pub fn freq_a(&self) -> i32 {
        self.freq_a
    }

    pub fn freq_b(&self) -> i32 {
        self.freq_b
    }

    pub fn pitch(&self) -> i32 {
        self.pitch
    }

    pub fn rit_offset(&self) -> i32 {
        self.rit_offset
    }

    pub fn vfo(&self) -> RigParam {
        self.vfo
    }

    /// `CustRig.pas, TCustomRig.GetSplit`: what the rig reports, or else what
    /// follows from the VFO selection.
    pub fn split(&self) -> RigParam {
        if self.split != RigParam::None {
            self.split
        } else if matches!(self.vfo, RigParam::VfoAA | RigParam::VfoBB) {
            RigParam::SplitOff
        } else if matches!(self.vfo, RigParam::VfoAB | RigParam::VfoBA) {
            RigParam::SplitOn
        } else {
            RigParam::None
        }
    }

    pub fn rit(&self) -> RigParam {
        self.rit
    }

    pub fn xit(&self) -> RigParam {
        self.xit
    }

    pub fn tx(&self) -> RigParam {
        self.tx
    }

    pub fn mode(&self) -> RigParam {
        self.mode
    }

    //--------------------------------------------------------------------------
    //                               set param
    //--------------------------------------------------------------------------

    /// `CustRig.pas, TCustomRig.SetFreq`.
    pub fn set_freq(&mut self, value: i32) {
        if self.enabled {
            self.add_write_command(RigParam::Freq, value);
        }
    }

    /// `CustRig.pas, TCustomRig.SetFreqA`.
    pub fn set_freq_a(&mut self, value: i32) {
        self.log("Entered SetFreqA");
        if self.enabled && value != self.freq_a {
            self.add_write_command(RigParam::FreqA, value);
        }
        self.log("Exiting SetFreqA");
    }

    /// `CustRig.pas, TCustomRig.SetFreqB`.
    pub fn set_freq_b(&mut self, value: i32) {
        if self.enabled && value != self.freq_b {
            self.add_write_command(RigParam::FreqB, value);
        }
    }

    /// `CustRig.pas, TCustomRig.SetMode`.
    pub fn set_mode(&mut self, value: RigParam) {
        if self.enabled && RigParamSet::MODE.contains(value) {
            self.add_write_command(value, 0);
        }
    }

    /// `CustRig.pas, TCustomRig.SetPitch`.
    pub fn set_pitch(&mut self, value: i32) {
        if !self.enabled {
            return;
        }
        self.add_write_command(RigParam::Pitch, value);
        // remember the pitch that we set if we cannot read it back from the rig
        if self.rig_commands.as_ref().is_some_and(|c| !c.readable_params.contains(RigParam::Pitch)) {
            self.pitch = value;
        }
    }

    /// `CustRig.pas, TCustomRig.SetRitOffset`.
    pub fn set_rit_offset(&mut self, value: i32) {
        if self.enabled && value != self.rit_offset {
            self.add_write_command(RigParam::RitOffset, value);
        }
    }

    /// `CustRig.pas, TCustomRig.SetRit`.
    pub fn set_rit(&mut self, value: RigParam) {
        if self.enabled && RigParamSet::RIT_ON.contains(value) && value != self.rit {
            self.add_write_command(value, 0);
        }
    }

    /// `CustRig.pas, TCustomRig.SetSplit`: with the split command of the rig,
    /// or else by selecting other VFOs.
    pub fn set_split(&mut self, value: RigParam) {
        if !(self.enabled && RigParamSet::SPLIT.contains(value)) {
            return;
        }

        let writeable = self.rig_commands.as_ref().is_some_and(|c| c.writeable_params.contains(value));
        if writeable && value != self.split() {
            self.add_write_command(value, 0);
        } else if value == RigParam::SplitOn {
            if self.vfo == RigParam::VfoAA {
                self.set_vfo(RigParam::VfoAB);
            } else if self.vfo == RigParam::VfoBB {
                self.set_vfo(RigParam::VfoBA);
            }
        } else if self.vfo == RigParam::VfoAB {
            self.set_vfo(RigParam::VfoAA);
        } else if self.vfo == RigParam::VfoBA {
            self.set_vfo(RigParam::VfoBB);
        }
    }

    /// `CustRig.pas, TCustomRig.SetTx`.
    pub fn set_tx(&mut self, value: RigParam) {
        if self.enabled && RigParamSet::TX.contains(value) {
            self.add_write_command(value, 0);
        }
    }

    /// `CustRig.pas, TCustomRig.SetVfo`.
    pub fn set_vfo(&mut self, value: RigParam) {
        if self.enabled && RigParamSet::VFO.contains(value) && value != self.vfo {
            self.add_write_command(value, 0);
        }
    }

    /// `CustRig.pas, TCustomRig.ForceVfo`: without looking at the VFO that
    /// the rig reported.
    pub fn force_vfo(&mut self, value: RigParam) {
        if self.enabled {
            self.add_write_command(value, 0);
        }
    }

    /// `CustRig.pas, TCustomRig.SetXit`.
    pub fn set_xit(&mut self, value: RigParam) {
        if self.enabled && RigParamSet::XIT_ON.contains(value) && value != self.xit {
            self.add_write_command(value, 0);
        }
    }

    //--------------------------------------------------------------------------
    //                             control bits
    //--------------------------------------------------------------------------

    /// `Lib/AlComPrt.pas, TAlCommPort.SetRtsBit`.
    pub fn set_rts_bit(&mut self, value: bool) {
        if self.port_config.rts_mode == FlowControl::HandShake {
            return;
        }
        self.port.set_rts(value);
        self.last_rts_bit = value;
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.SetDtrBit`.
    pub fn set_dtr_bit(&mut self, value: bool) {
        if self.port_config.dtr_mode == FlowControl::HandShake {
            return;
        }
        self.port.set_dtr(value);
        self.last_dtr_bit = value;
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.GetRtsBit`: what was set last with
    /// [`Rig::set_rts_bit`], not the state of the line.
    pub fn rts_bit(&self) -> bool {
        self.last_rts_bit
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.GetDtrBit`.
    pub fn dtr_bit(&self) -> bool {
        self.last_dtr_bit
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.GetCtsBit`.
    pub fn cts_bit(&mut self) -> bool {
        self.port.cts()
    }

    /// `Lib/AlComPrt.pas, TAlCommPort.GetDsrBit`.
    pub fn dsr_bit(&mut self) -> bool {
        self.port.dsr()
    }
}

impl Drop for Rig {
    /// `TCustomRig.Destroy`.
    fn drop(&mut self) {
        if self.enabled {
            self.stop();
        }
    }
}
