// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The serial ports of the operating system behind [`Port`].
//!
//! This replaces the Win32 calls of `Lib/AlComPrt.pas`. The line settings
//! follow the DCB that `TAlCommPort` builds: no parity check on receive, RTS
//! and DTR low or high, and `HandShake` as RTS/CTS flow control.

use std::io::{ErrorKind, Read, Write};
use std::time::Duration;

use crate::port::{FlowControl, Parity, Port, PortConfig, StopBits};

/// A serial port of the operating system.
///
/// An error other than a timeout closes the port: the device was unplugged.
/// The rig then reports that the port is not available and tries to open it
/// again every 100 ms, so the exchange resumes when the device is back.
/// OmniRig keeps the dead handle until its settings are applied again.
#[derive(Default)]
pub struct SerialPort {
    port: Option<Box<dyn serialport::SerialPort>>,
    /// how long one byte takes to send
    byte_time: Duration,
}

impl SerialPort {
    pub fn new() -> SerialPort {
        SerialPort::default()
    }

    /// Runs `action` on the open port. A failure closes the port, unless it
    /// is a timeout.
    fn with<T>(
        &mut self,
        action: impl FnOnce(&mut Box<dyn serialport::SerialPort>) -> std::io::Result<T>,
    ) -> Option<T> {
        match action(self.port.as_mut()?) {
            Ok(value) => Some(value),
            Err(error) => {
                if !matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) {
                    self.close();
                }
                None
            }
        }
    }
}

/// The names of the serial ports of this computer, for the settings window.
///
/// On Linux the names in `/dev/serial/by-id` follow: they stay with the
/// device when it is plugged in again, as COM port numbers do on Windows.
pub fn port_names() -> Vec<String> {
    let mut names: Vec<String> =
        serialport::available_ports().unwrap_or_default().into_iter().map(|p| p.port_name).collect();
    names.sort();
    if cfg!(target_os = "linux")
        && let Ok(entries) = std::fs::read_dir("/dev/serial/by-id")
    {
        let mut by_id: Vec<String> = entries.flatten().map(|e| e.path().to_string_lossy().into_owned()).collect();
        by_id.sort();
        names.extend(by_id);
    }
    names
}

fn open(config: &PortConfig) -> Option<Box<dyn serialport::SerialPort>> {
    use serialport::{DataBits, FlowControl as Flow, Parity as Par, StopBits as Stop};

    let hand_shake = config.rts_mode == FlowControl::HandShake || config.dtr_mode == FlowControl::HandShake;
    let builder = serialport::new(config.name.as_str(), config.baud_rate)
        .data_bits(match config.data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        })
        // Mark and Space are set in `adjust`
        .parity(match config.parity {
            Parity::Odd => Par::Odd,
            Parity::Even => Par::Even,
            _ => Par::None,
        })
        // one and a half stop bits exist only for 5 data bits on a PC and not at all in POSIX
        .stop_bits(if config.stop_bits == StopBits::One { Stop::One } else { Stop::Two })
        .flow_control(if hand_shake { Flow::Hardware } else { Flow::None })
        .timeout(Duration::from_millis(100));
    let builder = match config.dtr_mode {
        FlowControl::Low => builder.dtr_on_open(false),
        FlowControl::High => builder.dtr_on_open(true),
        FlowControl::HandShake => builder.preserve_dtr_on_open(),
    };

    let mut port = builder.open_native().ok()?;
    if !adjust(&port, config.parity) {
        return None;
    }
    // a pseudo terminal has no control lines: the error is ignored
    match config.rts_mode {
        FlowControl::Low => drop(serialport::SerialPort::write_request_to_send(&mut port, false)),
        FlowControl::High => drop(serialport::SerialPort::write_request_to_send(&mut port, true)),
        FlowControl::HandShake => {}
    }
    Some(Box::new(port))
}

