// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, RigObj.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Numbers in commands and replies: `TRig.FormatValue` and
//! `TRig.UnformatValue` with the conversions they call.
//!
//! An `Err` is the message of the exception that Pascal raises at that point.

use crate::bytes::bytes_to_str;
use crate::commands::ParamValue;
use crate::delphi;
use crate::params::ValueFormat;

const INVALID_OP: &str = "Invalid floating point operation";
const ACCESS_VIOLATION: &str = "Access violation";

/// What the routines of this module write to the debug log.
pub type Log<'a> = &'a mut dyn FnMut(String);

/// `Round(AValue * Mult + Add)` into a 32 bit integer, without range checks.
fn scale(value: i32, info: &ParamValue) -> Result<i32, String> {
    delphi::round(value as f64 * info.mult + info.add).map(|v| v as i32).ok_or_else(|| INVALID_OP.to_string())
}

/// `RigObj.pas, TRig.FormatValue`: the bytes of a value in a command.
pub fn format_value(rig_number: i32, a_value: i32, info: &ParamValue, log: Log) -> Result<Vec<u8>, String> {
    let value = scale(a_value, info)?;
    let len = usize::try_from(info.len).map_err(|_| "Range check error".to_string())?;
    let mut result = vec![0u8; len];

    if matches!(info.format, ValueFormat::BcdLU | ValueFormat::BcdBU) && value < 0 {
        log(format!("RIG{rig_number}: {{!}}user passed invalid value: {a_value}"));
        return Ok(result);
    }

    match info.format {
        ValueFormat::Text => to_text(&mut result, value)?,
        ValueFormat::BinL => to_bin_l(&mut result, value),
        ValueFormat::BinB => to_bin_b(&mut result, value),
        ValueFormat::BcdLU => to_bcd_lu(&mut result, value)?,
        ValueFormat::BcdLS => to_bcd_ls(&mut result, value)?,
        ValueFormat::BcdBU => to_bcd_bu(&mut result, value)?,
        ValueFormat::BcdBS => to_bcd_bs(&mut result, value)?,
        ValueFormat::Yaesu => to_yaesu(&mut result, value)?,
        ValueFormat::DPIcom => to_dp_icom(&mut result, value),
        ValueFormat::TextUD => to_text_ud(&mut result, value)?,
        ValueFormat::Float => to_float()?,
        ValueFormat::None => {}
    }
    Ok(result)
}

/// `RigObj.pas, TRig.ToText`: ASCII codes of the digits, zeros on the left.
///
/// Pascal copies the whole text even when it has more digits than the field;
/// what stays in the field is the start of the text.
fn to_text(arr: &mut [u8], value: i32) -> Result<(), String> {
    let mut len = arr.len() as i32;
    if value < 0 {
        len -= 1;
    }
    let digits =
        usize::try_from(len).map_err(|_| format!("Format '%.0{len}d' invalid or incompatible with argument"))?;
    if arr.is_empty() {
        return Err(ACCESS_VIOLATION.to_string());
    }
    let s = delphi::format_int(value, digits);
    let n = arr.len();
    arr.copy_from_slice(&s.as_bytes()[..n]);
    Ok(())
}

/// `FloatToStrF(F, ffFixed, 10, 6)` of a single precision number: six
/// decimals, a half rounded away from zero.
fn fixed6(f: f32) -> String {
    let bits = f.to_bits();
    let exponent = ((bits >> 23) & 0xFF) as i32;
    let fraction = (bits & 0x7F_FFFF) as u128;
    // |f| = mantissa * 2^power
    let (mantissa, power) = if exponent == 0 { (fraction, -149) } else { (fraction | 0x80_0000, exponent - 150) };
    let scaled = mantissa * 1_000_000;
    let millionths = if power >= 0 {
        scaled << power
    } else if -power >= 100 {
        0
    } else {
        (scaled + (1 << (-power - 1))) >> -power
    };
    let sign = if f < 0.0 && millionths > 0 { "-" } else { "" };
    format!("{sign}{}.{:06}", millionths / 1_000_000, millionths % 1_000_000)
}

/// `RigObj.pas, TRig.ToDPIcom`: megahertz with a decimal point. The division
/// is done in single precision, as in Pascal.
fn to_dp_icom(arr: &mut [u8], value: i32) {
    let f = (value as f64 / 1_000_000.0) as f32;
    let s = format!("{}{}", "0".repeat(arr.len()), fixed6(f));
    let n = arr.len();
    arr.copy_from_slice(&s.as_bytes()[s.len() - n..]);
}

