// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, RigCmds.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The commands of a rig, read from its description file.

use std::path::Path;

use crate::bytes::{split_delim_text, str_to_bytes};
use crate::delphi::{self, upper_case};
use crate::params::{RigParam, RigParamSet, ValueFormat};
use crate::profile::Profile;

/// `RigCmds.pas, TParamValue`: where a number is in a command or a reply and
/// how it is written there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParamValue {
    /// index of the first byte, from 0
    pub start: i32,
    pub len: i32,
    pub format: ValueFormat,
    /// The linear transformation before encoding or after decoding. OmniRig
    /// keeps these in single precision; see `docs/deviations.md`.
    pub mult: f64,
    pub add: f64,
    pub param: RigParam,
}

/// `RigCmds.pas, TBitMask`: a reply matches if `reply AND mask = flags`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitMask {
    pub mask: Vec<u8>,
    pub flags: Vec<u8>,
    /// the parameter to report when the reply matches
    pub param: RigParam,
}

/// `RigCmds.pas, TRigCommand`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigCommand {
    /// what to send
    pub code: Vec<u8>,
    pub value: ParamValue,
    /// what to wait for
    pub reply_length: i32,
    pub reply_end: Vec<u8>,
    pub validation: BitMask,
    /// what to extract
    pub values: Vec<ParamValue>,
    pub flags: Vec<BitMask>,
}

/// `RigCmds.pas, TRigCommands`: one rig description.
#[derive(Clone, Debug, PartialEq)]
pub struct RigCommands {
    /// the name of the description file without the extension
    pub rig_type: String,
    pub init_cmd: Vec<RigCommand>,
    write_cmd: Vec<RigCommand>,
    pub status_cmd: Vec<RigCommand>,
    pub readable_params: RigParamSet,
    pub writeable_params: RigParamSet,
    /// What is wrong with the file, one line per problem. OmniRig does not
    /// offer a rig whose description has problems.
    pub log: Vec<String>,
}

/// What is wrong with a byte string or a mask.
type LoadError = String;

const ABORTED: &str = "Operation aborted";

impl RigCommands {
    fn empty(rig_type: &str) -> RigCommands {
        RigCommands {
            rig_type: rig_type.to_string(),
            init_cmd: Vec::new(),
            write_cmd: vec![RigCommand::default(); RigParam::ALL.len()],
            status_cmd: Vec::new(),
            readable_params: RigParamSet::EMPTY,
            writeable_params: RigParamSet::EMPTY,
            log: Vec::new(),
        }
    }

    /// `RigCmds.pas, TRigCommands.FromIni`.
    ///
    /// A bad flag mask, or a value of fewer than three fields, raises an
    /// exception in OmniRig that stops the loading: the rig is listed, but
    /// selecting it configures nothing. Here these are problems in
    /// [`RigCommands::log`] like the others.
    pub fn from_profile(rig_type: &str, ini: &Profile) -> RigCommands {
        let mut loader = Loader {
            ini,
            section: String::new(),
            entry: String::new(),
            list: Vec::new(),
            was_error: false,
            cmds: RigCommands::empty(rig_type),
        };
        for section in ini.section_names() {
            loader.section = section;
            loader.was_error = false;
            let upper = upper_case(&loader.section);
            if upper.starts_with("INIT") {
                loader.load_init_cmd();
            } else if upper.starts_with("STATUS") {
                loader.load_status_cmd();
            } else {
                loader.load_write_cmd();
            }
        }
        loader.cmds.list_supported_params();
        loader.cmds
    }

    /// Reads a description file. The rig type is the file name without the
    /// extension.
    pub fn from_file(path: &Path) -> std::io::Result<RigCommands> {
        let rig_type = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ini = Profile::load_ansi(path)?;
        Ok(RigCommands::from_profile(&rig_type, &ini))
    }

    /// The command that sets a parameter. Its code is empty if the rig has
    /// no such command.
    pub fn write_cmd(&self, param: RigParam) -> &RigCommand {
        &self.write_cmd[param as usize]
    }

