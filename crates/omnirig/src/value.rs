// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, RigObj.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! Numbers in commands and replies: `TRig.FormatValue` and
//! `TRig.UnformatValue` with the conversions they call.
//!
//! An `Err` is a message for the log. OmniRig puts a number that does not fit
//! in its field into the command anyway, cut or wrapped around, and takes
//! such a number from a reply; omnirig-rs sends no such command and keeps no
//! such value (`docs/deviations.md`).

use crate::bytes::bytes_to_str;
use crate::commands::ParamValue;
use crate::delphi;
use crate::params::ValueFormat;

/// What the routines of this module write to the debug log.
pub type Log<'a> = &'a mut dyn FnMut(String);

const INVALID_REPLY: &str = "invalid reply";
const INVALID_BCD: &str = "invalid BCD value";
const OUT_OF_RANGE: &str = "value out of range";

/// `Round(AValue * Mult + Add)`. Pascal puts the result into a 32 bit integer
/// without a range check, so that a larger one wraps around; here it is an
/// error.
fn scale(value: i32, info: &ParamValue) -> Result<i32, String> {
    let scaled = f64::from(value) * info.mult + info.add;
    delphi::round(scaled).and_then(|v| i32::try_from(v).ok()).ok_or_else(|| format!("{OUT_OF_RANGE}: {scaled}"))
}

/// `RigObj.pas, TRig.FormatValue`: the bytes of a value in a command.
///
/// For a negative value in unsigned BCD OmniRig logs `user passed invalid
/// value` and sends zeros in its place; here, as any value that does not
/// fit, it is an error, and no command goes out.
pub fn format_value(a_value: i32, info: &ParamValue) -> Result<Vec<u8>, String> {
    let value = scale(a_value, info)?;
    let len = usize::try_from(info.len).map_err(|_| format!("invalid Length value: {}", info.len))?;
    let mut result = vec![0u8; len];

    let fits = match info.format {
        ValueFormat::Text => to_text(&mut result, value),
        ValueFormat::BinL => to_bin_l(&mut result, value),
        ValueFormat::BinB => to_bin_b(&mut result, value),
        ValueFormat::BcdLU => to_bcd_lu(&mut result, value),
        ValueFormat::BcdLS => to_bcd_ls(&mut result, value),
        ValueFormat::BcdBU => to_bcd_bu(&mut result, value),
        ValueFormat::BcdBS => to_bcd_bs(&mut result, value),
        ValueFormat::Yaesu => to_yaesu(&mut result, value),
        ValueFormat::DPIcom => to_dp_icom(&mut result, value),
        ValueFormat::TextUD => to_text_ud(&mut result, value),
        ValueFormat::Float => return Err(to_float()),
        ValueFormat::None => true,
    };
    if fits { Ok(result) } else { Err(format!("{value} does not fit in {len} bytes of {}", info.format.name())) }
}

/// Puts `text` into `arr` if it has the same length.
fn put_text(arr: &mut [u8], text: &str) -> bool {
    let fits = text.len() == arr.len();
    if fits {
        arr.copy_from_slice(text.as_bytes());
    }
    fits
}

/// `RigObj.pas, TRig.ToText`: ASCII codes of the digits, zeros on the left,
/// `-` first for a negative value.
///
/// OmniRig copies all the digits of a number that has more of them than the
/// field has bytes, past the end of the field; here it does not fit.
fn to_text(arr: &mut [u8], value: i32) -> bool {
    let sign = if value < 0 { "-" } else { "" };
    let width = arr.len().saturating_sub(sign.len());
    put_text(arr, &format!("{sign}{:0width$}", value.unsigned_abs()))
}

/// `RigObj.pas, TRig.ToDPIcom`: megahertz with six decimals after a point,
/// zeros on the left.
///
/// OmniRig divides in single precision, which can lose a hertz, and keeps
/// the end of a text longer than the field: 145.5 MHz in nine bytes goes
/// out as `45.500000`. Here the text is exact, and has to fit.
fn to_dp_icom(arr: &mut [u8], value: i32) -> bool {
    let magnitude = value.unsigned_abs();
    let number = format!("{}.{:06}", magnitude / 1_000_000, magnitude % 1_000_000);
    let sign = if value < 0 { "-" } else { "" };
    let width = arr.len().saturating_sub(sign.len());
    put_text(arr, &format!("{sign}{number:0>width$}"))
}