/// `RigObj.pas, TRig.ToTextUD`: `U` or `D` for the sign, then the digits.
fn to_text_ud(arr: &mut [u8], value: i32) -> Result<(), String> {
    if arr.is_empty() {
        return Err(ACCESS_VIOLATION.to_string());
    }
    let s = format!("{}{}", "0".repeat(arr.len()), value.wrapping_abs());
    arr[0] = if value >= 0 { b'U' } else { b'D' };
    let n = arr.len() - 1;
    arr[1..].copy_from_slice(&s.as_bytes()[s.len() - n..]);
    Ok(())
}

/// `RigObj.pas, TRig.ToBinL`: integer, little endian.
fn to_bin_l(arr: &mut [u8], value: i32) {
    let n = arr.len().min(4);
    arr[..n].copy_from_slice(&value.to_le_bytes()[..n]);
}

/// `RigObj.pas, TRig.ToBinB`: integer, big endian.
fn to_bin_b(arr: &mut [u8], value: i32) {
    to_bin_l(arr, value);
    arr.reverse();
}

/// `RigObj.pas, TRig.ToBcdBU`: BCD, big endian, unsigned.
fn to_bcd_bu(arr: &mut [u8], value: i32) -> Result<(), String> {
    let mut chars = vec![0u8; arr.len() * 2];
    to_text(&mut chars, value)?;
    for (i, byte) in arr.iter_mut().enumerate() {
        *byte = (((chars[i * 2] as i32 - b'0' as i32) << 4) | (chars[i * 2 + 1] as i32 - b'0' as i32)) as u8;
    }
    Ok(())
}

/// `RigObj.pas, TRig.ToBcdLU`: BCD, little endian, unsigned.
fn to_bcd_lu(arr: &mut [u8], value: i32) -> Result<(), String> {
    to_bcd_bu(arr, value)?;
    arr.reverse();
    Ok(())
}

/// `RigObj.pas, TRig.ToBcdLS`: BCD, little endian, the sign in the high byte
/// (00 or FF).
fn to_bcd_ls(arr: &mut [u8], value: i32) -> Result<(), String> {
    to_bcd_lu(arr, value.wrapping_abs())?;
    if value < 0 {
        *arr.last_mut().ok_or(ACCESS_VIOLATION)? = 0xFF;
    }
    Ok(())
}

/// `RigObj.pas, TRig.ToBcdBS`: BCD, big endian, signed.
fn to_bcd_bs(arr: &mut [u8], value: i32) -> Result<(), String> {
    to_bcd_bu(arr, value.wrapping_abs())?;
    if value < 0 {
        arr[0] = 0xFF;
    }
    Ok(())
}

/// `RigObj.pas, TRig.ToYaesu`: the top bit of the first byte is the sign,
/// the rest is the absolute value, big endian.
fn to_yaesu(arr: &mut [u8], value: i32) -> Result<(), String> {
    to_bin_b(arr, value.wrapping_abs());
    if value < 0 {
        *arr.first_mut().ok_or(ACCESS_VIOLATION)? |= 0x80;
    }
    Ok(())
}

/// `RigObj.pas, TRig.ToFloat`. It calls `Format('%.2f', [Length(Arr), Value])`,
/// which Delphi rejects because the argument is an integer, so OmniRig 1.20
/// cannot write a `vfFloat` value.
fn to_float() -> Result<(), String> {
    Err("Format '%.2f' invalid or incompatible with argument".to_string())
}

