// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, ByteFuns.pas and Lib/AlStrLst.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Byte array helpers and the delimited text of `TAlStringList`.

/// `ByteFuns.pas, BytesAnd`. The result is as long as the shorter array.
pub fn bytes_and(arr1: &[u8], arr2: &[u8]) -> Vec<u8> {
    arr1.iter().zip(arr2).map(|(a, b)| a & b).collect()
}

/// `ByteFuns.pas, BytesToHex`.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// `ByteFuns.pas, StrToBytes`: the characters of an `AnsiString` as bytes.
///
/// The strings of this crate hold one character per byte of the file they
/// came from; a character that is not a byte becomes `?`, as it does when
/// Windows converts it to the ANSI code page.
pub fn str_to_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect()
}

/// `ByteFuns.pas, BytesToStr`.
pub fn bytes_to_str(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// `Lib/AlStrLst.pas, TAlStringList.SetDelimText` with the `|` delimiter.
///
/// Fields are not trimmed. A control character ends a field. A field that
/// starts with `"` runs to the closing quote, and `""` inside is one quote.
pub fn split_delim_text(text: &str) -> Vec<String> {
    const DELIMITER: char = '|';
    let is_control = |c: char| ('\u{1}'..='\u{1f}').contains(&c);
    let p: Vec<char> = text.chars().take_while(|&c| c != '\0').collect();
    let mut list = Vec::new();
    let mut i = 0;
    while i < p.len() && is_control(p[i]) {
        i += 1;
    }
    while i < p.len() {
        let mut field = String::new();
        if p[i] == '"' {
            // AnsiExtractQuotedStr
            i += 1;
            while i < p.len() {
                if p[i] == '"' {
                    i += 1;
                    if i < p.len() && p[i] == '"' {
                        field.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    field.push(p[i]);
                    i += 1;
                }
            }
        } else {
            while i < p.len() && p[i] >= ' ' && p[i] != DELIMITER {
                field.push(p[i]);
                i += 1;
            }
        }
        list.push(field);
        while i < p.len() && is_control(p[i]) {
            i += 1;
        }
        if i < p.len() && p[i] == DELIMITER {
            i += 1;
            while i < p.len() && is_control(p[i]) {
                i += 1;
            }
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_and_masks_each_byte() {
        assert_eq!(bytes_and(&[0xFE, 0x12, 0xFF], &[0xFF, 0x0F, 0x00]), [0xFE, 0x02, 0x00]);
        assert_eq!(bytes_and(&[1, 2, 3], &[0xFF]), [1]);
    }

    #[test]
    fn hex_is_upper_case_without_separators() {
        assert_eq!(bytes_to_hex(&[0xFE, 0xFE, 0x94, 0xE0, 0x03, 0xFD]), "FEFE94E003FD");
        assert_eq!(bytes_to_hex(&[]), "");
    }

    #[test]
    fn strings_and_bytes_map_one_to_one() {
        assert_eq!(str_to_bytes("FA;"), b"FA;");
        assert_eq!(str_to_bytes("\u{e9}"), [0xE9]);
        assert_eq!(str_to_bytes("\u{2014}"), b"?");
        assert_eq!(bytes_to_str(&[0x46, 0xE9]), "F\u{e9}");
    }

    #[test]
    fn delim_text_splits_on_the_bar() {
        assert_eq!(split_delim_text("5|5|vfBcdLU|1|0"), ["5", "5", "vfBcdLU", "1", "0"]);
        assert_eq!(split_delim_text("0|4|vfText|1|0|pmFreq"), ["0", "4", "vfText", "1", "0", "pmFreq"]);
        assert_eq!(split_delim_text(""), [] as [&str; 0]);
        assert_eq!(split_delim_text("FEFE"), ["FEFE"]);
    }

    #[test]
    fn delim_text_keeps_spaces_and_empty_fields() {
        assert_eq!(split_delim_text("a| b |c"), ["a", " b ", "c"]);
        assert_eq!(split_delim_text("a||b"), ["a", "", "b"]);
        assert_eq!(split_delim_text("|a"), ["", "a"]);
        // no empty field after the last delimiter
        assert_eq!(split_delim_text("a|b|"), ["a", "b"]);
    }

    #[test]
    fn delim_text_handles_quotes_and_control_characters() {
        assert_eq!(split_delim_text("\"a|b\"|c"), ["a|b", "c"]);
        assert_eq!(split_delim_text("\"say \"\"hi\"\"\"|x"), ["say \"hi\"", "x"]);
        assert_eq!(split_delim_text("\"open"), ["open"]);
        assert_eq!(split_delim_text("a\tb|c"), ["a", "b", "c"]);
        assert_eq!(split_delim_text("\t a"), [" a"]);
    }
}