    /// `RigCmds.pas, TRigCommands.ListSupportedParams`.
    fn list_supported_params(&mut self) {
        self.readable_params = RigParamSet::EMPTY;
        self.writeable_params = RigParamSet::EMPTY;
        for cmd in &self.status_cmd {
            for value in &cmd.values {
                self.readable_params.insert(value.param);
            }
            for flag in &cmd.flags {
                self.readable_params.insert(flag.param);
            }
        }
        for param in RigParam::ALL {
            if !self.write_cmd[param as usize].code.is_empty() {
                self.writeable_params.insert(param);
            }
        }
    }
}

struct Loader<'a> {
    ini: &'a Profile,
    section: String,
    entry: String,
    /// `FList`: the keys of the section after `validate_entry_names`
    list: Vec<String>,
    was_error: bool,
    cmds: RigCommands,
}

impl Loader<'_> {
    /// `RigCmds.pas, TRigCommands.Log`.
    fn log(&mut self, message: &str, show_value: bool) {
        let value = if show_value && !self.entry.is_empty() {
            format!("in \"{}\"", self.ini.read_string(&self.section, &self.entry, ""))
        } else {
            String::new()
        };
        self.cmds.log.push(format!("[{}].{}:  {} {}", self.section, self.entry, message, value));
        self.was_error = true;
    }

    fn read(&self) -> String {
        self.ini.read_string(&self.section, &self.entry, "")
    }

    /// `RigCmds.pas, TRigCommands.LoadCommon`: the fields that all commands
    /// have.
    fn load_common(&mut self) -> RigCommand {
        let mut cmd = RigCommand::default();

        self.entry = "Command".to_string();
        match parse_bytes(&self.read()) {
            Ok(code) => cmd.code = code,
            Err(_) => self.log("invalid byte string", true),
        }
        if cmd.code.is_empty() {
            self.log("command code is missing", true);
        }

        self.entry = "ReplyLength".to_string();
        cmd.reply_length = self.ini.read_integer(&self.section, &self.entry, 0);
        if cmd.reply_length < 0 {
            self.log("invalid integer", true);
        }

        self.entry = "ReplyEnd".to_string();
        match parse_bytes(&self.read()) {
            Ok(reply_end) => cmd.reply_end = reply_end,
            Err(_) => self.log("invalid byte string", true),
        }

        self.entry = "Validate".to_string();
        let text = self.read();
        match self.str_to_mask(&text) {
            Ok(mask) => cmd.validation = mask,
            Err(_) => self.log("invalid mask", true),
        }
        self.validate_mask(&cmd.validation, cmd.reply_length, &cmd.reply_end);
        cmd
    }

    /// `RigCmds.pas, TRigCommands.LoadValue`: `Value=5|5|vfBcdLU|1|0[|pmXXX]`.
    fn load_value(&mut self) -> ParamValue {
        let mut value = ParamValue::default();
        let list = split_delim_text(&self.read());
        match list.len() {
            0 => return value,
            5 => {}
            6 => value.param = self.str_to_param(&list[5], true),
            _ => self.log("invalid syntax", true),
        }

        match delphi::str_to_int(&list[0]) {
            Some(start) => value.start = start,
            None => self.log("invalid Start value", true),
        }
        match list.get(1).and_then(|s| delphi::str_to_int(s)) {
            Some(len) => value.len = len,
            None => self.log("invalid Length value", true),
        }
        // Pascal reads this field outside of a try block; that it is missing
        // is in the log already, as invalid syntax
        if let Some(format) = list.get(2) {
            value.format = self.str_to_fmt(format);
        }
        match list.get(3).and_then(|s| parse_single(s)) {
            Some(mult) => value.mult = mult,
            None => self.log("invalid Multiplier value", true),
        }
        match list.get(4).and_then(|s| parse_single(s)) {
            Some(add) => value.add = add,
            None => self.log("invalid Add value", true),
        }
        value
    }

    /// `RigCmds.pas, TRigCommands.LoadInitCmd`.
    fn load_init_cmd(&mut self) {
        self.validate_entry_names(&["COMMAND", "REPLYLENGTH", "REPLYEND", "VALIDATE"]);
        if self.list.is_empty() {
            return;
        }
        let cmd = self.load_common();
        self.entry = "Value".to_string();
        if self.was_error {
            return;
        }
        self.cmds.init_cmd.push(cmd);
    }

    /// `RigCmds.pas, TRigCommands.LoadWriteCmd`.
    fn load_write_cmd(&mut self) {
        self.entry = String::new();
        let section = self.section.clone();
        let param = self.str_to_param(&section, true);
        if self.was_error {
            return;
        }

        self.validate_entry_names(&["COMMAND", "REPLYLENGTH", "REPLYEND", "VALIDATE", "VALUE"]);
        if self.list.is_empty() {
            return;
        }

        let mut cmd = self.load_common();
        self.entry = "Value".to_string();
        let problems = self.cmds.log.len();
        cmd.value = self.load_value();
        if cmd.value.len != 0 && self.cmds.log.len() == problems {
            self.validate_value(&cmd.value, cmd.code.len() as i32);
        }
        if cmd.value.param != RigParam::None {
            self.log("parameter name is not allowed", true);
        }
        let numeric = RigParamSet::NUMERIC.contains(param);
        if numeric && cmd.value.len == 0 {
            self.log("Value is missing", true);
        }
        if !numeric && cmd.value.len > 0 {
            self.log("parameter does not require a value", false);
        }

        if !self.was_error {
            self.cmds.write_cmd[param as usize] = cmd;
        }
    }

    /// `RigCmds.pas, TRigCommands.LoadStatusCmd`.
    fn load_status_cmd(&mut self) {
        self.validate_entry_names(&["COMMAND", "REPLYLENGTH", "REPLYEND", "VALIDATE", "VALUE*", "FLAG*"]);
        if self.list.is_empty() {
            return;
        }

        let mut cmd = self.load_common();

        self.entry = String::new();
        if cmd.reply_length == 0 && cmd.reply_end.is_empty() {
            self.log("ReplyLength or ReplyEnd must be specified", true);
        }

        // values and flags to extract from a reply
        for key in self.ini.keys(&self.section) {
            let upper = upper_case(&key);
            if upper.starts_with("VALUE") {
                self.entry = key;
                let problems = self.cmds.log.len();
                let value = self.load_value();
                if self.cmds.log.len() == problems {
                    self.validate_value(&value, cmd.reply_length.max(cmd.validation.mask.len() as i32));
                }
                if value.param == RigParam::None {
                    self.log("parameter name is missing", true);
                } else if !RigParamSet::NUMERIC.contains(value.param) {
                    self.log("parameter must be of numeric type", true);
                }
                cmd.values.push(value);
            } else if upper.starts_with("FLAG") {
                self.entry = key;
                let text = self.read();
                // not in a try block in Pascal: a bad flag stops the loading
                match self.str_to_mask(&text) {
                    Ok(flag) => {
                        self.validate_mask(&flag, cmd.reply_length, &cmd.reply_end);
                        cmd.flags.push(flag);
                    }
                    Err(_) => self.log("invalid mask", true),
                }
            }
        }

        if cmd.values.is_empty() && cmd.flags.is_empty() {
            self.log("at least one ValueNN or FlagNN must be defined", true);
        }

        if !self.was_error {
            self.cmds.status_cmd.push(cmd);
        }
    }

    /// `RigCmds.pas, TRigCommands.StrToFmt`.
    fn str_to_fmt(&mut self, s: &str) -> ValueFormat {
        ValueFormat::from_name(s).unwrap_or_else(|| {
            self.log("invalid format name", true);
            ValueFormat::None
        })
    }

    /// `RigCmds.pas, TRigCommands.StrToParam`.
    fn str_to_param(&mut self, s: &str, show_in_log: bool) -> RigParam {
        RigParam::from_name(s).unwrap_or_else(|| {
            if show_in_log {
                self.log("invalid parameter name", false);
            }
            RigParam::None
        })
    }

    /// `RigCmds.pas, TRigCommands.StrToMask`.
    ///
    /// ```text
    /// Flag1=(.......................0..............)|pmRitOff
    /// Flag1=13.00.00.00.00.00.00.00|00.00.00.00.00.00.00.00|pmVfoAA
    /// Validate=FEFEE05EFBFD
    /// Validate=FFFFFFFF.FF.0000000000.FF|FEFEE05E.03.0000000000.FD
    /// ```
    fn str_to_mask(&mut self, s: &str) -> Result<BitMask, LoadError> {
        let mut result = BitMask::default();
        if s.is_empty() {
            return Ok(result);
        }

        let list = split_delim_text(s);
        let Some(first) = list.first() else {
            return Err("List index out of bounds (0)".to_string());
        };
        result.mask = parse_bytes(first)?;
        if result.mask.is_empty() {
            return Err(ABORTED.to_string());
        }
        let char1 = first.chars().next().unwrap_or('\0');

        match list.len() {
            // just the mask, infer the flags
            1 => result.flags = flags_from_mask(&mut result.mask, char1),
            // mask|param or mask|flags
            2 => {
                result.param = self.str_to_param(&list[1], false);
                if result.param != RigParam::None {
                    result.flags = flags_from_mask(&mut result.mask, char1);
                } else {
                    result.flags = parse_bytes(&list[1])?;
                }
            }
            // mask|flags|param
            3 => {
                result.flags = parse_bytes(&list[1])?;
                result.param = self.str_to_param(&list[2], true);
            }
            _ => return Err(ABORTED.to_string()),
        }
        Ok(result)
    }

    /// `RigCmds.pas, TRigCommands.ValidateMask`.
    fn validate_mask(&mut self, mask: &BitMask, len: i32, end: &[u8]) {
        if mask.mask.is_empty() && mask.flags.is_empty() && mask.param == RigParam::None {
            return; // an empty mask is fine
        }

        if mask.mask.is_empty() || mask.flags.is_empty() || mask.mask.len() != mask.flags.len() {
            self.log("incorrect mask length", true);
        } else if len > 0 && mask.mask.len() as i32 != len {
            self.log("mask length <> ReplyLength", true);
        } else if upper_case(&self.entry) == "VALIDATE" {
            // the syntax is different for validation masks and flag masks
            if mask.param != RigParam::None {
                self.log("parameter name is not allowed", true);
            }
            let ending = &mask.flags[mask.flags.len().saturating_sub(end.len())..];
            if ending != end {
                self.log("mask does not end with ReplyEnd", true);
            }
        } else if mask.param == RigParam::None {
            self.log("parameter name is missing", true);
        }
    }

    /// `RigCmds.pas, TRigCommands.ValidateValue`, for a value that was read
    /// without problems.
    ///
    /// OmniRig passes over a value without a parameter, and so every value of
    /// a write command: one that lies past the end of its command is found
    /// only when the command is to be sent, and then every time. Here the
    /// value of a write command is checked as well.
    fn validate_value(&mut self, value: &ParamValue, len: i32) {
        let len = if len == 0 { i32::MAX } else { len };
        if value.start < 0 || value.start >= len {
            self.log("invalid Start value", true);
        }
        if value.len < 0 || value.start.wrapping_add(value.len) > len {
            self.log("invalid Length value", true);
        }
        if value.mult <= 0.0 {
            self.log("invalid Multiplier value", true);
        }
    }

    /// `RigCmds.pas, TRigCommands.ValidateEntryNames`. A name that ends with
    /// `*` matches every key that starts with the rest of it.
    fn validate_entry_names(&mut self, names: &[&str]) {
        self.list = self.ini.keys(&self.section);
        for key in self.list.clone() {
            let upper = upper_case(&key);
            let ok = names.iter().any(|name| match name.strip_suffix('*') {
                Some(prefix) => upper.starts_with(prefix),
                None => upper == *name,
            });
            self.entry = key;
            if !ok {
                self.log("invalid entry name", false);
            }
        }
    }
}

