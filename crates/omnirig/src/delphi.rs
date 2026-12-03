// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! The routines of the Delphi run-time library that OmniRig relies on.
//!
//! OmniRig 1.20 is a Win32 program built with range and overflow checks off
//! (`OmniRig.cfg`: `-$R-`, `-$Q-`). What a rig description means is in part
//! what these routines accept, so they are reproduced here rather than
//! replaced with the nearest Rust equivalent.

/// `SysUtils.StrToInt` over `System._ValLong` of the Win32 run-time library.
///
/// Leading spaces are skipped, then come an optional sign and either decimal
/// digits or a hexadecimal number after `$`, `x`, `X`, `0x` or `0X`. Anything
/// after the number, a space included, is an error, and so is a value that
/// does not fit in 32 bits. A hexadecimal number may use all 32 bits:
/// `$FFFFFFFF` is -1.
pub fn str_to_int(s: &str) -> Option<i32> {
    let mut chars = s.chars().peekable();
    while chars.peek() == Some(&' ') {
        chars.next();
    }
    let mut negative = false;
    match chars.peek() {
        Some('-') => {
            negative = true;
            chars.next();
        }
        Some('+') => {
            chars.next();
        }
        _ => {}
    }

    let mut hex = false;
    let mut has_digit = false;
    match chars.peek() {
        Some('$' | 'x' | 'X') => {
            hex = true;
            chars.next();
        }
        Some('0') => {
            chars.next();
            match chars.peek() {
                Some('x' | 'X') => {
                    hex = true;
                    chars.next();
                }
                None => return Some(0),
                Some(_) => has_digit = true,
            }
        }
        _ => {}
    }

    let mut value: u32 = 0;
    if hex {
        for c in chars {
            let digit = c.to_digit(16)?;
            if value > 0x0FFF_FFFF {
                return None;
            }
            value = (value << 4) + digit;
            has_digit = true;
        }
        if !has_digit {
            return None;
        }
        let value = value as i32;
        return Some(if negative { value.wrapping_neg() } else { value });
    }

    for c in chars {
        if !c.is_ascii_digit() {
            return None;
        }
        if value > 0x7FFF_FFFF / 10 {
            return None;
        }
        value = value * 10 + (c as u32 - '0' as u32);
        has_digit = true;
    }
    if !has_digit {
        return None;
    }
    if negative {
        // -2147483648 is the one value whose magnitude does not fit
        if value > 0x8000_0000 { None } else { Some((value as i32).wrapping_neg()) }
    } else if value > 0x7FFF_FFFF {
        None
    } else {
        Some(value as i32)
    }
}

/// `SysUtils.StrToIntDef`.
pub fn str_to_int_def(s: &str, default: i32) -> i32 {
    str_to_int(s).unwrap_or(default)
}

/// `SysUtils.StrToFloat` (`TextToFloat`) with `.` as the decimal separator.
///
/// Spaces around the number are skipped. The number is an optional sign,
/// digits, an optional `.` with more digits, and an optional exponent after
/// `E` or `e`. A lone `.` is accepted and is zero, as in Delphi.
pub fn str_to_float(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i] == b' ' {
        i += 1;
    }
    let mut text = String::new();
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        text.push(b[i] as char);
        i += 1;
    }
    let start = i;
    text.push('0');
    while i < b.len() && b[i].is_ascii_digit() {
        text.push(b[i] as char);
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        text.push('.');
        while i < b.len() && b[i].is_ascii_digit() {
            text.push(b[i] as char);
            i += 1;
        }
        text.push('0');
    }
    if i == start {
        return None;
    }
    if i < b.len() && (b[i] == b'E' || b[i] == b'e') {
        i += 1;
        text.push('e');
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            text.push(b[i] as char);
            i += 1;
        }
        // Delphi stops reading the exponent once it reaches 500
        let mut exponent = 0;
        text.push('0');
        while i < b.len() && b[i].is_ascii_digit() && exponent < 500 {
            exponent = exponent * 10 + (b[i] - b'0') as u32;
            text.push(b[i] as char);
            i += 1;
        }
    }
    while i < b.len() && b[i] == b' ' {
        i += 1;
    }
    if i != b.len() {
        return None;
    }
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `System.Round`: to the nearest integer, halves to the even one.
///
/// `None` stands for the floating point exception that Delphi raises when the
/// value is not a number or does not fit in 64 bits.
pub fn round(x: f64) -> Option<i64> {
    let r = x.round_ties_even();
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&r) { Some(r as i64) } else { None }
}

/// `Format('%.0Nd', [Value])`: decimal digits padded with zeros on the left
/// to at least `digits` digits; the sign is not counted.
pub fn format_int(value: i32, digits: usize) -> String {
    let magnitude = value.unsigned_abs();
    if value < 0 { format!("-{magnitude:0digits$}") } else { format!("{magnitude:0digits$}") }
}