/// `RigObj.pas, TRig.ToTextUD`: `U` or `D` for the sign, then the digits of
/// the absolute value, zeros on the left.
///
/// OmniRig keeps the last digits of a longer number: 12345 in five bytes
/// goes out as `U2345`. Here it does not fit.
fn to_text_ud(arr: &mut [u8], value: i32) -> bool {
    let sign = if value >= 0 { "U" } else { "D" };
    let width = arr.len().saturating_sub(1);
    put_text(arr, &format!("{sign}{:0width$}", value.unsigned_abs()))
}

/// The two's complement of `value` in `arr`, little endian, the sign
/// extended past eight bytes.
fn little_endian(arr: &mut [u8], value: i64) {
    let fill = if value < 0 { 0xFF } else { 0 };
    let bytes = value.to_le_bytes();
    for (i, byte) in arr.iter_mut().enumerate() {
        *byte = bytes.get(i).copied().unwrap_or(fill);
    }
}

/// `RigObj.pas, TRig.ToBinL`: integer, little endian.
///
/// OmniRig copies at most four bytes: a value loses its high bytes in a
/// shorter field, and the bytes past the fourth stay zero for a negative one.
/// Here a value has to fit, as a signed or as an unsigned number, and its
/// sign is extended.
fn to_bin_l(arr: &mut [u8], value: i32) -> bool {
    let bits = 8 * arr.len() as u64;
    let fits = match bits {
        0 => false,
        1..32 => (-(1_i64 << (bits - 1))..1_i64 << bits).contains(&i64::from(value)),
        _ => true,
    };
    if fits {
        little_endian(arr, i64::from(value));
    }
    fits
}

/// `RigObj.pas, TRig.ToBinB`: integer, big endian.
fn to_bin_b(arr: &mut [u8], value: i32) -> bool {
    let fits = to_bin_l(arr, value);
    arr.reverse();
    fits
}

/// Two decimal digits a byte, big endian, zeros on the left.
fn bcd(arr: &mut [u8], value: u32) -> bool {
    let width = arr.len() * 2;
    let digits = format!("{value:0width$}");
    let fits = digits.len() == width;
    if fits {
        for (byte, pair) in arr.iter_mut().zip(digits.as_bytes().chunks(2)) {
            *byte = (pair[0] - b'0') << 4 | (pair[1] - b'0');
        }
    }
    fits
}

/// `RigObj.pas, TRig.ToBcdBU`: BCD, big endian, unsigned.
fn to_bcd_bu(arr: &mut [u8], value: i32) -> bool {
    u32::try_from(value).is_ok_and(|value| bcd(arr, value))
}

/// `RigObj.pas, TRig.ToBcdLU`: BCD, little endian, unsigned.
fn to_bcd_lu(arr: &mut [u8], value: i32) -> bool {
    let fits = to_bcd_bu(arr, value);
    arr.reverse();
    fits
}

/// `RigObj.pas, TRig.ToBcdBS`: BCD, big endian, the first byte the sign
/// (00 or FF).
///
/// OmniRig writes the digits over all the bytes and the sign over the first,
/// so that a digit there is lost, and a positive value with a digit there
/// reads as negative. Here the digits have to fit after the sign.
fn to_bcd_bs(arr: &mut [u8], value: i32) -> bool {
    let Some((sign, digits)) = arr.split_first_mut() else {
        return false;
    };
    *sign = if value < 0 { 0xFF } else { 0 };
    bcd(digits, value.unsigned_abs())
}

/// `RigObj.pas, TRig.ToBcdLS`: BCD, little endian, the last byte the sign.
fn to_bcd_ls(arr: &mut [u8], value: i32) -> bool {
    let fits = to_bcd_bs(arr, value);
    arr.reverse();
    fits
}

/// `RigObj.pas, TRig.ToYaesu`: the top bit of the first byte is the sign,
/// the rest is the absolute value, big endian.
///
/// OmniRig sets the sign bit over the value, so that a value that needs the
/// bit reads back as negative; here it does not fit.
fn to_yaesu(arr: &mut [u8], value: i32) -> bool {
    let magnitude = u64::from(value.unsigned_abs());
    let bits = 8 * arr.len() as u64;
    let fits = bits > 32 || (bits > 0 && magnitude < 1 << (bits - 1));
    if fits {
        little_endian(arr, magnitude as i64);
        arr.reverse();
        if value < 0 {
            arr[0] |= 0x80;
        }
    }
    fits
}