/// `StrToFloat` into a `Single` variable: a number that single precision
/// cannot hold is an error, and one too small for it is zero.
fn parse_single(s: &str) -> Option<f64> {
    let value = delphi::str_to_float(s)?;
    let single = value as f32;
    if single.is_infinite() {
        None
    } else if single == 0.0 {
        Some(0.0)
    } else {
        Some(value)
    }
}

/// `RigCmds.pas, TRigCommands.StrToBytes`: `(text)` is the text itself,
/// anything else is hexadecimal digits with optional dots between them.
fn parse_bytes(s: &str) -> Result<Vec<u8>, LoadError> {
    let s: Vec<char> = delphi::trim(s).chars().collect();
    if s.len() < 2 {
        return Ok(Vec::new());
    }

    if s[0] == '(' {
        if s[s.len() - 1] != ')' {
            return Err(ABORTED.to_string());
        }
        let text: String = s[1..s.len() - 1].iter().collect();
        Ok(str_to_bytes(&text))
    } else if s[0].is_ascii_digit() || ('A'..='F').contains(&s[0]) {
        let digits: Vec<char> = s.into_iter().filter(|&c| c != '.').collect();
        if !digits.len().is_multiple_of(2) {
            return Err(ABORTED.to_string());
        }
        digits
            .chunks(2)
            .map(|pair| {
                let text: String = ['$', pair[0], pair[1]].iter().collect();
                // two hexadecimal digits always fit in a byte
                delphi::str_to_int(&text)
                    .map(|v| v as u8)
                    .ok_or_else(|| format!("'{text}' is not a valid integer value"))
            })
            .collect()
    } else {
        Err(ABORTED.to_string())
    }
}

