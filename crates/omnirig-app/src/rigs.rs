// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The rig descriptions: the ones built into the program, and the user's
//! own in `Rigs` folders, which OmniRig keeps next to its executable.

use std::collections::BTreeMap;
use std::path::PathBuf;

use omnirig::RigTypes;

include!(concat!(env!("OUT_DIR"), "/rigs.rs"));

/// The built-in descriptions, as [`RigTypes::load`] takes them.
pub fn embedded() -> Vec<(String, Vec<u8>)> {
    RIGS.iter().map(|(name, data)| (name.to_string(), data.to_vec())).collect()
}

/// The built-in descriptions and the `*.ini` files of `folders`. A file
/// replaces a description of the same name, whatever the case of the letters;
/// a later folder wins over an earlier one.
pub fn load(folders: &[PathBuf], log: &dyn Fn(&str)) -> RigTypes {
    let mut files: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    let found = folders.iter().flat_map(|folder| RigTypes::read_dir(folder));
    for (name, data) in embedded().into_iter().chain(found) {
        files.insert(name.to_lowercase(), (name, data));
    }
    RigTypes::load(files.into_values().collect(), log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_description_is_built_in() {
        assert_eq!(RIGS.len(), 172);
        let types = load(&[], &|_| {});
        assert_eq!(types.len(), 173);
        assert!(types.commands("IC-7300").is_some());
    }

    #[test]
    fn a_file_of_the_user_replaces_a_built_in_description() {
        let folder = std::env::temp_dir().join(format!("omnirig-rigs-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("ic-7300.ini"), "[pmRx]\nCommand=(RX;)\n").unwrap();
        std::fs::write(folder.join("My Rig.ini"), "[pmTx]\nCommand=(TX;)\n").unwrap();
        std::fs::write(folder.join("notes.txt"), "not a description").unwrap();
        let types = load(std::slice::from_ref(&folder), &|_| {});
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(types.len(), 174);
        // the name is written as the user's file has it
        assert!(types.names().any(|n| n == "ic-7300") && !types.names().any(|n| n == "IC-7300"));
        assert_eq!(types.commands("IC-7300").unwrap().write_cmd(omnirig::RigParam::Rx).code, b"RX;");
        assert!(types.commands("my rig").is_some());
    }
}