/// `RigObj.pas, TRig.ToFloat` passes an integer to `Format('%.2f')`, which
/// Delphi rejects, so OmniRig 1.20 cannot write a `vfFloat` value. What it
/// was meant to write is not clear, so omnirig-rs does not write one either.
fn to_float() -> String {
    "vfFloat values cannot be written".to_string()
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

    let result = match info.format {
        ValueFormat::Text => from_text(&data).ok_or(INVALID_REPLY),
        ValueFormat::BinL => from_bin_l(&data).ok_or(OUT_OF_RANGE),
        ValueFormat::BinB => from_bin_b(&mut data).ok_or(OUT_OF_RANGE),
        ValueFormat::BcdLU => from_bcd_lu(&mut data).ok_or(INVALID_BCD),
        ValueFormat::BcdLS => from_bcd_ls(&mut data).ok_or(INVALID_BCD),
        ValueFormat::BcdBU => from_bcd_bu(&data).ok_or(INVALID_BCD),
        ValueFormat::BcdBS => from_bcd_bs(&mut data).ok_or(INVALID_BCD),
        ValueFormat::Yaesu => from_yaesu(&mut data).ok_or(OUT_OF_RANGE),
        ValueFormat::DPIcom => from_dp_icom(&data).ok_or(INVALID_REPLY),
        ValueFormat::TextUD => from_text_ud(&data).ok_or(INVALID_REPLY),
        ValueFormat::Float => from_float(&data).ok_or(INVALID_REPLY),
        // a value without a format is not loaded
        ValueFormat::None => Err(INVALID_REPLY),
    };
    let result = result.map_err(str::to_string).and_then(|value| scale(value, info));
    if let Err(message) = &result {
        log(format!("RIG{rig_number}: {{!}}{message}"));
    }
    result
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
    delphi::round(1e6 * megahertz).and_then(|v| i32::try_from(v).ok())
}