/// `RigObj.pas, TRig.UnformatValue`: the value in a reply.
pub fn unformat_value(rig_number: i32, data: &[u8], info: &ParamValue, log: Log) -> Result<i32, String> {
    // Copy(AData, Start, Len)
    let start = (info.start.max(0) as usize).min(data.len());
    let end = (start + info.len.max(0) as usize).min(data.len());
    let mut data = data[start..end].to_vec();
    if data.is_empty() || data.len() as i32 != info.len {
        log(format!("RIG{rig_number}: {{!}}reply too short"));
        return Err("Operation aborted".to_string());
    }

    let invalid_reply = |log: Log| {
        log(format!("RIG{rig_number}: {{!}}invalid reply"));
        "invalid reply".to_string()
    };
    let invalid_bcd = |log: Log| {
        log(format!("RIG{rig_number}: {{!}}invalid BCD value"));
        "invalid BCD value".to_string()
    };

    let result = match info.format {
        ValueFormat::Text => from_text(&data).ok_or_else(|| invalid_reply(log))?,
        ValueFormat::BinL => from_bin_l(&data),
        ValueFormat::BinB => from_bin_b(&mut data),
        ValueFormat::BcdLU => from_bcd_lu(&mut data).ok_or_else(|| invalid_bcd(log))?,
        ValueFormat::BcdLS => from_bcd_ls(&mut data).ok_or_else(|| invalid_bcd(log))?,
        ValueFormat::BcdBU => from_bcd_bu(&data).ok_or_else(|| invalid_bcd(log))?,
        ValueFormat::BcdBS => from_bcd_bs(&mut data).ok_or_else(|| invalid_bcd(log))?,
        ValueFormat::DPIcom => from_dp_icom(&data).ok_or_else(|| invalid_reply(log))?,
        ValueFormat::Float => from_float(&data).ok_or_else(|| invalid_reply(log))?,
        // Pascal's `else` branch: vfYaesu, and also vfNone and vfTextUD
        ValueFormat::Yaesu | ValueFormat::None | ValueFormat::TextUD => from_yaesu(&mut data),
    };

    scale(result, info)
}

/// `RigObj.pas, TRig.FromText`. The text goes through `StrToInt`, which also
/// takes a sign, leading spaces and hexadecimal numbers.
fn from_text(data: &[u8]) -> Option<i32> {
    delphi::str_to_int(&bytes_to_str(data))
}

/// `RigObj.pas, TRig.FromDPIcom`: megahertz with a decimal point; the text
/// ends at the first character that is not a digit, a point or a space.
fn from_dp_icom(data: &[u8]) -> Option<i32> {
    let end = data.iter().position(|b| !(b.is_ascii_digit() || *b == b'.' || *b == b' ')).unwrap_or(data.len());
    let megahertz = delphi::str_to_float(delphi::trim(&bytes_to_str(&data[..end])))?;
    delphi::round(1e6 * megahertz).map(|v| v as i32)
}

/// `RigObj.pas, TRig.FromBinL`. The sign is extended if the value is shorter
/// than four bytes; of a longer value the first four bytes are used.
fn from_bin_l(data: &[u8]) -> i32 {
    let fill = if data[data.len() - 1] & 0x80 == 0x80 { 0xFF } else { 0 };
    let mut b = [fill; 4];
    let n = data.len().min(4);
    b[..n].copy_from_slice(&data[..n]);
    i32::from_le_bytes(b)
}

/// `RigObj.pas, TRig.FromBinB`.
fn from_bin_b(data: &mut [u8]) -> i32 {
    data.reverse();
    from_bin_l(data)
}

/// `RigObj.pas, TRig.FromBcdBU`: the digits go through `StrToInt`, so a
/// nibble above 9 and a value above 2147483647 are errors.
fn from_bcd_bu(data: &[u8]) -> Option<i32> {
    let s: String = data.iter().flat_map(|b| [(b'0' + (b >> 4)) as char, (b'0' + (b & 0x0F)) as char]).collect();
    delphi::str_to_int(&s)
}

/// `RigObj.pas, TRig.FromBcdLU`.
fn from_bcd_lu(data: &mut [u8]) -> Option<i32> {
    data.reverse();
    from_bcd_bu(data)
}

/// `RigObj.pas, TRig.FromBcdBS`: any sign byte but zero means minus.
fn from_bcd_bs(data: &mut [u8]) -> Option<i32> {
    let sign: i32 = if data[0] == 0 { 1 } else { -1 };
    data[0] = 0;
    Some(sign.wrapping_mul(from_bcd_bu(data)?))
}

/// `RigObj.pas, TRig.FromBcdLS`.
fn from_bcd_ls(data: &mut [u8]) -> Option<i32> {
    data.reverse();
    from_bcd_bs(data)
}

/// `RigObj.pas, TRig.FromYaesu`.
fn from_yaesu(data: &mut [u8]) -> i32 {
    let sign: i32 = if data[0] & 0x80 == 0 { 1 } else { -1 };
    data[0] &= 0x7F;
    sign.wrapping_mul(from_bin_b(data))
}

