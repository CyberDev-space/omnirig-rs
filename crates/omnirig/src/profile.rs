// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! An `.ini` file as Delphi's `TIniFile` sees it.
//!
//! OmniRig reads rig descriptions and its settings through `TIniFile`, which
//! on Windows is `GetPrivateProfileString`. The rules of that function decide
//! which lines of a rig description count, so they are kept here:
//!
//! - a file that starts with the bytes `FF FE` is UTF-16, any other file is
//!   one character per byte;
//! - spaces and tabs around a line, a key and a value are dropped;
//! - a line that starts with `;` is a comment, and there are no comments at
//!   the end of a line;
//! - a line without `=` is not an entry: it is neither listed nor readable;
//! - section and key names are compared without regard to case;
//! - a section or a key that occurs twice is listed twice, but only the first
//!   one is ever read;
//! - a value in matching single or double quotes is returned without them.

use std::io;
use std::path::Path;

use crate::delphi;

/// The sections and entries of an `.ini` file, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Section {
    name: String,
    entries: Vec<(String, String)>,
}

fn same_text(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

impl Profile {
    /// Reads a file the way Windows does: UTF-16 after the bytes `FF FE`,
    /// otherwise one character per byte.
    ///
    /// Keeping each byte as the character with the same code, instead of
    /// decoding it with the ANSI code page of the machine, gives the same
    /// bytes back when a command written as text is sent to the radio.
    pub fn from_ansi_bytes(data: &[u8]) -> Profile {
        let text: String = match data {
            [0xFF, 0xFE, rest @ ..] => {
                let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
                String::from_utf16_lossy(&units)
            }
            _ => data.iter().map(|&b| b as char).collect(),
        };
        Profile::parse(&text)
    }

    /// Reads a rig description file. See [`Profile::from_ansi_bytes`].
    pub fn load_ansi(path: &Path) -> io::Result<Profile> {
        Ok(Profile::from_ansi_bytes(&std::fs::read(path)?))
    }

    /// Reads a file written by [`Profile::save`]. A file that does not exist
    /// is an empty profile, as it is for `TIniFile`.
    pub fn load_utf8(path: &Path) -> io::Result<Profile> {
        match std::fs::read(path) {
            Ok(data) => Ok(Profile::parse(&String::from_utf8_lossy(&data))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Profile::default()),
            Err(e) => Err(e),
        }
    }

    /// Splits text into sections and entries.
    pub fn parse(text: &str) -> Profile {
        let blank = |c: char| c == ' ' || c == '\t';
        let mut sections: Vec<Section> = Vec::new();
        for line in text.split(['\r', '\n']) {
            let line = line.trim_matches(blank);
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let name = rest.split(']').next().unwrap_or(rest);
                sections.push(Section { name: name.to_string(), entries: Vec::new() });
            } else if let (Some((key, value)), Some(section)) = (line.split_once('='), sections.last_mut()) {
                section
                    .entries
                    .push((key.trim_end_matches(blank).to_string(), value.trim_start_matches(blank).to_string()));
            }
        }
        Profile { sections }
    }

    fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| same_text(&s.name, name))
    }

    /// `TIniFile.ReadSections`: the names of all sections, repeated names
    /// included.
    pub fn section_names(&self) -> Vec<String> {
        self.sections.iter().filter(|s| !s.name.is_empty()).map(|s| s.name.clone()).collect()
    }

    /// `TIniFile.ReadSection`: the keys of the first section with this name.
    pub fn keys(&self, section: &str) -> Vec<String> {
        self.section(section).map(|s| s.entries.iter().map(|(k, _)| k.clone()).collect()).unwrap_or_default()
    }

    /// `TIniFile.ReadString`.
    pub fn read_string(&self, section: &str, key: &str, default: &str) -> String {
        let value = self.section(section).and_then(|s| s.entries.iter().find(|(k, _)| same_text(k, key)));
        match value {
            Some((_, v)) => {
                let quoted = v.len() >= 2
                    && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\''));
                if quoted { v[1..v.len() - 1].to_string() } else { v.clone() }
            }
            None => default.to_string(),
        }
    }

    /// `TIniFile.ReadInteger`: the default when the value is not a number.
    pub fn read_integer(&self, section: &str, key: &str, default: i32) -> i32 {
        let mut text = self.read_string(section, key, "");
        if text.len() > 2 && (text.starts_with("0x") || text.starts_with("0X")) {
            text = format!("${}", &text[2..]);
        }
        delphi::str_to_int_def(&text, default)
    }

    /// `TIniFile.ReadBool`: true for any number but zero.
    pub fn read_bool(&self, section: &str, key: &str, default: bool) -> bool {
        self.read_integer(section, key, default as i32) != 0
    }

    /// `TIniFile.EraseSection`.
    pub fn erase_section(&mut self, section: &str) {
        self.sections.retain(|s| !same_text(&s.name, section));
    }

    /// `TIniFile.WriteString`.
    pub fn write_string(&mut self, section: &str, key: &str, value: &str) {
        let index = match self.sections.iter().position(|s| same_text(&s.name, section)) {
            Some(index) => index,
            None => {
                self.sections.push(Section { name: section.to_string(), entries: Vec::new() });
                self.sections.len() - 1
            }
        };
        let entries = &mut self.sections[index].entries;
        match entries.iter_mut().find(|(k, _)| same_text(k, key)) {
            Some(entry) => entry.1 = value.to_string(),
            None => entries.push((key.to_string(), value.to_string())),
        }
    }

    /// `TIniFile.WriteInteger`.
    pub fn write_integer(&mut self, section: &str, key: &str, value: i32) {
        self.write_string(section, key, &value.to_string());
    }

    /// Writes the profile as UTF-8 text.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut text = String::new();
        for section in &self.sections {
            text.push_str(&format!("[{}]\n", section.name));
            for (key, value) in &section.entries {
                text.push_str(&format!("{key}={value}\n"));
            }
        }
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "; a comment\r\nstray=1\r\n[INIT]\r\nCommand = FEFE\r\n  ReplyLength=6  \r\n\
        this line is not an entry\r\n;Value=1\r\n[pmFreq]\r\nCommand=(FA;) ; not a comment\r\nEmpty=\r\n\
        Quoted=\" a b \"\r\nSingle='x'\r\nHalf=\"x\r\n[PMFREQ]\r\nCommand=second\r\nOther=1\r\n\
        [dup]\r\nKey=first\r\nKey=second\r\nkey=third\r\n";

    #[test]
    fn sections_are_listed_in_file_order_with_repeats() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.section_names(), ["INIT", "pmFreq", "PMFREQ", "dup"]);
    }

    #[test]
    fn keys_are_the_lines_with_an_equals_sign() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.keys("init"), ["Command", "ReplyLength"]);
        assert_eq!(ini.keys("dup"), ["Key", "Key", "key"]);
        assert_eq!(ini.keys("missing"), [] as [&str; 0]);
    }

    #[test]
    fn values_are_trimmed_and_have_no_trailing_comments() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.read_string("INIT", "command", ""), "FEFE");
        assert_eq!(ini.read_string("INIT", "ReplyLength", ""), "6");
        assert_eq!(ini.read_string("pmFreq", "Command", ""), "(FA;) ; not a comment");
    }

    #[test]
    fn only_the_first_of_repeated_names_is_read() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.read_string("PMFREQ", "Command", ""), "(FA;) ; not a comment");
        assert_eq!(ini.read_string("pmfreq", "Other", "none"), "none");
        assert_eq!(ini.read_string("dup", "KEY", ""), "first");
    }

    #[test]
    fn matching_quotes_are_removed() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.read_string("pmFreq", "Quoted", ""), " a b ");
        assert_eq!(ini.read_string("pmFreq", "Single", ""), "x");
        assert_eq!(ini.read_string("pmFreq", "Half", ""), "\"x");
    }

    #[test]
    fn a_missing_key_gives_the_default_and_an_empty_value_does_not() {
        let ini = Profile::parse(TEXT);
        assert_eq!(ini.read_string("pmFreq", "Nothing", "dflt"), "dflt");
        assert_eq!(ini.read_string("pmFreq", "Empty", "dflt"), "");
        assert_eq!(ini.read_string("INIT", "stray", "dflt"), "dflt");
    }

    #[test]
    fn integers_fall_back_to_the_default() {
        let ini = Profile::parse("[s]\na=12\nb=0x10\nc=abc\nd=\ne=-3\nf=1.5\n");
        assert_eq!(ini.read_integer("s", "a", 7), 12);
        assert_eq!(ini.read_integer("s", "b", 7), 16);
        assert_eq!(ini.read_integer("s", "c", 7), 7);
        assert_eq!(ini.read_integer("s", "d", 7), 7);
        assert_eq!(ini.read_integer("s", "e", 7), -3);
        assert_eq!(ini.read_integer("s", "f", 7), 7);
        assert_eq!(ini.read_integer("s", "missing", 7), 7);
        assert!(ini.read_bool("s", "a", false));
        assert!(!ini.read_bool("s", "missing", false));
    }

    #[test]
    fn utf16_files_are_decoded() {
        let mut data = vec![0xFF, 0xFE];
        for unit in "[STATUS1]\r\nCommand=FEFE\r\n".encode_utf16() {
            data.extend_from_slice(&unit.to_le_bytes());
        }
        let ini = Profile::from_ansi_bytes(&data);
        assert_eq!(ini.section_names(), ["STATUS1"]);
        assert_eq!(ini.read_string("STATUS1", "Command", ""), "FEFE");
    }

    #[test]
    fn other_files_keep_one_character_per_byte() {
        let ini = Profile::from_ansi_bytes(b"[s]\r\nCommand=(\xE9\xFF)\r\n");
        assert_eq!(ini.read_string("s", "Command", ""), "(\u{e9}\u{ff})");
    }

    #[test]
    fn writing_replaces_and_erasing_removes() {
        let mut ini = Profile::parse("[RIG1]\nPort=1\nFlow=0\n[Debug]\nLog=1\n");
        ini.erase_section("rig1");
        ini.write_string("RIG1", "RigType", "IC-7300");
        ini.write_integer("RIG1", "Port", 3);
        ini.write_integer("RIG1", "Port", 4);
        assert_eq!(ini.section_names(), ["Debug", "RIG1"]);
        assert_eq!(ini.keys("RIG1"), ["RigType", "Port"]);
        assert_eq!(ini.read_integer("RIG1", "Port", 0), 4);
        assert_eq!(ini.read_integer("Debug", "Log", 0), 1);
    }
}
