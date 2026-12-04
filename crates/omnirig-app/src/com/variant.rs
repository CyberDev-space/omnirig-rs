// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, ByteFuns.pas and AutoRig.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The values that go through `IDispatch`: numbers and arrays of bytes.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::Globalization::{CP_UTF8, GetACP, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayCreateVector, SafeArrayGetDim, SafeArrayGetElemsize, SafeArrayGetLBound,
    SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_ARRAY, VT_BSTR, VT_I2, VT_I4, VT_INT, VT_UI1, VT_UI2, VT_UI4, VT_UINT, VT_VARIANT,
    VariantClear, VariantCopyInd,
};
use windows::core::{BOOL, PCSTR};

/// What `SendCustomCommand` takes for the command and for the end of the
/// reply, as bytes; the type of the value if it is not bytes.
///
/// OmniRig takes an array of bytes (`varByte + varArray`) and a string
/// (`varOleStr`). omnirig-rs also takes the arrays of numbers that scripts
/// make, such as `Array(&HFE, &HFE, &H94, &HE0, &H03, &HFD)` in VBScript or a
/// list in Python, which OmniRig passes over: an array of any integer type or
/// of variants, each a number from 0 to 255. A script passes its variables by
/// reference; those are followed.
pub unsafe fn variant_bytes(value: &VARIANT) -> Result<Vec<u8>, VARENUM> {
    let mut plain = VARIANT::default();
    unsafe {
        VariantCopyInd(&mut plain, value).map_err(|_| value.Anonymous.Anonymous.vt)?;
        let content = &plain.Anonymous.Anonymous;
        let bytes = if content.vt.0 & VT_ARRAY.0 != 0 {
            safe_array_bytes(content.Anonymous.parray, VARENUM(content.vt.0 & !VT_ARRAY.0))
        } else if content.vt == VT_BSTR {
            Some(ansi_bytes(&content.Anonymous.bstrVal, GetACP()))
        } else {
            None
        };
        let vt = content.vt;
        let _ = VariantClear(&mut plain);
        bytes.ok_or(vt)
    }
}

/// `ByteFuns.pas, StrToBytes` over the `AnsiString` that Delphi makes of a
/// string: the characters in the ANSI code page, so that a script that makes
/// a command with `Chr(254)` sends the byte 254 in any language of Windows.
///
/// OmniRig sends `?` or a similar letter for a character that the code page
/// does not have. omnirig-rs sends the code of such a character if it is
/// below 256, the byte that a program means with `ChrW(254)` or `"þ"`.
fn ansi_bytes(text: &[u16], code_page: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    for c in char::decode_utf16(text.iter().copied()) {
        let Ok(c) = c else {
            bytes.push(b'?');
            continue;
        };
        let mut units = [0; 2];
        let mut converted = [0; 8];
        let mut used_default = BOOL(0);
        // UTF-8 takes no flags; a character is never a byte of it that a rig
        // could want, other than its code
        let length = if code_page == CP_UTF8 {
            0
        } else {
            unsafe {
                WideCharToMultiByte(
                    code_page,
                    WC_NO_BEST_FIT_CHARS,
                    c.encode_utf16(&mut units),
                    Some(&mut converted),
                    PCSTR::null(),
                    Some(&mut used_default),
                )
            }
        };
        match usize::try_from(length) {
            Ok(length) if length > 0 && !used_default.as_bool() => bytes.extend_from_slice(&converted[..length]),
            _ => bytes.push(u8::try_from(c).unwrap_or(b'?')),
        }
    }
    bytes
}

