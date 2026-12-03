// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! What `TMainForm` holds besides its controls: two rigs, their settings and
//! the list of rig types; and the thread that keeps the rigs running.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::port::Port;
use crate::profile::Profile;
use crate::rig::{Logger, Rig, RigEvent};
use crate::rig_types::RigTypes;
use crate::settings::RigSettings;

/// `Main.pas, TMainForm`, without the window.
pub struct OmniRig {
    pub rig_types: RigTypes,
    pub rig1: Rig,
    pub rig2: Rig,
    /// The settings as the window shows them. They reach the rigs with
    /// [`OmniRig::apply_settings`].
    pub sett1: RigSettings,
    pub sett2: RigSettings,
    /// `SetBothModes` of the settings file: a client that sets the mode sets
    /// it for both VFOs.
    pub set_both_modes: bool,
    logger: Option<Logger>,
}

impl OmniRig {
    /// `Main.pas, TMainForm.FormCreate`: the rigs get the settings of `ini`
    /// and start.
    pub fn new(rig_types: RigTypes, ports: [Box<dyn Port>; 2], ini: &Profile, logger: Option<Logger>) -> OmniRig {
        let [port1, port2] = ports;
        let mut rig1 = Rig::new(1, port1);
        let mut rig2 = Rig::new(2, port2);
        rig1.set_logger(logger.clone());
        rig2.set_logger(logger.clone());
        let mut omni_rig = OmniRig {
            rig_types,
            rig1,
            rig2,
            sett1: RigSettings::default(),
            sett2: RigSettings::default(),
            set_both_modes: false,
            logger,
        };
        omni_rig.load_settings(ini);
        omni_rig.sett1.to_rig(&mut omni_rig.rig1, &omni_rig.rig_types);
        omni_rig.sett2.to_rig(&mut omni_rig.rig2, &omni_rig.rig_types);
        omni_rig
    }

    fn log(&self, message: &str) {
        if let Some(logger) = &self.logger {
            logger(message);
        }
    }

    /// The rig with this number, 1 or 2.
    pub fn rig(&mut self, number: usize) -> &mut Rig {
        if number == 2 { &mut self.rig2 } else { &mut self.rig1 }
    }

    /// `Main.pas, TMainForm.LoadSettings`.
    pub fn load_settings(&mut self, ini: &Profile) {
        self.sett1 = RigSettings::from_ini(ini, "RIG1", &self.rig_types);
        self.log(&format!("RIG 1 settings: {}", self.sett1.text()));
        self.sett2 = RigSettings::from_ini(ini, "RIG2", &self.rig_types);
        self.log(&format!("RIG 2 settings: {}", self.sett2.text()));
        self.set_both_modes = ini.read_bool("General", "SetBothModes", false);
    }

    /// `Main.pas, TMainForm.SaveSettings`.
    pub fn save_settings(&self, ini: &mut Profile) {
        self.sett1.to_ini(ini, "RIG1");
        self.sett2.to_ini(ini, "RIG2");
    }

    /// `Main.pas, TMainForm.OkBtnClick`: both rigs stop, take the settings
    /// and start again.
    pub fn apply_settings(&mut self) {
        self.log(&format!("RIG 1 settings: {}", self.sett1.text()));
        self.log(&format!("RIG 2 settings: {}", self.sett2.text()));
        self.sett1.to_rig(&mut self.rig1, &self.rig_types);
        self.sett2.to_rig(&mut self.rig2, &self.rig_types);
    }

    /// `Main.pas, TMainForm.FormShow`: the settings that the rigs have now.
    pub fn settings_from_rigs(&mut self) {
        self.sett1 = RigSettings::from_rig(&self.rig1);
        self.sett2 = RigSettings::from_rig(&self.rig2);
    }

    /// The Windows messages of both rigs; see [`Rig::poll`].
    pub fn poll(&mut self, now: u64) {
        self.rig1.poll(now);
        self.rig2.poll(now);
    }

    /// `Main.pas, TMainForm.Timer1Timer`, every 100 ms.
    pub fn timer_tick(&mut self, now: u64) {
        self.rig1.timer_tick(now);
        self.rig2.timer_tick(now);
    }
}

/// Locks the rigs. A panic in another thread while it held the lock does not
/// stop the rest of the program.
pub fn lock(omni_rig: &Mutex<OmniRig>) -> MutexGuard<'_, OmniRig> {
    omni_rig.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Gets the events of the rigs: the rig number, 1 or 2, and the event. It is
/// called without the lock on the rigs held.
pub type EventSink = Box<dyn FnMut(usize, RigEvent) + Send>;

/// The thread that does what the message loop and the timer of OmniRig do.
/// It stops when this is dropped.
pub struct Runner {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    /// How often the ports are looked at.
    const POLL: Duration = Duration::from_millis(5);
    /// `Timer1.Interval`.
    const TICK_MS: u64 = 100;

    pub fn start(omni_rig: Arc<Mutex<OmniRig>>, mut events: Option<EventSink>) -> Runner {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            let start = Instant::now();
            let mut next_tick = Self::TICK_MS;
            while !stopped.load(Ordering::Relaxed) {
                let now = start.elapsed().as_millis() as u64;
                let (events1, events2) = {
                    let mut omni_rig = lock(&omni_rig);
                    omni_rig.poll(now);
                    if now >= next_tick {
                        omni_rig.timer_tick(now);
                        next_tick = now + Self::TICK_MS;
                    }
                    (omni_rig.rig1.take_events(), omni_rig.rig2.take_events())
                };
                if let Some(sink) = &mut events {
                    events1.into_iter().for_each(|event| sink(1, event));
                    events2.into_iter().for_each(|event| sink(2, event));
                }
                std::thread::sleep(Self::POLL);
            }
        });
        Runner { stop, thread: Some(thread) }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