/// `RigCmds.pas, FlagsFromMask`: turns a mask written without flags into the
/// mask and the flags. In a text mask a dot stands for any character; in a
/// hexadecimal mask a zero byte stands for any byte.
fn flags_from_mask(mask: &mut [u8], char1: char) -> Vec<u8> {
    let mut flags = mask.to_vec();
    if char1 == '(' {
        for (m, f) in mask.iter_mut().zip(&mut flags) {
            if *m == b'.' {
                *m = 0;
                *f = 0;
            } else {
                *m = 0xFF;
            }
        }
    } else {
        for m in mask.iter_mut().filter(|m| **m != 0) {
            *m = 0xFF;
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> RigCommands {
        RigCommands::from_profile("TEST", &Profile::parse(text))
    }

    #[test]
    fn byte_strings() {
        assert_eq!(parse_bytes("FEFE94E0.03.FD"), Ok(vec![0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD]));
        assert_eq!(parse_bytes("(FA;)"), Ok(b"FA;".to_vec()));
        assert_eq!(parse_bytes("  00  "), Ok(vec![0]));
        assert_eq!(parse_bytes("0a.Ff"), Ok(vec![0x0A, 0xFF]));
        assert_eq!(parse_bytes(""), Ok(vec![]));
        assert_eq!(parse_bytes("F"), Ok(vec![]));
        assert_eq!(parse_bytes("()"), Ok(vec![]));
        assert_eq!(parse_bytes(".."), Err(ABORTED.to_string()));
        assert_eq!(parse_bytes("FEF"), Err(ABORTED.to_string()));
        assert_eq!(parse_bytes("(FA;"), Err(ABORTED.to_string()));
        assert_eq!(parse_bytes("fe"), Err(ABORTED.to_string()));
        assert_eq!(parse_bytes("pmFreq"), Err(ABORTED.to_string()));
        assert_eq!(parse_bytes("FE 1"), Err("'$ 1' is not a valid integer value".to_string()));
        assert_eq!(parse_bytes("0G"), Err("'$0G' is not a valid integer value".to_string()));
    }

    #[test]
    fn a_complete_description() {
        let cmds = load(
            "[INIT1]\nCommand=(AI0;)\nReplyLength=0\n\
             [pmFreqA]\nCommand=(FA...........;)\nValue=2|11|vfText|1|0\nReplyLength=0\n\
             [pmSplitOn]\nCommand=FEFE94E0.0F01.FD\nReplyLength=13\nValidate=FEFE94E00F01FD.FEFEE094FBFD\n\
             [STATUS1]\nCommand=(IF;)\nReplyEnd=(;)\nValidate=(IF...................................;)\n\
             Value1=2|11|vfText|1|0|pmFreq\nFlag1=(............................0.........)|pmRx\n\
             Flag2=(............................1.........)|pmTx\n",
        );
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);

        assert_eq!(cmds.init_cmd.len(), 1);
        assert_eq!(cmds.init_cmd[0].code, b"AI0;");

        let freq_a = cmds.write_cmd(RigParam::FreqA);
        assert_eq!(freq_a.code, b"FA...........;");
        assert_eq!(
            freq_a.value,
            ParamValue { start: 2, len: 11, format: ValueFormat::Text, mult: 1.0, add: 0.0, param: RigParam::None }
        );

        let split = cmds.write_cmd(RigParam::SplitOn);
        assert_eq!(split.reply_length, 13);
        assert_eq!(
            split.validation.flags,
            [0xFE, 0xFE, 0x94, 0xE0, 0x0F, 0x01, 0xFD, 0xFE, 0xFE, 0xE0, 0x94, 0xFB, 0xFD]
        );
        assert_eq!(split.validation.mask, [0xFF; 13]);

        let status = &cmds.status_cmd[0];
        assert_eq!(status.reply_end, b";");
        assert_eq!(status.validation.mask.len(), 38);
        assert_eq!(&status.validation.mask[..3], [0xFF, 0xFF, 0x00]);
        assert_eq!(&status.validation.flags[..3], [b'I', b'F', 0x00]);
        assert_eq!(status.values[0].param, RigParam::Freq);
        assert_eq!(status.flags.len(), 2);
        assert_eq!(status.flags[1].param, RigParam::Tx);
        assert_eq!(status.flags[1].mask[28], 0xFF);
        assert_eq!(status.flags[1].flags[28], b'1');

        assert_eq!(cmds.readable_params.names(), "pmFreq,pmRx,pmTx");
        assert_eq!(cmds.writeable_params.names(), "pmFreqA,pmSplitOn");
    }

    #[test]
    fn mask_with_flags_and_parameter() {
        let cmds = load(
            "[STATUS1]\nCommand=00000000.03\nReplyLength=5\n\
             Flag1=0000000000|0000000000|pmVfoAA\nFlag2=00000000FF|0000000001|pmCW_U\n",
        );
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
        let flag = &cmds.status_cmd[0].flags[1];
        assert_eq!(flag.mask, [0, 0, 0, 0, 0xFF]);
        assert_eq!(flag.flags, [0, 0, 0, 0, 1]);
        assert_eq!(flag.param, RigParam::CwU);
    }

    #[test]
    fn a_hexadecimal_mask_without_flags_ignores_zero_bytes() {
        let cmds = load("[pmRx]\nCommand=FEFE\nReplyLength=4\nValidate=FE00.00FD\n");
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
        let v = &cmds.write_cmd(RigParam::Rx).validation;
        assert_eq!(v.mask, [0xFF, 0, 0, 0xFF]);
        assert_eq!(v.flags, [0xFE, 0, 0, 0xFD]);
    }

    #[test]
    fn sections_without_entries_are_skipped() {
        let cmds = load("[INIT]\n;not required\n[pmFreqA]\nnot supported\n[STATUS]\n");
        assert!(cmds.log.is_empty());
        assert!(cmds.init_cmd.is_empty() && cmds.status_cmd.is_empty());
        assert!(cmds.writeable_params.is_empty());
    }

    #[test]
    fn problems_are_logged_as_omnirig_logs_them() {
        let cmds = load(
            "[pmBogus]\nCommand=00\n\
             [INIT]\nCommand=00\nValue=1|1|vfText|1|0\n\
             [pmFreq]\nCommand=(FA;)\n\
             [pmRx]\nCommand=(RX;)\nValue=0|2|vfText|1|0\n\
             [pmTx]\nCommand=FEF\nReplyLength=-1\nReplyEnd=zz\nValidate=FE|FD|FC|FB\n\
             [pmFreqA]\nCommand=(FA;)\nValue=0|2|vfBcdL|1|0|pmFreq\n\
             [pmFreqB]\nCommand=(FB;)\nValue=a|b|vfText|c|d\n\
             [pmPitch]\nCommand=(PT;)\nValue=0|2|vfText|1|0|x|y\n\
             [STATUS1]\nCommand=(IF;)\n\
             [STATUS2]\nCommand=(IF;)\nReplyLength=5\nValue1=0|2|vfText|1|0\nValue2=0|2|vfText|1|0|pmRx\n\
             Value3=5|2|vfText|0|0|pmFreq\nFlag1=(IF...)\nFlag2=(IF)|pmRx\nFlag3=(IF...)|(IF)|pmRx\n\
             [pmVfoA]\nCommand=(FR0;)\nReplyLength=2\nReplyEnd=(;)\nValidate=(OK)|pmRx\n\
             [pmVfoB]\nCommand=(FR1;)\nReplyEnd=(;)\nValidate=(OK)\n",
        );
        assert_eq!(
            cmds.log,
            [
                "[pmBogus].:  invalid parameter name ",
                "[INIT].Value:  invalid entry name ",
                "[pmFreq].Value:  Value is missing in \"\"",
                "[pmRx].Value:  parameter does not require a value ",
                "[pmTx].Command:  invalid byte string in \"FEF\"",
                "[pmTx].Command:  command code is missing in \"FEF\"",
                "[pmTx].ReplyLength:  invalid integer in \"-1\"",
                "[pmTx].ReplyEnd:  invalid byte string in \"zz\"",
                "[pmTx].Validate:  invalid mask in \"FE|FD|FC|FB\"",
                "[pmFreqA].Value:  invalid format name in \"0|2|vfBcdL|1|0|pmFreq\"",
                "[pmFreqA].Value:  parameter name is not allowed in \"0|2|vfBcdL|1|0|pmFreq\"",
                "[pmFreqB].Value:  invalid Start value in \"a|b|vfText|c|d\"",
                "[pmFreqB].Value:  invalid Length value in \"a|b|vfText|c|d\"",
                "[pmFreqB].Value:  invalid Multiplier value in \"a|b|vfText|c|d\"",
                "[pmFreqB].Value:  invalid Add value in \"a|b|vfText|c|d\"",
                "[pmFreqB].Value:  Value is missing in \"a|b|vfText|c|d\"",
                "[pmPitch].Value:  invalid syntax in \"0|2|vfText|1|0|x|y\"",
                "[STATUS1].:  ReplyLength or ReplyEnd must be specified ",
                "[STATUS1].:  at least one ValueNN or FlagNN must be defined ",
                "[STATUS2].Value1:  parameter name is missing in \"0|2|vfText|1|0\"",
                "[STATUS2].Value2:  parameter must be of numeric type in \"0|2|vfText|1|0|pmRx\"",
                "[STATUS2].Value3:  invalid Start value in \"5|2|vfText|0|0|pmFreq\"",
                "[STATUS2].Value3:  invalid Length value in \"5|2|vfText|0|0|pmFreq\"",
                "[STATUS2].Value3:  invalid Multiplier value in \"5|2|vfText|0|0|pmFreq\"",
                "[STATUS2].Flag1:  parameter name is missing in \"(IF...)\"",
                "[STATUS2].Flag2:  mask length <> ReplyLength in \"(IF)|pmRx\"",
                "[STATUS2].Flag3:  incorrect mask length in \"(IF...)|(IF)|pmRx\"",
                "[pmVfoA].Validate:  parameter name is not allowed in \"(OK)|pmRx\"",
                "[pmVfoA].Validate:  mask does not end with ReplyEnd in \"(OK)|pmRx\"",
                "[pmVfoB].Validate:  mask does not end with ReplyEnd in \"(OK)\"",
            ]
        );
        // nothing with a problem is kept
        assert!(cmds.init_cmd.is_empty() && cmds.status_cmd.is_empty());
        assert!(cmds.writeable_params.is_empty());
    }

    #[test]
    fn a_write_value_is_checked_against_the_command_length() {
        // OmniRig passes over it: ValidateValue returns at once for a value
        // without a parameter name, and a value of a write command has none
        let cmds = load("[pmFreq]\nCommand=(FA;)\nValue=10|20|vfText|0|0\n");
        assert_eq!(
            cmds.log,
            [
                "[pmFreq].Value:  invalid Start value in \"10|20|vfText|0|0\"",
                "[pmFreq].Value:  invalid Length value in \"10|20|vfText|0|0\"",
                "[pmFreq].Value:  invalid Multiplier value in \"10|20|vfText|0|0\"",
            ]
        );
        assert!(cmds.writeable_params.is_empty());
        let cmds = load("[pmFreq]\nCommand=(FA...........;)\nValue=2|11|vfText|1|0\n");
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
    }

    #[test]
    fn the_first_of_repeated_sections_and_keys_is_loaded_each_time() {
        let cmds = load(
            "[pmRit0]\nCommand=(RC;)\n[pmRit0]\nCommand=(XX;)\n\
             [STATUS1]\nCommand=(IF;)\nReplyLength=3\nFlag8=(A..)|pmRx\nFlag8=(B..)|pmTx\n\
             [STATUS1]\nCommand=(ZZ;)\nReplyLength=3\nFlag1=(C..)|pmAM\n",
        );
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
        assert_eq!(cmds.write_cmd(RigParam::Rit0).code, b"RC;");
        assert_eq!(cmds.status_cmd.len(), 2);
        assert_eq!(cmds.status_cmd[1].code, b"IF;");
        assert_eq!(cmds.status_cmd[0].flags.len(), 2);
        assert_eq!(cmds.status_cmd[0].flags[1].param, RigParam::Rx);
        assert_eq!(cmds.readable_params.names(), "pmRx");
    }

    #[test]
    fn an_empty_flag_is_kept_and_makes_pm_none_readable() {
        let cmds = load("[STATUS1]\nCommand=(IF;)\nReplyLength=3\nFlag1=\nFlag2=(A..)|pmRx\n");
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
        assert_eq!(cmds.status_cmd[0].flags.len(), 2);
        assert_eq!(cmds.readable_params.names(), "pmNone,pmRx");
    }

    #[test]
    fn a_section_named_pm_none_is_a_write_command() {
        let cmds = load("[pmNone]\nCommand=(XX;)\n");
        assert!(cmds.log.is_empty());
        assert_eq!(cmds.writeable_params.to_int(), 1);
    }

    #[test]
    fn a_bad_flag_or_a_short_value_is_logged() {
        // OmniRig stops the loading at these and lists a rig without commands
        for flag in ["FEF|pmRx", "(A..)|pmBogus", "(A..)|pmNone", "F|pmRx", "(A)|(B)|pmRx|x"] {
            let cmds = load(&format!("[STATUS1]\nCommand=(IF;)\nReplyLength=3\nFlag1={flag}\n"));
            assert_eq!(cmds.log[0], format!("[STATUS1].Flag1:  invalid mask in \"{flag}\""));
            assert!(cmds.status_cmd.is_empty());
        }
        let cmds = load("[pmFreq]\nCommand=(FA;)\nValue=1|2\n");
        assert_eq!(cmds.log[0], "[pmFreq].Value:  invalid syntax in \"1|2\"");
        assert_eq!(cmds.writeable_params, RigParamSet::EMPTY);
        let cmds = load("[STATUS1]\nCommand=(IF;)\nReplyLength=3\nValue1=1\n");
        assert_eq!(cmds.log[0], "[STATUS1].Value1:  invalid syntax in \"1\"");
        assert!(cmds.status_cmd.is_empty());
        // and so are three or four fields
        let cmds = load("[pmFreq]\nCommand=(FA;)\nValue=1|2|vfText\n");
        assert_eq!(
            cmds.log,
            [
                "[pmFreq].Value:  invalid syntax in \"1|2|vfText\"",
                "[pmFreq].Value:  invalid Multiplier value in \"1|2|vfText\"",
                "[pmFreq].Value:  invalid Add value in \"1|2|vfText\"",
            ]
        );
    }

    #[test]
    fn the_first_character_of_a_mask_decides_how_flags_are_inferred() {
        // a space before the text mask: the dots are not wildcards any more
        let cmds = load("[pmRx]\nCommand=(RX;)\nReplyLength=4\nValidate=\" (R..;)\"\n");
        assert!(cmds.log.is_empty(), "{:?}", cmds.log);
        let v = &cmds.write_cmd(RigParam::Rx).validation;
        assert_eq!(v.mask, [0xFF; 4]);
        assert_eq!(v.flags, b"R..;");
    }

    #[test]
    fn multipliers_must_fit_single_precision() {
        assert_eq!(parse_single("0.1"), Some(0.1));
        assert_eq!(parse_single("1e39"), None);
        assert_eq!(parse_single("1e-50"), Some(0.0));
        assert_eq!(parse_single("x"), None);
    }
}