/// `ByteFuns.pas, SafeArrayToBytes`, for arrays of numbers as well: one
/// dimension, a number from 0 to 255 in each element. OmniRig also wants the
/// first index to be 0 and gives no bytes otherwise; any first index is
/// taken here.
pub unsafe fn safe_array_bytes(array: *mut SAFEARRAY, element: VARENUM) -> Option<Vec<u8>> {
    let size = match element {
        VT_UI1 => 1,
        VT_I2 | VT_UI2 => 2,
        VT_I4 | VT_UI4 | VT_INT | VT_UINT => 4,
        VT_VARIANT => size_of::<VARIANT>(),
        _ => return None,
    };
    unsafe {
        if array.is_null() || SafeArrayGetDim(array) != 1 || SafeArrayGetElemsize(array) as usize != size {
            return None;
        }
        let low = SafeArrayGetLBound(array, 1).ok()?;
        let high = SafeArrayGetUBound(array, 1).ok()?;
        let count = usize::try_from(i64::from(high) - i64::from(low) + 1).ok()?;
        if count == 0 {
            return Some(Vec::new());
        }
        let mut data = null_mut();
        SafeArrayAccessData(array, &mut data).ok()?;
        let bytes = (0..count)
            .map(|index| {
                let at = data.cast::<u8>().add(index * size).cast::<c_void>();
                if element == VT_VARIANT {
                    let content = &(*at.cast::<VARIANT>()).Anonymous.Anonymous;
                    number_byte(std::ptr::from_ref(&content.Anonymous).cast(), content.vt)
                } else {
                    number_byte(at, element)
                }
            })
            .collect();
        let _ = SafeArrayUnaccessData(array);
        bytes
    }
}

/// The integer of type `vt` at `value`, if it is from 0 to 255.
unsafe fn number_byte(value: *const c_void, vt: VARENUM) -> Option<u8> {
    let number = unsafe {
        match vt {
            VT_UI1 => i64::from(*value.cast::<u8>()),
            VT_I2 => i64::from(*value.cast::<i16>()),
            VT_UI2 => i64::from(*value.cast::<u16>()),
            VT_I4 | VT_INT => i64::from(*value.cast::<i32>()),
            VT_UI4 | VT_UINT => i64::from(*value.cast::<u32>()),
            _ => return None,
        }
    };
    u8::try_from(number).ok()
}