/// `SysUtils.Trim`: removes the characters up to and including the space,
/// control characters among them, from both ends.
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// `SysUtils.UpperCase`: upper case of the letters `a` to `z` only.
pub fn upper_case(s: &str) -> String {
    s.to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn str_to_int_reads_decimal_numbers() {
        assert_eq!(str_to_int("0"), Some(0));
        assert_eq!(str_to_int("14074000"), Some(14_074_000));
        assert_eq!(str_to_int("00014074000"), Some(14_074_000));
        assert_eq!(str_to_int("+25"), Some(25));
        assert_eq!(str_to_int("-0050"), Some(-50));
        assert_eq!(str_to_int("  42"), Some(42));
        assert_eq!(str_to_int("-0"), Some(0));
    }

    #[test]
    fn str_to_int_rejects_what_delphi_rejects() {
        assert_eq!(str_to_int(""), None);
        assert_eq!(str_to_int("   "), None);
        assert_eq!(str_to_int("-"), None);
        assert_eq!(str_to_int("42 "), None);
        assert_eq!(str_to_int("4 2"), None);
        assert_eq!(str_to_int("\t42"), None);
        assert_eq!(str_to_int("12a"), None);
        assert_eq!(str_to_int("1.5"), None);
        assert_eq!(str_to_int("$"), None);
        assert_eq!(str_to_int("0x"), None);
        assert_eq!(str_to_int("0 "), None);
    }

    #[test]
    fn str_to_int_keeps_the_32_bit_range() {
        assert_eq!(str_to_int("2147483647"), Some(i32::MAX));
        assert_eq!(str_to_int("2147483648"), None);
        assert_eq!(str_to_int("-2147483648"), Some(i32::MIN));
        assert_eq!(str_to_int("-2147483649"), None);
        assert_eq!(str_to_int("9999999999"), None);
    }

    #[test]
    fn str_to_int_reads_hexadecimal_numbers() {
        assert_eq!(str_to_int("$1A"), Some(26));
        assert_eq!(str_to_int("0x1a"), Some(26));
        assert_eq!(str_to_int("0X1A"), Some(26));
        assert_eq!(str_to_int("x1A"), Some(26));
        assert_eq!(str_to_int("-$10"), Some(-16));
        assert_eq!(str_to_int("$FFFFFFFF"), Some(-1));
        assert_eq!(str_to_int("$100000000"), None);
        assert_eq!(str_to_int("$1G"), None);
    }

    #[test]
    fn str_to_float_reads_what_rig_files_contain() {
        assert_eq!(str_to_float("1"), Some(1.0));
        assert_eq!(str_to_float("0.1"), Some(0.1));
        assert_eq!(str_to_float("00"), Some(0.0));
        assert_eq!(str_to_float("-127.5"), Some(-127.5));
        assert_eq!(str_to_float("2.362205"), Some(2.362205));
        assert_eq!(str_to_float(" 10 "), Some(10.0));
        assert_eq!(str_to_float(".5"), Some(0.5));
        assert_eq!(str_to_float("5."), Some(5.0));
        assert_eq!(str_to_float("1e3"), Some(1000.0));
        assert_eq!(str_to_float("1E-2"), Some(0.01));
        assert_eq!(str_to_float("."), Some(0.0));
    }

    #[test]
    fn str_to_float_rejects_what_delphi_rejects() {
        assert_eq!(str_to_float(""), None);
        assert_eq!(str_to_float("-"), None);
        assert_eq!(str_to_float("1,5"), None);
        assert_eq!(str_to_float("1 000"), None);
        assert_eq!(str_to_float("abc"), None);
        assert_eq!(str_to_float("inf"), None);
        assert_eq!(str_to_float("nan"), None);
        assert_eq!(str_to_float("1e5000"), None);
        assert_eq!(str_to_float("0x10"), None);
    }

    #[test]
    fn round_is_bankers_rounding() {
        assert_eq!(round(0.5), Some(0));
        assert_eq!(round(1.5), Some(2));
        assert_eq!(round(2.5), Some(2));
        assert_eq!(round(-0.5), Some(0));
        assert_eq!(round(-1.5), Some(-2));
        assert_eq!(round(2.4999), Some(2));
        assert_eq!(round(1e30), None);
        assert_eq!(round(f64::NAN), None);
    }

    #[test]
    fn format_int_pads_with_zeros() {
        assert_eq!(format_int(14_074_000, 11), "00014074000");
        assert_eq!(format_int(-50, 4), "-0050");
        assert_eq!(format_int(123_456, 4), "123456");
        assert_eq!(format_int(0, 0), "0");
        assert_eq!(format_int(i32::MIN, 3), "-2147483648");
    }

    #[test]
    fn trim_removes_control_characters() {
        assert_eq!(trim(" \t 14.2\r\n"), "14.2");
        assert_eq!(trim(""), "");
    }
}
