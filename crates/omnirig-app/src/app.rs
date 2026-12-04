// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! What runs behind the window: the two rigs, and what the window, the tray
//! icon and the COM objects share.

// the icon in the notification area and COM, which only Windows has, use what is unused elsewhere
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};

use eframe::egui;
use omnirig::serial::SerialPort;
use omnirig::testing::{KenwoodRadio, MockPort};
use omnirig::{Logger, OmniRig, Port, RigEvent, Runner};

use crate::{config, rigs};

/// The version of OmniRig that this is a port of. The About page shows it,
/// and clients read it as `SoftwareVersion`.
pub const OMNIRIG_VERSION: (u16, u16) = (1, 20);

/// What the main thread is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// show the settings window, or bring it to the front
    Show,
    /// close the settings window
    Hide,
    /// end the program
    Exit,
}

pub struct Options {
    pub ini_path: PathBuf,
    /// a client program started this one
    pub automation: bool,
    /// the first rig talks to a simulated TS-480 and not to a serial port
    pub sim_radio: bool,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Shared {
    pub omni_rig: Arc<Mutex<OmniRig>>,
    pub ini_path: PathBuf,
    pub logger: Option<Logger>,
    /// `ComServer.StartMode = smAutomation`
    pub automation: bool,
    /// `MainForm.Visible`
    visible: AtomicBool,
    commands: Mutex<Sender<Command>>,
    /// the settings window while it is open: it is woken when something changes
    window: Mutex<Option<egui::Context>>,
    #[cfg(windows)]
    pub com: crate::com::Hub,
}

impl Shared {
    pub fn log(&self, message: &str) {
        if let Some(logger) = &self.logger {
            logger(message);
        }
    }

    pub fn send(&self, command: Command) {
        let _ = lock(&self.commands).send(command);
        self.wake();
    }

    fn wake(&self) {
        if let Some(window) = &*lock(&self.window) {
            window.request_repaint();
        }
    }

    pub fn set_window(&self, window: Option<egui::Context>) {
        *lock(&self.window) = window;
    }

    pub fn visible(&self) -> bool {
        self.visible.load(Ordering::SeqCst)
    }

    /// `AutoApp.pas, TOmniRigX.Set_DialogVisible`. The main thread shows or
    /// closes the window; a client that reads the property back at once gets
    /// what it has just set.
    pub fn request_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::SeqCst);
        self.send(if visible { Command::Show } else { Command::Hide });
    }

    /// `Main.pas, TMainForm.FormShow` and `FormHide`: the window has
    /// appeared or has gone.
    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::SeqCst);
        #[cfg(windows)]
        self.com.notify(crate::com::Event::VisibleChange);
    }

    /// What a rig reports, on the thread of the rigs.
    fn rig_event(&self, rig_number: usize, event: RigEvent) {
        self.wake();
        #[cfg(windows)]
        {
            if matches!(event, RigEvent::RigTypeChange | RigEvent::StatusChange) {
                crate::shell::refresh();
            }
            self.com.rig_event(rig_number, event);
        }
        #[cfg(not(windows))]
        let _ = (rig_number, event);
    }
}

pub struct App {
    pub shared: Arc<Shared>,
    _runner: Runner,
}

impl App {
    /// `Main.pas, TMainForm.FormCreate`.
    pub fn start(options: Options) -> (App, Receiver<Command>) {
        let ini = config::load(&options.ini_path);
        let logger = match ini.read_integer("Debug", "Log", 0) {
            0 => None,
            _ => config::logger(&options.ini_path.with_extension("log")),
        };
        let log = |message: &str| {
            if let Some(logger) = &logger {
                logger(message);
            }
        };
        log(&format!("Omni-Rig started: Version {}.{}", OMNIRIG_VERSION.0, OMNIRIG_VERSION.1));
        log(&format!("omnirig-rs {}", env!("CARGO_PKG_VERSION")));

        // OmniRig has its rig descriptions in the Rigs folder next to the program
        let mut folders = Vec::new();
        if let Some(folder) = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("Rigs"))) {
            folders.push(folder);
        }
        folders.extend(options.ini_path.parent().map(|folder| folder.join("Rigs")));
        let rig_types = rigs::load(&folders, &log);

        let first: Box<dyn Port> = if options.sim_radio {
            let (port, handle) = MockPort::new();
            let radio = Mutex::new(KenwoodRadio::default());
            handle.set_radio(move |data| lock(&radio).command(data));
            port
        } else {
            Box::new(SerialPort::new())
        };
        let ports = [first, Box::new(SerialPort::new())];

        let (commands, receiver) = channel();
        let shared = Arc::new(Shared {
            omni_rig: Arc::new(Mutex::new(OmniRig::new(rig_types, ports, &ini, logger.clone()))),
            ini_path: options.ini_path,
            logger,
            automation: options.automation,
            visible: AtomicBool::new(false),
            commands: Mutex::new(commands),
            window: Mutex::new(None),
            #[cfg(windows)]
            com: crate::com::Hub::default(),
        });
        let events = shared.clone();
        let runner =
            Runner::start(shared.omni_rig.clone(), Some(Box::new(move |rig, event| events.rig_event(rig, event))));
        (App { shared, _runner: runner }, receiver)
    }
}

impl Drop for App {
    /// `Main.pas, TMainForm.CloseLog`.
    fn drop(&mut self) {
        self.shared.log("Omni-Rig stopped");
    }
}