/// The reading of `vfTextUD`: `U` or `D` for the sign, then the digits.
/// OmniRig has no such routine and reads the text as `vfYaesu`.
fn from_text_ud(data: &[u8]) -> Option<i32> {
    let (sign, digits) = data.split_first()?;
    let sign = match sign {
        b'U' => 1,
        b'D' => -1,
        _ => return None,
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse::<i32>().ok().map(|magnitude| sign * magnitude)
}

/// `RigObj.pas, TRig.FromBinL`. The sign is extended if the value is shorter
/// than four bytes.
///
/// Of a longer value OmniRig takes the first four bytes, whatever is in the
/// others; here the value has to fit in 32 bits.
fn from_bin_l(data: &[u8]) -> Option<i32> {
    let fill = if data[data.len() - 1] & 0x80 == 0x80 { 0xFF } else { 0 };
    let mut b = [fill; 4];
    let n = data.len().min(4);
    b[..n].copy_from_slice(&data[..n]);
    let value = i32::from_le_bytes(b);
    let sign = if value < 0 { 0xFF } else { 0 };
    data[n..].iter().all(|&byte| byte == sign).then_some(value)
}

/// `RigObj.pas, TRig.FromBinB`.
fn from_bin_b(data: &mut [u8]) -> Option<i32> {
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
    Some(sign * from_bcd_bu(data)?)
}

/// `RigObj.pas, TRig.FromBcdLS`.
fn from_bcd_ls(data: &mut [u8]) -> Option<i32> {
    data.reverse();
    from_bcd_bs(data)
}

/// `RigObj.pas, TRig.FromYaesu`.
fn from_yaesu(data: &mut [u8]) -> Option<i32> {
    let sign: i32 = if data[0] & 0x80 == 0 { 1 } else { -1 };
    data[0] &= 0x7F;
    Some(sign * from_bin_b(data)?)
}

/// `RigObj.pas, TRig.FromFloat`.
fn from_float(data: &[u8]) -> Option<i32> {
    let value = delphi::str_to_float(delphi::trim(&bytes_to_str(data)))?;
    delphi::round(value).and_then(|v| i32::try_from(v).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(len: i32, format: ValueFormat) -> ParamValue {
        ParamValue { start: 0, len, format, mult: 1.0, add: 0.0, ..ParamValue::default() }
    }

    fn fmt(value: i32, len: i32, format: ValueFormat) -> Result<Vec<u8>, String> {
        format_value(value, &info(len, format))
    }

    fn unfmt(data: &[u8], format: ValueFormat) -> Result<i32, String> {
        unformat_value(1, data, &info(data.len() as i32, format), &mut |_| {})
    }

    #[test]
    fn text() {
        assert_eq!(fmt(14_074_000, 11, ValueFormat::Text).unwrap(), b"00014074000");
        assert_eq!(fmt(-50, 5, ValueFormat::Text).unwrap(), b"-0050");
        assert_eq!(fmt(0, 3, ValueFormat::Text).unwrap(), b"000");
        // OmniRig sends 14400000: 14.4 MHz for 144 MHz
        assert_eq!(fmt(144_000_000, 8, ValueFormat::Text), Err("144000000 does not fit in 8 bytes of vfText".into()));
        assert!(fmt(-1234, 4, ValueFormat::Text).is_err());
        assert!(fmt(5, 0, ValueFormat::Text).is_err());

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
        // OmniRig keeps the start of the digits, 12 34
        assert!(fmt(123_456, 2, ValueFormat::BcdBU).is_err());
        // the sign byte is not a place for digits: OmniRig sends FF 23 45 67
        // for -1234567, and 01 23 45 67 for 1234567, which reads as negative
        assert!(fmt(-1_234_567, 4, ValueFormat::BcdBS).is_err());
        assert!(fmt(1_234_567, 4, ValueFormat::BcdLS).is_err());
        assert_eq!(fmt(999_999, 4, ValueFormat::BcdBS).unwrap(), [0x00, 0x99, 0x99, 0x99]);
        assert_eq!(fmt(i32::MIN, 6, ValueFormat::BcdBS).unwrap(), [0xFF, 0x21, 0x47, 0x48, 0x36, 0x48]);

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
    fn a_negative_value_in_unsigned_bcd_is_not_sent() {
        // OmniRig sends zeros in its place
        assert_eq!(fmt(-5, 4, ValueFormat::BcdLU), Err("-5 does not fit in 4 bytes of vfBcdLU".into()));
        assert!(fmt(-5, 4, ValueFormat::BcdBU).is_err());
        let add = ParamValue { add: 10.0, ..info(4, ValueFormat::BcdBU) };
        assert_eq!(format_value(-5, &add).unwrap(), [0, 0, 0, 0x05]);
    }

    #[test]
    fn binary() {
        assert_eq!(fmt(0x1234_5678, 4, ValueFormat::BinL).unwrap(), [0x78, 0x56, 0x34, 0x12]);
        assert_eq!(fmt(0x1234_5678, 6, ValueFormat::BinL).unwrap(), [0x78, 0x56, 0x34, 0x12, 0, 0]);
        assert_eq!(fmt(0x1234_5678, 4, ValueFormat::BinB).unwrap(), [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(fmt(0x1234_5678, 6, ValueFormat::BinB).unwrap(), [0, 0, 0x12, 0x34, 0x56, 0x78]);
        assert_eq!(fmt(-2, 2, ValueFormat::BinL).unwrap(), [0xFE, 0xFF]);
        // a field shorter than four bytes takes a signed or an unsigned number
        assert_eq!(fmt(40_000, 2, ValueFormat::BinB).unwrap(), [0x9C, 0x40]);
        assert_eq!(fmt(-32_768, 2, ValueFormat::BinB).unwrap(), [0x80, 0x00]);
        // OmniRig sends the low bytes, 78 56, and 00 for 256
        assert!(fmt(0x1234_5678, 2, ValueFormat::BinL).is_err());
        assert!(fmt(256, 1, ValueFormat::BinL).is_err());
        assert!(fmt(-32_769, 2, ValueFormat::BinL).is_err());
        assert!(fmt(7, 0, ValueFormat::BinB).is_err());
        // past four bytes the sign is extended: OmniRig sends FE FF FF FF 00 00
        assert_eq!(fmt(-2, 6, ValueFormat::BinL).unwrap(), [0xFE, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        assert_eq!(fmt(-2, 6, ValueFormat::BinB).unwrap(), [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE]);

        assert_eq!(unfmt(&[0x78, 0x56, 0x34, 0x12], ValueFormat::BinL), Ok(0x1234_5678));
        assert_eq!(unfmt(&[0xFE, 0xFF], ValueFormat::BinL), Ok(-2));
        assert_eq!(unfmt(&[0xFE, 0x7F], ValueFormat::BinL), Ok(0x7FFE));
        assert_eq!(unfmt(&[0x12, 0x34], ValueFormat::BinB), Ok(0x1234));
        assert_eq!(unfmt(&[0xFF, 0xFE], ValueFormat::BinB), Ok(-2));
        assert_eq!(unfmt(&[1, 2, 3, 4, 0, 0], ValueFormat::BinL), Ok(0x0403_0201));
        assert_eq!(unfmt(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE], ValueFormat::BinB), Ok(-2));
        // OmniRig reads the first four bytes: 0x04030201 and 0x03040506
        assert!(unfmt(&[1, 2, 3, 4, 5, 6], ValueFormat::BinL).is_err());
        assert!(unfmt(&[1, 2, 3, 4, 5, 6], ValueFormat::BinB).is_err());
    }

    #[test]
    fn yaesu() {
        assert_eq!(fmt(300, 2, ValueFormat::Yaesu).unwrap(), [0x01, 0x2C]);
        assert_eq!(fmt(-300, 2, ValueFormat::Yaesu).unwrap(), [0x81, 0x2C]);
        assert_eq!(fmt(-32_767, 2, ValueFormat::Yaesu).unwrap(), [0xFF, 0xFF]);
        // OmniRig sends 80 00, which reads as minus zero
        assert!(fmt(32_768, 2, ValueFormat::Yaesu).is_err());
        assert!(fmt(i32::MIN, 4, ValueFormat::Yaesu).is_err());
        assert_eq!(fmt(i32::MIN, 5, ValueFormat::Yaesu).unwrap(), [0x80, 0x80, 0, 0, 0]);
        assert_eq!(unfmt(&[0x01, 0x2C], ValueFormat::Yaesu), Ok(300));
        assert_eq!(unfmt(&[0x81, 0x2C], ValueFormat::Yaesu), Ok(-300));
        assert_eq!(unfmt(&[0x80, 0x80, 0, 0, 0], ValueFormat::Yaesu), Err(OUT_OF_RANGE.into()));
    }

    #[test]
    fn text_with_u_and_d() {
        assert_eq!(fmt(1250, 5, ValueFormat::TextUD).unwrap(), b"U1250");
        assert_eq!(fmt(-30, 5, ValueFormat::TextUD).unwrap(), b"D0030");
        assert_eq!(fmt(0, 5, ValueFormat::TextUD).unwrap(), b"U0000");
        // OmniRig sends U and U3456
        assert!(fmt(7, 1, ValueFormat::TextUD).is_err());
        assert!(fmt(123_456, 5, ValueFormat::TextUD).is_err());

        // OmniRig reads these as vfYaesu
        assert_eq!(unfmt(b"U0030", ValueFormat::TextUD), Ok(30));
        assert_eq!(unfmt(b"D1250", ValueFormat::TextUD), Ok(-1250));
        assert!(unfmt(b"X0030", ValueFormat::TextUD).is_err());
        assert!(unfmt(b"U-030", ValueFormat::TextUD).is_err());
        assert!(unfmt(b"U", ValueFormat::TextUD).is_err());
    }

    #[test]
    fn megahertz_with_a_decimal_point() {
        assert_eq!(fmt(14_195_000, 9, ValueFormat::DPIcom).unwrap(), b"14.195000");
        assert_eq!(fmt(7_100_000, 9, ValueFormat::DPIcom).unwrap(), b"07.100000");
        assert_eq!(fmt(14_195_000, 10, ValueFormat::DPIcom).unwrap(), b"014.195000");
        assert_eq!(fmt(1_843_500, 8, ValueFormat::DPIcom).unwrap(), b"1.843500");
        assert_eq!(fmt(0, 9, ValueFormat::DPIcom).unwrap(), b"00.000000");
        assert_eq!(fmt(-250_000, 9, ValueFormat::DPIcom).unwrap(), b"-0.250000");
        // OmniRig divides in single precision and sends 29.999998
        assert_eq!(fmt(29_999_999, 9, ValueFormat::DPIcom).unwrap(), b"29.999999");
        // OmniRig sends the end of the text: 45.500000 and 14.195000
        assert!(fmt(145_500_000, 9, ValueFormat::DPIcom).is_err());
        assert!(fmt(-14_195_000, 9, ValueFormat::DPIcom).is_err());
        assert!(fmt(14_195_000, 6, ValueFormat::DPIcom).is_err());

        assert_eq!(unfmt(b"14.195000", ValueFormat::DPIcom), Ok(14_195_000));
        assert_eq!(unfmt(b"07.100000", ValueFormat::DPIcom), Ok(7_100_000));
        assert_eq!(unfmt(b" 7.1     ", ValueFormat::DPIcom), Ok(7_100_000));
        assert_eq!(unfmt(b"14.195MHz", ValueFormat::DPIcom), Ok(14_195_000));
        assert!(unfmt(b"abc", ValueFormat::DPIcom).is_err());
        assert!(unfmt(b"1 4.2", ValueFormat::DPIcom).is_err());
        assert!(unfmt(b"9999.000000", ValueFormat::DPIcom).is_err());
    }

    #[test]
    fn float() {
        assert_eq!(fmt(5, 6, ValueFormat::Float), Err("vfFloat values cannot be written".to_string()));
        assert_eq!(unfmt(b" 14.25", ValueFormat::Float), Ok(14));
        assert_eq!(unfmt(b"2.5", ValueFormat::Float), Ok(2));
        assert_eq!(unfmt(b"3.5", ValueFormat::Float), Ok(4));
        assert!(unfmt(b"x", ValueFormat::Float).is_err());
        assert!(unfmt(b"3e9", ValueFormat::Float).is_err());
    }

    #[test]
    fn the_value_is_taken_from_its_place_in_the_reply() {
        let value = ParamValue { start: 2, len: 11, format: ValueFormat::Text, mult: 1.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, b"FA00014074000;", &value, &mut |_| {}), Ok(14_074_000));

        let mut messages = Vec::new();
        assert!(unformat_value(1, b"FA000140;", &value, &mut |m| messages.push(m)).is_err());
        let nothing = ParamValue { len: 0, ..value };
        assert!(unformat_value(1, b"FA00014074000;", &nothing, &mut |m| messages.push(m)).is_err());
        assert!(unformat_value(2, b"FA0001407400x;", &value, &mut |m| messages.push(m)).is_err());
        assert_eq!(messages, ["RIG1: {!}reply too short", "RIG1: {!}reply too short", "RIG2: {!}invalid reply"]);
    }

    #[test]
    fn multiplier_and_addend() {
        // FT-817: the rig counts in tens of hertz
        let read = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 10.0, ..ParamValue::default() };
        assert_eq!(unformat_value(1, &[0x43, 0x21, 0x00, 0x00], &read, &mut |_| {}), Ok(432_100_000));
        let write = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 0.1, ..ParamValue::default() };
        assert_eq!(format_value(14_074_000, &write).unwrap(), [0x01, 0x40, 0x74, 0x00]);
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
        assert_eq!(format_value(432_100_000, &write).unwrap(), [0x43, 0x21, 0x00, 0x00]);
    }

    #[test]
    fn a_result_beyond_32_bits_is_an_error() {
        // OmniRig wraps it around: 5760000000 Hz comes out as 1465032704
        let read = ParamValue { len: 4, format: ValueFormat::BcdBU, mult: 100.0, ..ParamValue::default() };
        let mut messages = Vec::new();
        assert!(unformat_value(1, &[0x57, 0x60, 0x00, 0x00], &read, &mut |m| messages.push(m)).is_err());
        assert_eq!(messages, ["RIG1: {!}value out of range: 5760000000"]);
        let write = ParamValue { len: 8, format: ValueFormat::BcdBU, mult: 100.0, ..ParamValue::default() };
        assert_eq!(format_value(57_600_000, &write), Err("value out of range: 5760000000".into()));
    }
}
