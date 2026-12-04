// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Where the settings and the debug log are, and the debug log itself.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use omnirig::{Logger, Profile};

/// `Main.pas, GetIniName`: the folder of the settings file. OmniRig uses
/// `%APPDATA%\Afreet\Products\OmniRig`; this is the folder for settings of
/// the system with `omnirig-rs` in it.
pub fn dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    base.unwrap_or_default().join("omnirig-rs")
}

/// `Main.pas, TMainForm.LoadSettings`: the settings file. Where there is none
/// yet, Windows may have the file of an installed OmniRig; its settings are
/// taken as the first ones. That file is only read.
pub fn load(path: &Path) -> Profile {
    let original = std::env::var_os("APPDATA")
        .filter(|_| cfg!(windows))
        .map(|appdata| PathBuf::from(appdata).join("Afreet").join("Products").join("OmniRig").join("OmniRig.ini"));
    load_or(path, original.as_deref())
}

/// The settings file, or the file of OmniRig where there is none.
/// `Profile::load_utf8` gives an empty profile for a file that does not
/// exist, so whether it exists is asked first.
fn load_or(path: &Path, original: Option<&Path>) -> Profile {
    if path.exists()
        && let Ok(ini) = Profile::load_utf8(path)
    {
        return ini;
    }
    original.and_then(|path| Profile::load_ansi(path).ok()).unwrap_or_default()
}

/// `Main.pas, TMainForm.OpenLog` and `Log`: a new log file, and what writes
/// the lines to it as `hh:mm:ss.zzz  message`. The time is UTC; OmniRig
/// writes local time.
pub fn logger(path: &Path) -> Option<Logger> {
    let file = Mutex::new(File::create(path).ok()?);
    Some(Arc::new(move |message: &str| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let (seconds, millis) = (now.as_secs() % 86400, now.subsec_millis());
        let line =
            format!("{:02}:{:02}:{:02}.{millis:03}  {message}\n", seconds / 3600, seconds / 60 % 60, seconds % 60);
        let mut file = file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = file.write_all(line.as_bytes());
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_of_omnirig_are_read_until_there_are_our_own() {
        let folder = std::env::temp_dir().join(format!("omnirig-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let own = folder.join("OmniRig.ini");
        let original = folder.join("original.ini");
        std::fs::write(&original, b"[RIG1]\r\nRigType=Kenwood\r\nPort=7\r\n").unwrap();

        let ini = load_or(&own, Some(&original));
        assert_eq!(
            (ini.read_string("RIG1", "RigType", ""), ini.read_integer("RIG1", "Port", 0)),
            ("Kenwood".into(), 7)
        );
        assert_eq!(load_or(&own, None).read_string("RIG1", "RigType", "none"), "none");

        std::fs::write(&own, "[RIG1]\nRigType=TS-480\n").unwrap();
        let ini = load_or(&own, Some(&original));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(ini.read_string("RIG1", "RigType", ""), "TS-480");
        assert_eq!(ini.read_integer("RIG1", "Port", 0), 0);
    }

    #[test]
    fn the_log_has_a_time_and_the_message() {
        let path = std::env::temp_dir().join(format!("omnirig-log-test-{}.log", std::process::id()));
        let log = logger(&path).unwrap();
        log("Starting RIG1");
        log("Stopping RIG1");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let (time, message) = lines[0].split_once("  ").unwrap();
        assert_eq!(message, "Starting RIG1");
        assert_eq!(time.len(), 12);
        assert!(time.chars().enumerate().all(|(i, c)| match i {
            2 | 5 => c == ':',
            8 => c == '.',
            _ => c.is_ascii_digit(),
        }));
    }

    #[test]
    fn the_settings_folder_is_named_after_the_program() {
        assert!(dir().ends_with("omnirig-rs"));
    }
}
