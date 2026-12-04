// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, OmniRig.ridl and OmniRig_TLB.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The COM interfaces of OmniRig, as its type library has them.
//!
//! The methods stand in the order of the library, because that is the order
//! of the virtual tables. A property is a `get` method, and a `Set…` method
//! after it if it can be written.

#![allow(non_snake_case)]

use std::ffi::c_void;

use windows::Win32::Foundation::VARIANT_BOOL;
use windows::Win32::System::Com::{IDispatch, IDispatch_Impl, IDispatch_Vtbl};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, GUID, HRESULT, interface};

/// The type library `OmniRig`, version 1.0.
pub const LIBID_OMNIRIG: GUID = GUID::from_u128(0x4FE359C5_A58F_459D_BE95_CA559FB4F270);
/// The class `OmniRig.OmniRigX`, the one that clients create.
pub const CLSID_OMNIRIGX: GUID = GUID::from_u128(0x0839E8C6_ED30_4950_8087_966F970F0CAE);
/// `IOmniRigXEvents`, the events of `OmniRigX`: a dispatch interface.
pub const DIID_IOMNIRIGX_EVENTS: GUID = GUID::from_u128(0x2219175F_E561_47E7_AD17_73C4D8891AA1);

// the numbers of the events in IOmniRigXEvents
pub const EVENT_VISIBLE_CHANGE: i32 = 1;
pub const EVENT_RIG_TYPE_CHANGE: i32 = 2;
pub const EVENT_STATUS_CHANGE: i32 = 3;
pub const EVENT_PARAMS_CHANGE: i32 = 4;
pub const EVENT_CUSTOM_REPLY: i32 = 5;

#[interface("501A2858-3331-467A-837A-989FDEDACC7D")]
pub unsafe trait IOmniRigX: IDispatch {
    pub fn InterfaceVersion(&self, value: *mut i32) -> HRESULT;
    pub fn SoftwareVersion(&self, value: *mut i32) -> HRESULT;
    pub fn Rig1(&self, value: *mut *mut c_void) -> HRESULT;
    pub fn Rig2(&self, value: *mut *mut c_void) -> HRESULT;
    pub fn DialogVisible(&self, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn SetDialogVisible(&self, value: VARIANT_BOOL) -> HRESULT;
}

#[interface("D30A7E51-5862-45B7-BFFA-6415917DA0CF")]
pub unsafe trait IRigX: IDispatch {
    pub fn RigType(&self, value: *mut BSTR) -> HRESULT;
    pub fn ReadableParams(&self, value: *mut i32) -> HRESULT;
    pub fn WriteableParams(&self, value: *mut i32) -> HRESULT;
    pub fn IsParamReadable(&self, param: i32, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn IsParamWriteable(&self, param: i32, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn Status(&self, value: *mut i32) -> HRESULT;
    pub fn StatusStr(&self, value: *mut BSTR) -> HRESULT;
    pub fn Freq(&self, value: *mut i32) -> HRESULT;
    pub fn SetFreq(&self, value: i32) -> HRESULT;
    pub fn FreqA(&self, value: *mut i32) -> HRESULT;
    pub fn SetFreqA(&self, value: i32) -> HRESULT;
    pub fn FreqB(&self, value: *mut i32) -> HRESULT;
    pub fn SetFreqB(&self, value: i32) -> HRESULT;
    pub fn RitOffset(&self, value: *mut i32) -> HRESULT;
    pub fn SetRitOffset(&self, value: i32) -> HRESULT;
    pub fn Pitch(&self, value: *mut i32) -> HRESULT;
    pub fn SetPitch(&self, value: i32) -> HRESULT;
    pub fn Vfo(&self, value: *mut i32) -> HRESULT;
    pub fn SetVfo(&self, value: i32) -> HRESULT;
    pub fn Split(&self, value: *mut i32) -> HRESULT;
    pub fn SetSplit(&self, value: i32) -> HRESULT;
    pub fn Rit(&self, value: *mut i32) -> HRESULT;
    pub fn SetRit(&self, value: i32) -> HRESULT;
    pub fn Xit(&self, value: *mut i32) -> HRESULT;
    pub fn SetXit(&self, value: i32) -> HRESULT;
    pub fn Tx(&self, value: *mut i32) -> HRESULT;
    pub fn SetTx(&self, value: i32) -> HRESULT;
    pub fn Mode(&self, value: *mut i32) -> HRESULT;
    pub fn SetMode(&self, value: i32) -> HRESULT;
    pub fn ClearRit(&self) -> HRESULT;
    pub fn SetSimplexMode(&self, freq: i32) -> HRESULT;
    pub fn SetSplitMode(&self, rx_freq: i32, tx_freq: i32) -> HRESULT;
    pub fn FrequencyOfTone(&self, tone: i32, value: *mut i32) -> HRESULT;
    pub fn SendCustomCommand(&self, command: VARIANT, reply_length: i32, reply_end: VARIANT) -> HRESULT;
    pub fn GetRxFrequency(&self, value: *mut i32) -> HRESULT;
    pub fn GetTxFrequency(&self, value: *mut i32) -> HRESULT;
    pub fn PortBits(&self, value: *mut *mut c_void) -> HRESULT;
}

#[interface("3DEE2CC8-1EA3-46E7-B8B4-3E7321F2446A")]
pub unsafe trait IPortBits: IDispatch {
    pub fn Lock(&self, ok: *mut VARIANT_BOOL) -> HRESULT;
    pub fn Rts(&self, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn SetRts(&self, value: VARIANT_BOOL) -> HRESULT;
    pub fn Dtr(&self, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn SetDtr(&self, value: VARIANT_BOOL) -> HRESULT;
    pub fn Cts(&self, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn Dsr(&self, value: *mut VARIANT_BOOL) -> HRESULT;
    pub fn Unlock(&self) -> HRESULT;
}
