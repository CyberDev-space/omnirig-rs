// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The core of OmniRig 1.20 in Rust.
//!
//! OmniRig controls a transceiver from a description file that lists the
//! commands to send and where the values are in the replies. This crate reads
//! the same files and follows the Pascal original routine by routine; each
//! function names the routine it comes from.

pub mod bytes;
mod client;
pub mod commands;
pub mod delphi;
pub mod omni;
pub mod params;
pub mod port;
pub mod profile;
pub mod queue;
pub mod rig;
pub mod rig_types;
#[cfg(feature = "serial")]
pub mod serial;
pub mod settings;
pub mod testing;
pub mod value;

pub use commands::{BitMask, ParamValue, RigCommand, RigCommands};
pub use omni::{OmniRig, Runner};
pub use params::{RigParam, RigParamSet, RigStatus, ValueFormat};
pub use port::{FlowControl, Parity, Port, PortConfig, StopBits};
pub use profile::Profile;
pub use rig::{Logger, Rig, RigEvent};
pub use rig_types::{RigType, RigTypes};
pub use settings::RigSettings;