/// `ByteFuns.pas, BytesToSafeArray`: nothing for no bytes.
pub fn byte_array(bytes: &[u8]) -> VARIANT {
    let mut variant = VARIANT::default();
    if bytes.is_empty() {
        return variant;
    }
    unsafe {
        let array = SafeArrayCreateVector(VT_UI1, 0, bytes.len() as u32);
        let mut data = null_mut();
        if array.is_null() || SafeArrayAccessData(array, &mut data).is_err() {
            return variant;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
        let _ = SafeArrayUnaccessData(array);
        let content = &mut *variant.Anonymous.Anonymous;
        content.vt = VARENUM(VT_ARRAY.0 | VT_UI1.0);
        content.Anonymous.parray = array;
    }
    variant
}

/// A number, as `Integer` goes.
pub fn long(value: i32) -> VARIANT {
    let mut variant = VARIANT::default();
    unsafe {
        let content = &mut *variant.Anonymous.Anonymous;
        content.vt = VT_I4;
        content.Anonymous.lVal = value;
    }
    variant
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::SAFEARRAYBOUND;
    use windows::Win32::System::Ole::SafeArrayCreate;
    use windows::Win32::System::Variant::VT_EMPTY;
    use windows::core::BSTR;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// An array of `T` with the first index `low`, in a variant.
    unsafe fn array<T>(vt: VARENUM, low: i32, items: &[T]) -> VARIANT {
        let mut variant = VARIANT::default();
        unsafe {
            let array = SafeArrayCreateVector(vt, low, items.len() as u32);
            let mut data = null_mut();
            SafeArrayAccessData(array, &mut data).unwrap();
            std::ptr::copy_nonoverlapping(items.as_ptr(), data.cast::<T>(), items.len());
            SafeArrayUnaccessData(array).unwrap();
            let content = &mut *variant.Anonymous.Anonymous;
            content.vt = VARENUM(VT_ARRAY.0 | vt.0);
            content.Anonymous.parray = array;
        }
        variant
    }

    fn short(value: i16) -> VARIANT {
        let mut variant = VARIANT::default();
        unsafe {
            let content = &mut *variant.Anonymous.Anonymous;
            content.vt = VT_I2;
            content.Anonymous.iVal = value;
        }
        variant
    }

    #[test]
    fn bytes_to_a_variant_and_back() {
        unsafe {
            let mut variant = byte_array(b"FA00014074000;");
            assert_eq!(variant_bytes(&variant).unwrap(), b"FA00014074000;");
            VariantClear(&mut variant).unwrap();

            // no bytes are no value, and no value is not bytes
            let empty = byte_array(b"");
            assert_eq!(empty.Anonymous.Anonymous.vt, VT_EMPTY);
            assert_eq!(variant_bytes(&empty), Err(VT_EMPTY));
            assert_eq!(variant_bytes(&long(5)), Err(VT_I4));

            // a string gives the bytes of the ANSI code page
            let mut text = VARIANT::default();
            (*text.Anonymous.Anonymous).vt = VT_BSTR;
            (*text.Anonymous.Anonymous).Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from("IF;"));
            assert_eq!(variant_bytes(&text).unwrap(), b"IF;");
            VariantClear(&mut text).unwrap();
        }
    }

    #[test]
    fn a_string_in_the_ansi_code_page() {
        // `Chr(254)` in a script on Ukrainian Windows is the letter `ю`
        assert_eq!(ansi_bytes(&utf16("FE\u{44e};"), 1251), [b'F', b'E', 0xFE, b';']);
        // a character that the code page does not have gives its code, not a
        // similar letter of the code page
        assert_eq!(ansi_bytes(&utf16("\u{fe}\u{c0}"), 1251), [0xFE, 0xC0]);
        assert_eq!(ansi_bytes(&utf16("\u{20ac}\u{80}\u{fe}"), 1252), [0x80, 0x80, 0xFE]);
        // and `?` if there is no such byte
        assert_eq!(ansi_bytes(&utf16("\u{100}\u{1f600}"), 1252), [b'?', b'?']);
        assert_eq!(ansi_bytes(&[0xD800, u16::from(b'A')], 1252), [b'?', b'A']);
        // UTF-8 as the code page of Windows
        assert_eq!(ansi_bytes(&utf16("A\u{fe}\u{44e}"), CP_UTF8), [b'A', 0xFE, b'?']);
    }

    #[test]
    fn arrays_of_numbers() {
        unsafe {
            // `Array(&HFE, &HFD)` in VBScript, a list in Python
            let mut script = array(VT_VARIANT, 0, &[short(0xFE), long(0xFD)]);
            assert_eq!(variant_bytes(&script), Ok(vec![0xFE, 0xFD]));
            VariantClear(&mut script).unwrap();

            let mut numbers = array(VT_I4, 0, &[0xFE_i32, 0, 255]);
            assert_eq!(variant_bytes(&numbers), Ok(vec![0xFE, 0, 255]));
            VariantClear(&mut numbers).unwrap();
            let mut numbers = array(VT_I2, 1, &[1_i16, 2]);
            assert_eq!(variant_bytes(&numbers), Ok(vec![1, 2]), "an array from 1");
            VariantClear(&mut numbers).unwrap();
            let mut nothing = array::<u8>(VT_UI1, 0, &[]);
            assert_eq!(variant_bytes(&nothing), Ok(vec![]));
            VariantClear(&mut nothing).unwrap();

            // a number that is not a byte, or a value that is not a number
            let mut too_big = array(VT_I4, 0, &[1_i32, 256]);
            assert_eq!(variant_bytes(&too_big), Err(VARENUM(VT_ARRAY.0 | VT_I4.0)));
            VariantClear(&mut too_big).unwrap();
            let mut negative = array(VT_VARIANT, 0, &[short(-2)]);
            assert!(variant_bytes(&negative).is_err());
            VariantClear(&mut negative).unwrap();
            let mut empty = array(VT_VARIANT, 0, &[VARIANT::default()]);
            assert!(variant_bytes(&empty).is_err());
            VariantClear(&mut empty).unwrap();

            // two dimensions
            let bounds = [SAFEARRAYBOUND { cElements: 2, lLbound: 0 }; 2];
            let mut table = VARIANT::default();
            (*table.Anonymous.Anonymous).vt = VARENUM(VT_ARRAY.0 | VT_UI1.0);
            (*table.Anonymous.Anonymous).Anonymous.parray = SafeArrayCreate(VT_UI1, 2, bounds.as_ptr());
            assert!(variant_bytes(&table).is_err());
            VariantClear(&mut table).unwrap();
        }
    }
}