/// `RigObj.pas, TRig.FromFloat`.
fn from_float(data: &[u8]) -> Option<i32> {
    let value = delphi::str_to_float(delphi::trim(&bytes_to_str(data)))?;
    delphi::round(value).map(|v| v as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(len: i32, format: ValueFormat) -> ParamValue {
        ParamValue { start: 0, len, format, mult: 1.0, add: 0.0, ..ParamValue::default() }
    }

    fn fmt(value: i32, len: i32, format: ValueFormat) -> Result<Vec<u8>, String> {
        format_value(1, value, &info(len, format), &mut |_| {})
    }

    fn unfmt(data: &[u8], format: ValueFormat) -> Result<i32, String> {
        unformat_value(1, data, &info(data.len() as i32, format), &mut |_| {})
    }

    #[test]
    fn text() {
        assert_eq!(fmt(14_074_000, 11, ValueFormat::Text).unwrap(), b"00014074000");
        assert_eq!(fmt(-50, 5, ValueFormat::Text).unwrap(), b"-0050");
        assert_eq!(fmt(0, 3, ValueFormat::Text).unwrap(), b"000");
        // more digits than the field has: the start of the number stays
        assert_eq!(fmt(144_000_000, 8, ValueFormat::Text).unwrap(), b"14400000");
        assert_eq!(fmt(5, 0, ValueFormat::Text), Err(ACCESS_VIOLATION.to_string()));

        assert_eq!(unfmt(b"00014074000", ValueFormat::Text), Ok(14_074_000));
        assert_eq!(unfmt(b"-0050", ValueFormat::Text), Ok(-50));
        assert_eq!(unfmt(b"+0050", ValueFormat::Text), Ok(50));
        assert_eq!(unfmt(b"  123", ValueFormat::Text), Ok(123));
        assert_eq!(unfmt(b"0x1A", ValueFormat::Text), Ok(26));
        assert!(unfmt(b"12 3", ValueFormat::Text).is_err());
        assert!(unfmt(b"123 ", ValueFormat::Text).is_err());
        assert!(unfmt(b"1.5", ValueFormat::Text).is_err());
        assert!(unfmt(b"99999999999", ValueFormat::Text).is_err());
    }

    #[test]
    fn bcd() {
        assert_eq!(fmt(14_074_000, 4, ValueFormat::BcdBU).unwrap(), [0x14, 0x07, 0x40, 0x00]);
        assert_eq!(fmt(14_074_000, 5, ValueFormat::BcdBU).unwrap(), [0x00, 0x14, 0x07, 0x40, 0x00]);
        assert_eq!(fmt(14_074_000, 5, ValueFormat::BcdLU).unwrap(), [0x00, 0x40, 0x07, 0x14, 0x00]);
        assert_eq!(fmt(1250, 3, ValueFormat::BcdLS).unwrap(), [0x50, 0x12, 0x00]);
        assert_eq!(fmt(-1250, 3, ValueFormat::BcdLS).unwrap(), [0x50, 0x12, 0xFF]);
        assert_eq!(fmt(-1250, 3, ValueFormat::BcdBS).unwrap(), [0xFF, 0x12, 0x50]);
        // the number is too long for the field: its start stays
        assert_eq!(fmt(123_456, 2, ValueFormat::BcdBU).unwrap(), [0x12, 0x34]);

        assert_eq!(unfmt(&[0x00, 0x40, 0x07, 0x14, 0x00], ValueFormat::BcdLU), Ok(14_074_000));
        assert_eq!(unfmt(&[0x14, 0x07, 0x40, 0x00], ValueFormat::BcdBU), Ok(14_074_000));
        assert_eq!(unfmt(&[0x50, 0x12, 0xFF], ValueFormat::BcdLS), Ok(-1250));
        assert_eq!(unfmt(&[0x50, 0x12, 0x00], ValueFormat::BcdLS), Ok(1250));
        assert_eq!(unfmt(&[0xFF, 0x12, 0x50], ValueFormat::BcdBS), Ok(-1250));
        assert_eq!(unfmt(&[0x01, 0x12, 0x50], ValueFormat::BcdBS), Ok(-1250));
        assert!(unfmt(&[0x1A, 0x00], ValueFormat::BcdBU).is_err());
        assert_eq!(unfmt(&[0x21, 0x47, 0x48, 0x36, 0x47], ValueFormat::BcdBU), Ok(i32::MAX));
        assert!(unfmt(&[0x21, 0x47, 0x48, 0x36, 0x48], ValueFormat::BcdBU).is_err());
    }

    #[test]
    fn a_negative_value_in_unsigned_bcd_is_sent_as_zeros() {
        let mut messages = Vec::new();
        let bytes = format_value(2, -5, &info(4, ValueFormat::BcdLU), &mut |m| messages.push(m)).unwrap();
        assert_eq!(bytes, [0, 0, 0, 0]);
        assert_eq!(messages, ["RIG2: {!}user passed invalid value: -5"]);
    }

    #[test]
    fn binary() {
        assert_eq!(fmt(0x1234_5678, 4, ValueFormat::BinL).unwrap(), [0x78, 0x56, 0x34, 0x12]);
        assert_eq!(fmt(0x1234_5678, 2, ValueFormat::BinL).unwrap(), [0x78, 0x56]);
        assert_eq!(fmt(0x1234_5678, 6, ValueFormat::BinL).unwrap(), [0x78, 0x56, 0x34, 0x12, 0, 0]);
        assert_eq!(fmt(0x1234_5678, 4, ValueFormat::BinB).unwrap(), [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(fmt(0x1234_5678, 2, ValueFormat::BinB).unwrap(), [0x56, 0x78]);
        assert_eq!(fmt(0x1234_5678, 6, ValueFormat::BinB).unwrap(), [0, 0, 0x12, 0x34, 0x56, 0x78]);
        assert_eq!(fmt(-2, 2, ValueFormat::BinL).unwrap(), [0xFE, 0xFF]);
        assert_eq!(fmt(7, 0, ValueFormat::BinB).unwrap(), [] as [u8; 0]);

        assert_eq!(unfmt(&[0x78, 0x56, 0x34, 0x12], ValueFormat::BinL), Ok(0x1234_5678));
        assert_eq!(unfmt(&[0xFE, 0xFF], ValueFormat::BinL), Ok(-2));
        assert_eq!(unfmt(&[0xFE, 0x7F], ValueFormat::BinL), Ok(0x7FFE));
        assert_eq!(unfmt(&[1, 2, 3, 4, 5, 6], ValueFormat::BinL), Ok(0x0403_0201));
        assert_eq!(unfmt(&[0x12, 0x34], ValueFormat::BinB), Ok(0x1234));
        assert_eq!(unfmt(&[0xFF, 0xFE], ValueFormat::BinB), Ok(-2));
        assert_eq!(unfmt(&[1, 2, 3, 4, 5, 6], ValueFormat::BinB), Ok(0x0304_0506));
    }

    #[test]
    fn yaesu() {
        assert_eq!(fmt(300, 2, ValueFormat::Yaesu).unwrap(), [0x01, 0x2C]);
        assert_eq!(fmt(-300, 2, ValueFormat::Yaesu).unwrap(), [0x81, 0x2C]);
        assert_eq!(unfmt(&[0x01, 0x2C], ValueFormat::Yaesu), Ok(300));
        assert_eq!(unfmt(&[0x81, 0x2C], ValueFormat::Yaesu), Ok(-300));
        // formats that UnformatValue does not know are read as vfYaesu
        assert_eq!(unfmt(&[0x81, 0x2C], ValueFormat::None), Ok(-300));
        assert_eq!(unfmt(b"U0030", ValueFormat::TextUD), Ok(unfmt(b"U0030", ValueFormat::Yaesu).unwrap()));
    }

    #[test]
    fn text_with_u_and_d() {
        assert_eq!(fmt(1250, 5, ValueFormat::TextUD).unwrap(), b"U1250");
        assert_eq!(fmt(-30, 5, ValueFormat::TextUD).unwrap(), b"D0030");
        assert_eq!(fmt(0, 5, ValueFormat::TextUD).unwrap(), b"U0000");
        assert_eq!(fmt(7, 1, ValueFormat::TextUD).unwrap(), b"U");
        assert_eq!(fmt(123_456, 5, ValueFormat::TextUD).unwrap(), b"U3456");
    }

    #[test]
    fn megahertz_with_a_decimal_point() {
        assert_eq!(fmt(14_195_000, 9, ValueFormat::DPIcom).unwrap(), b"14.195000");
        assert_eq!(fmt(7_100_000, 9, ValueFormat::DPIcom).unwrap(), b"07.100000");
        assert_eq!(fmt(14_195_000, 10, ValueFormat::DPIcom).unwrap(), b"014.195000");
        assert_eq!(fmt(1_843_500, 8, ValueFormat::DPIcom).unwrap(), b"1.843500");
        assert_eq!(fmt(0, 9, ValueFormat::DPIcom).unwrap(), b"00.000000");
        // the division is done in single precision: one hertz is lost here
        assert_eq!(fmt(29_999_999, 9, ValueFormat::DPIcom).unwrap(), b"29.999998");
        // a single precision value that ends in exactly half a hertz goes up
        assert_eq!(fixed6(1817.0 / 128.0), "14.195313");
        assert_eq!(fixed6(-0.25), "-0.250000");
        assert_eq!(fixed6(0.0), "0.000000");

        assert_eq!(unfmt(b"14.195000", ValueFormat::DPIcom), Ok(14_195_000));
        assert_eq!(unfmt(b"07.100000", ValueFormat::DPIcom), Ok(7_100_000));
        assert_eq!(unfmt(b" 7.1     ", ValueFormat::DPIcom), Ok(7_100_000));
        assert_eq!(unfmt(b"14.195MHz", ValueFormat::DPIcom), Ok(14_195_000));
        assert!(unfmt(b"abc", ValueFormat::DPIcom).is_err());
        assert!(unfmt(b"1 4.2", ValueFormat::DPIcom).is_err());
    }

    #[test]
    fn float() {
        assert_eq!(
            fmt(5, 6, ValueFormat::Float),
            Err("Format '%.2f' invalid or incompatible with argument".to_string())
        );
        assert_eq!(unfmt(b" 14.25", ValueFormat::Float), Ok(14));
        assert_eq!(unfmt(b"2.5", ValueFormat::Float), Ok(2));
        assert_eq!(unfmt(b"3.5", ValueFormat::Float), Ok(4));
        assert!(unfmt(b"x", ValueFormat::Float).is_err());
    }

    #[test]
    fn the_value_is_taken_from_its_place_in_the_reply() {
        let value = ParamValue { start: 2, len: 11, format: ValueFormat::Text, mult: 1.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, b"FA00014074000;", &value, &mut |_| {}), Ok(14_074_000));

        let mut messages = Vec::new();
        assert!(unformat_value(1, b"FA000140;", &value, &mut |m| messages.push(m)).is_err());
        let nothing = ParamValue { len: 0, ..value };
        assert!(unformat_value(1, b"FA00014074000;", &nothing, &mut |m| messages.push(m)).is_err());
        assert_eq!(messages, ["RIG1: {!}reply too short", "RIG1: {!}reply too short"]);
    }

    #[test]
    fn multiplier_and_addend() {
        // FT-817: the rig counts in tens of hertz
        let read = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 10.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, &[0x43, 0x21, 0x00, 0x00], &read, &mut |_| {}), Ok(432_100_000));
        let write = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 0.1, ..ParamValue::default() };
        assert_eq!(format_value(1, 14_074_000, &write, &mut |_| {}).unwrap(), [0x01, 0x40, 0x74, 0x00]);
        // a pitch read from one byte
        let pitch =
            ParamValue { len: 1, format: ValueFormat::BinL, mult: 2.362205, add: 300.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, &[127], &pitch, &mut |_| {}), Ok(600));
        // halves go to the even number
        let half = ParamValue { len: 1, format: ValueFormat::BinL, mult: 0.5, ..ParamValue::default() };
        assert_eq!(unformat_value(1, &[5], &half, &mut |_| {}), Ok(2));
        assert_eq!(unformat_value(1, &[7], &half, &mut |_| {}), Ok(4));
    }

    #[test]
    fn the_multiplier_is_used_in_double_precision() {
        // docs/deviations.md: OmniRig keeps 0.1 in single precision and sends
        // 43 21 00 01 here, ten hertz too high
        let write = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 0.1, ..ParamValue::default() };
        assert_eq!(format_value(1, 432_100_000, &write, &mut |_| {}).unwrap(), [0x43, 0x21, 0x00, 0x00]);
    }

    #[test]
    fn a_result_beyond_32_bits_wraps_as_in_pascal() {
        let read = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 100.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, &[0x57, 0x60, 0x00, 0x00], &read, &mut |_| {}), Ok(5_760_000_000_i64 as i32));
    }
}
