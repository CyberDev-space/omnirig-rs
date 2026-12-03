// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The list of rig types: `TMainForm.RigTypes`.

use std::path::Path;
use std::sync::Arc;

use crate::commands::RigCommands;
use crate::profile::Profile;

/// The first entry of the list: no rig.
pub const NONE: &str = "NONE";

/// One entry of the list. `commands` is `None` for `NONE` and for a
/// description that could not be loaded; selecting such a type gives a rig
/// that is not configured.
#[derive(Clone, Debug)]
pub struct RigType {
    pub name: String,
    pub commands: Option<Arc<RigCommands>>,
}

/// `Main.pas, TMainForm.RigTypes`.
#[derive(Clone, Debug)]
pub struct RigTypes {
    list: Vec<RigType>,
}

impl Default for RigTypes {
    fn default() -> RigTypes {
        RigTypes::load(Vec::new(), &|_| {})
    }
}

impl RigTypes {
    /// `Main.pas, TMainForm.LoadRigCommands` and `CleanRigTypes`, over the
    /// names and contents of description files.
    ///
    /// A description with problems is left out, as in OmniRig. The names are
    /// sorted by character code, with `NONE` first.
    pub fn load(files: Vec<(String, Vec<u8>)>, log: &dyn Fn(&str)) -> RigTypes {
        let mut list = Vec::new();
        for (name, data) in files {
            log(&format!("Loading commands from \"{name}.ini\""));
            match RigCommands::from_profile(&name, &Profile::from_ansi_bytes(&data)) {
                Ok(commands) if commands.log.is_empty() => {
                    list.push(RigType { name, commands: Some(Arc::new(commands)) })
                }
                Ok(commands) => log(&format!("Errors:\r\n{}\r\n", commands.log.join("\r\n"))),
                Err(message) => {
                    log(&message);
                    list.push(RigType { name, commands: None });
                }
            }
        }
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list.insert(0, RigType { name: NONE.to_string(), commands: None });
        RigTypes { list }
    }

    /// The `*.ini` files of a folder as input for [`RigTypes::load`]. A
    /// folder that cannot be read has no files.
    pub fn read_dir(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                if !path.extension()?.eq_ignore_ascii_case("ini") {
                    return None;
                }
                let name = path.file_stem()?.to_string_lossy().into_owned();
                Some((name, std::fs::read(&path).ok()?))
            })
            .collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &RigType> {
        self.list.iter()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.list.iter().map(|t| t.name.as_str())
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// `RigTypes.IndexOf`: case is ignored.
    pub fn find(&self, name: &str) -> Option<&RigType> {
        self.list.iter().find(|t| t.name.to_lowercase() == name.to_lowercase())
    }

    /// The commands of a rig type; `None` for `NONE` and unknown names.
    pub fn commands(&self, name: &str) -> Option<Arc<RigCommands>> {
        self.find(name).and_then(|t| t.commands.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &str) -> (String, Vec<u8>) {
        (name.to_string(), text.as_bytes().to_vec())
    }

    #[test]
    fn the_list_is_sorted_with_none_first_and_bad_files_left_out() {
        let lines = std::sync::Mutex::new(Vec::new());
        let types = RigTypes::load(
            vec![
                file("b-rig", "[pmFreq]\nCommand=(FA;)\nValue=0|2|vfText|1|0\n"),
                file("Z-rig", "[pmRx]\nCommand=(RX;)\n"),
                file("broken", "[pmRx]\nCommand=zz\n"),
                file("aborted", "[STATUS1]\nCommand=(IF;)\nReplyLength=3\nFlag1=F|pmRx\n"),
            ],
            &|m| lines.lock().unwrap().push(m.to_string()),
        );
        // character codes: upper case before lower case
        assert_eq!(types.names().collect::<Vec<_>>(), ["NONE", "Z-rig", "aborted", "b-rig"]);
        assert!(types.commands("z-RIG").is_some());
        assert!(types.commands("NONE").is_none());
        // listed, but selecting it configures nothing
        assert!(types.find("aborted").is_some() && types.commands("aborted").is_none());
        assert!(types.find("broken").is_none());

        let lines = lines.into_inner().unwrap();
        assert_eq!(lines[0], "Loading commands from \"b-rig.ini\"");
        assert!(lines.contains(
            &"Errors:\r\n[pmRx].Command:  invalid byte string in \"zz\"\r\n[pmRx].Command:  command code is missing in \"zz\"\r\n".to_string()
        ));
        assert!(lines.contains(&"Operation aborted".to_string()));
    }
}
