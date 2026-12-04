// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, ByteFuns.pas and AutoRig.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The values that go through `IDispatch`: numbers and arrays of bytes.

use std::ptr::null_mut;

use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayCreateVector, SafeArrayGetDim, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_ARRAY, VT_BSTR, VT_I4, VT_UI1, VariantClear, VariantCopyInd,
};
use windows::core::BSTR;

/// What `SendCustomCommand` takes for the command and for the end of the
/// reply: an array of bytes (`varByte + varArray`) or a string (`varOleStr`).
/// A script passes its variables by reference; those are followed.
pub unsafe fn variant_bytes(value: &VARIANT) -> Option<Vec<u8>> {
    let mut plain = VARIANT::default();
    unsafe {
        VariantCopyInd(&mut plain, value).ok()?;
        let content = &plain.Anonymous.Anonymous;
        let bytes = if content.vt == VARENUM(VT_ARRAY.0 | VT_UI1.0) {
            Some(safe_array_bytes(content.Anonymous.parray))
        } else if content.vt == VT_BSTR {
            // `ByteFuns.pas, StrToBytes`: a byte for a character
            let text: &BSTR = &content.Anonymous.bstrVal;
            Some(text.iter().map(|&unit| u8::try_from(unit).unwrap_or(b'?')).collect())
        } else {
            None
        };
        let _ = VariantClear(&mut plain);
        bytes
    }
}

/// `ByteFuns.pas, SafeArrayToBytes`.
pub unsafe fn safe_array_bytes(array: *mut SAFEARRAY) -> Vec<u8> {
    unsafe {
        if array.is_null() || SafeArrayGetDim(array) != 1 || !matches!(SafeArrayGetLBound(array, 1), Ok(0)) {
            return Vec::new();
        }
        let length = SafeArrayGetUBound(array, 1).map_or(0, |high| (high + 1).max(0) as usize);
        let mut data = null_mut();
        if length == 0 || SafeArrayAccessData(array, &mut data).is_err() {
            return Vec::new();
        }
        let bytes = std::slice::from_raw_parts(data.cast::<u8>(), length).to_vec();
        let _ = SafeArrayUnaccessData(array);
        bytes
    }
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

    #[test]
    fn bytes_to_a_variant_and_back() {
        unsafe {
            let mut variant = byte_array(b"FA00014074000;");
            assert_eq!(variant_bytes(&variant).unwrap(), b"FA00014074000;");
            VariantClear(&mut variant).unwrap();

            // no bytes are no value, and no value is not a command
            let empty = byte_array(b"");
            assert_eq!(empty.Anonymous.Anonymous.vt.0, 0);
            assert_eq!(variant_bytes(&empty), None);
            assert_eq!(variant_bytes(&long(5)), None);

            // a string gives a byte for a character
            let mut text = VARIANT::default();
            (*text.Anonymous.Anonymous).vt = VT_BSTR;
            (*text.Anonymous.Anonymous).Anonymous.bstrVal =
                std::mem::ManuallyDrop::new(BSTR::from("IF;\u{ff}\u{20ac}"));
            assert_eq!(variant_bytes(&text).unwrap(), [b'I', b'F', b';', 0xFF, b'?']);
            VariantClear(&mut text).unwrap();
        }
    }
}