/// What the `serialport` crate cannot set: no parity check on receive, as in
/// OmniRig (`fParity` is 0 in its DCB), and the Mark and Space parities.
/// Returns false if the port cannot do what is asked.
#[cfg(unix)]
fn adjust(port: &serialport::TTYPort, parity: Parity) -> bool {
    use std::os::fd::AsRawFd;

    let fd = port.as_raw_fd();
    // SAFETY: `termios` is plain data that tcgetattr fills, and `fd` is the
    // open descriptor of `port`, which outlives both calls.
    unsafe {
        let mut termios: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut termios) != 0 {
            return false;
        }
        termios.c_iflag &= !libc::INPCK;
        match parity {
            Parity::None | Parity::Odd | Parity::Even => {}
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Parity::Mark => termios.c_cflag |= libc::PARENB | libc::CMSPAR | libc::PARODD,
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Parity::Space => termios.c_cflag = (termios.c_cflag | libc::PARENB | libc::CMSPAR) & !libc::PARODD,
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            Parity::Mark | Parity::Space => return false,
        }
        libc::tcsetattr(fd, libc::TCSANOW, &termios) == 0
    }
}

#[cfg(not(unix))]
fn adjust(_port: &serialport::COMPort, parity: Parity) -> bool {
    !matches!(parity, Parity::Mark | Parity::Space)
}

impl Port for SerialPort {
    fn open(&mut self, config: &PortConfig) -> bool {
        if self.port.is_none() {
            self.port = open(config);
            let parity_bits = u32::from(config.parity != Parity::None);
            let stop_bits = if config.stop_bits == StopBits::One { 1 } else { 2 };
            let bits = 1 + u32::from(config.data_bits) + parity_bits + stop_bits;
            self.byte_time = Duration::from_secs(1) * bits / config.baud_rate.max(1);
        }
        self.port.is_some()
    }

    fn close(&mut self) {
        if let Some(port) = self.port.take() {
            // as TAlCommPort.ClosePort: closing must not wait for bytes that cannot be sent
            let _ = port.clear(serialport::ClearBuffer::All);
        }
    }

    fn is_open(&self) -> bool {
        self.port.is_some()
    }

    fn send(&mut self, data: &[u8]) {
        // Where writing waits for the bytes to leave (Windows), give them the time they need
        let time = self.byte_time * data.len() as u32 + Duration::from_millis(100);
        self.with(|port| {
            port.set_timeout(time)?;
            port.write_all(data)
        });
    }

    fn tx_queue(&mut self) -> usize {
        self.port.as_ref().and_then(|port| port.bytes_to_write().ok()).unwrap_or(0) as usize
    }

    fn read(&mut self) -> Vec<u8> {
        self.with(|port| {
            let count = port.bytes_to_read()? as usize;
            let mut data = vec![0; count];
            if count > 0 {
                let read = port.read(&mut data)?;
                if read == 0 {
                    return Err(ErrorKind::UnexpectedEof.into());
                }
                data.truncate(read);
            }
            Ok(data)
        })
        .unwrap_or_default()
    }

    fn purge_rx(&mut self) {
        if let Some(port) = &self.port {
            let _ = port.clear(serialport::ClearBuffer::Input);
        }
    }

    fn purge_tx(&mut self) {
        if let Some(port) = &self.port {
            let _ = port.clear(serialport::ClearBuffer::Output);
        }
    }

    fn set_rts(&mut self, value: bool) {
        if let Some(port) = &mut self.port {
            let _ = port.write_request_to_send(value);
        }
    }

    fn set_dtr(&mut self, value: bool) {
        if let Some(port) = &mut self.port {
            let _ = port.write_data_terminal_ready(value);
        }
    }

    fn cts(&mut self) -> bool {
        self.port.as_mut().and_then(|port| port.read_clear_to_send().ok()).unwrap_or(false)
    }

    fn dsr(&mut self) -> bool {
        self.port.as_mut().and_then(|port| port.read_data_set_ready().ok()).unwrap_or(false)
    }
}
